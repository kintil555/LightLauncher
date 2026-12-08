// Typed wrappers over the Tauri commands in src-tauri/src/lib.rs. One function per command.
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { onMounted, onUnmounted } from "vue";
import { isHidden, onIdle } from "./lib/activity";

export interface Hit {
  id: string;
  title: string;
  desc: string;
  author: string;
  downloads: number;
  ptype: string;
  icon: string;
}

export interface VersionEntry { id: string; kind: string; url: string }
export interface LaunchOpts {
  java_args: string; env_vars: string; fullscreen: boolean; width: number; height: number;
  pre_launch: string; wrapper: string; post_exit: string;
}
export interface Instance {
  id: string; name: string; version: string; kind: string; loader: string; loader_version: string;
  modpack_id: string; modpack_version: string; max_ram: number; java: string;
  /** "" = letter tile, "builtin:<name>", or "custom" (image in the instance folder) */
  icon?: string;
  // flattened LaunchOpts
  [k: string]: unknown;
}
export type DlStatus = "running" | "done" | { failed: string };
export interface Download { id: number; label: string; done: number; total: number; count: boolean; status: DlStatus }
export interface Settings { java_path: string; accent: [number, number, number] | null; glass: boolean; dock: number }
export type Folder = "mods" | "resourcepacks" | "shaderpacks" | "datapacks" | "saves";

export interface Filters { include: string[]; exclude: string[]; any: string[]; client: boolean; server: boolean; openSource: boolean; sort: string }
export interface Category { icon: string; name: string; project_type: string; header: string }
export const searchProjects = (q: string, ptype: string, mc: string | null, loaders: string[], filters: Filters) =>
  invoke<Hit[]>("search_projects", { q, ptype, mc, loaders, filters });
export const searchCategories = () => invoke<Category[]>("search_categories");

export const gameVersions = () => invoke<VersionEntry[]>("game_versions");
export const loaderList = () => invoke<[string, string][]>("loader_list");
export const loaderVersions = (loader: string, mc: string) => invoke<string[]>("loader_versions", { loader, mc });

export const listInstances = () => invoke<Instance[]>("list_instances");
export const createInstance = (name: string, version: string, kind: string, loader: string, loaderVersion: string) =>
  invoke<Instance>("create_instance", { name, version, kind, loader, loaderVersion });
export const updateInstance = (inst: Instance) => invoke<void>("update_instance", { inst });
export const setInstanceIcon = (id: string, icon: string, path?: string) => invoke<Instance>("set_instance_icon", { id, icon, path: path ?? null });
export const instanceIcon = (id: string) => invoke<string | null>("instance_icon", { id });
export const instanceIcons = () => invoke<string[]>("instance_icons");
export const deleteInstance = (id: string) => invoke<void>("delete_instance", { id });
export const duplicateInstance = (id: string) => invoke<Instance>("duplicate_instance", { id });
export const play = (id: string) => invoke<void>("play", { id });
export const stop = (id: string) => invoke<void>("stop", { id });
export const runningInstances = () => invoke<Record<string, boolean>>("running_instances");
/** Log lines from absolute index `since`; returns [index of the first line returned, lines]. */
export const instanceLogs = (id: string, since: number) => invoke<[number, string[]]>("instance_logs", { id, since });
export const totalRam = () => invoke<number>("total_ram");
export const instanceContent = (id: string, folder: Folder) => invoke<string[]>("instance_content", { id, folder });
export const installContentVersion = (id: string, project: string, version: string, title: string, ptype: string, replace: string | null = null) =>
  invoke<void>("install_content_version", { id, project, version, title, ptype, replace });
export interface UpdateItem { file: string; project: string; version: string; name: string; filename: string }
export const checkUpdates = (id: string, folder: Folder) => invoke<UpdateItem[]>("check_updates", { id, folder });
export const openInstanceFolder = (id: string) => invoke<void>("open_instance_folder", { id });
export const installContent = (id: string, project: string, title: string, ptype: string) =>
  invoke<void>("install_content", { id, project, title, ptype });

export const downloads = () => invoke<Download[]>("downloads");
export const clearFinishedDownloads = () => invoke<void>("clear_finished_downloads");

export const getSettings = () => invoke<Settings>("get_settings");
export const saveSettings = (s: Settings) => invoke<void>("save_settings", { s });

/** Calls `fn` on mount and whenever the backend emits `progress` (throttled to 10/s by the shell). */
export function onProgress(fn: () => void) {
  let off: (() => void) | undefined;
  let offIdle: (() => void) | undefined;
  let alive = true;
  // minimized: a running game fires this ~10×/s and every handler re-reads instances, downloads…
  // over IPC. Remember that something changed and refresh once when the window is back.
  let missed = false;
  const run = () => { if (isHidden()) missed = true; else fn(); };
  onMounted(async () => {
    fn();
    offIdle = onIdle(() => { if (!isHidden() && missed) { missed = false; fn(); } });
    const un = await listen("progress", run);
    // unmounted while `listen` was pending: drop it now, or the listener (and the component it holds) leaks
    if (alive) off = un;
    else un();
  });
  onUnmounted(() => { alive = false; off?.(); offIdle?.(); });
}

export interface GalleryImage { url: string; title: string; desc: string }
export interface ProjectInfo {
  body: string; categories: string[]; loaders: string[]; game_versions: string[]; license: string;
  followers: number; published: string; updated: string; env: string; links: [string, string][];
  client: string; server: string; donations: [string, string][]; gallery: GalleryImage[];
  versions: { name: string; number: string; vtype: string; game_versions: string[]; loaders: string[]; downloads: number; date: string }[];
  [k: string]: unknown;
}
export const projectInfo = (id: string) => invoke<ProjectInfo>("project_info", { id });
export const prefetchProject = (id: string) => invoke<void>("prefetch_project", { id }).catch(() => undefined);
export const projectMembers = (id: string) => invoke<[string, string][]>("project_members", { id });
export const openUrl = (url: string) => invoke<void>("open_url", { url });

// ---------- modpacks ----------
export interface ProjVersion {
  id: string; project: string; name: string; number: string; vtype: string; game_versions: string[]; loaders: string[];
  url: string; filename: string; sha1: string | null;
  [k: string]: unknown;
}
export const curseforgeAvailable = () => invoke<boolean>("curseforge_available");
export const installModpack = (project: string, version: string, url: string, filename: string, update: string | null, icon: string | null = null) =>
  invoke<void>("install_modpack", { project, version, url, filename, update, icon });
export const importModpack = (path: string) => invoke<void>("import_modpack", { path });
export const projectVersionsAll = (project: string) => invoke<ProjVersion[]>("project_versions", { project, mc: null, loaders: [] });
export const versionLabel = (v: ProjVersion) => {
  const mc = v.game_versions[v.game_versions.length - 1] ?? "?";
  return `${v.name || v.number}  (${mc}, ${v.loaders.join("/")})`;
};

// ---------- account ----------
export type AuthInfo =
  | { state: "idle" } | { state: "code"; code: string; uri: string }
  | { state: "working"; message: string } | { state: "error"; message: string };
export interface AccountState { account: { name: string; uuid: string } | null; auth: AuthInfo; client_id: string }
export const accountState = () => invoke<AccountState>("account_state");
export const loginStart = (clientId: string) => invoke<void>("login_start", { clientId });
export const loginWebview = () => invoke<void>("login_webview");
export const signOut = () => invoke<void>("sign_out");

// ---------- skins ----------
export interface SkinEntry { id: string; name: string; slim: boolean; cape: string | null }
export interface SkinsSaved { selected: string | null; skins: SkinEntry[]; imported: string[] }
export interface Cape { id: string; alias: string; active: boolean; png: string }
export interface SkinProfile { skin: string | null; slim: boolean; capes: Cape[] }
export const skinsList = () => invoke<SkinsSaved>("skins_list");
export const skinTexture = (id: string) => invoke<string>("skin_texture", { id });
export const skinUpsert = (id: string | null, name: string, slim: boolean, cape: string | null, png: string | null) =>
  invoke<SkinsSaved>("skin_upsert", { id, name, slim, cape, png });
export const skinDelete = (id: string) => invoke<SkinsSaved>("skin_delete", { id });
export const skinSelect = (id: string) => invoke<SkinsSaved>("skin_select", { id });
export const skinImport = (name: string, dataUrl: string, slim: boolean, cape: string | null, uuid: string | null) =>
  invoke<SkinsSaved>("skin_import", { name, dataUrl, slim, cape, uuid });
export const skinMarkImported = (uuid: string) => invoke<SkinsSaved>("skin_mark_imported", { uuid });
export const skinProfile = () => invoke<SkinProfile>("skin_profile");
export const skinApply = (id: string, ownedCapes: string[]) => invoke<void>("skin_apply", { id, ownedCapes });
export const readFileB64 = (path: string) => invoke<string>("read_file_b64", { path });

// ---------- storage / data folder ----------
export interface UsageItem { name: string; path: string; size: number }
export interface Usage {
  root: string; total: number; parts: [string, number][]; cache: UsageItem[]; unused_versions: UsageItem[];
  orphans: UsageItem[]; runtimes: UsageItem[];
}
export interface Mig { running: boolean; stage: string; done: number; total: number; result: { Ok: string } | { Err: string } | null }
export interface Locations { data: string; config: string; client_id_from_env: boolean }
export const scanStorage = () => invoke<Usage>("scan_storage");
export const deletePaths = (paths: string[]) => invoke<number>("delete_paths", { paths });
export const testJava = (path: string) => invoke<string>("test_java", { path });
export const migrateData = (dst: string, deleteOld: boolean) => invoke<void>("migrate_data", { dst, deleteOld });
export const migrationState = () => invoke<Mig>("migration_state");
export const locations = () => invoke<Locations>("locations");
export const openPath = (path: string) => invoke<void>("open_path", { path });
export const pickFile = (name: string, exts: string[]) => invoke<string | null>("pick_file", { name, exts });
export const pickFolder = () => invoke<string | null>("pick_folder");

// ---------- updater ----------
export type UpdateState =
  | { state: "idle" } | { state: "available"; data: { version: string; url: string; notes: string } }
  | { state: "downloading" } | { state: "ready" } | { state: "error"; data: string };
export const updateState = () => invoke<UpdateState>("update_state");
export const installUpdate = () => invoke<void>("install_update");
export const restartApp = () => invoke<void>("restart_app");
export const appVersion = () => invoke<string>("app_version");

// ---------- instance extras ----------
export interface Thumb { stamp: number; label: string; width: number; height: number; rgb: string }
export const instanceThumb = (id: string) => invoke<Thumb | null>("instance_thumb", { id });
export const loaderPreferred = (list: string[]) => invoke<string>("loader_preferred", { list });
export const pathExists = (path: string) => invoke<boolean>("path_exists", { path });
export const defaultRoot = () => invoke<string>("default_root");
export const migrationTarget = (picked: string) => invoke<{ path: string; error: string | null }>("migration_target", { picked });
export const contentToggle = (id: string, folder: Folder, name: string) => invoke<void>("content_toggle", { id, folder, name });
export const contentDelete = (id: string, folder: Folder, name: string) => invoke<void>("content_delete", { id, folder, name });

// ---------- seed map ----------
export interface World { folder: string; name: string; seed: string | null; version: string | null; last_played: number; player: [[number, number, number], number] | null }
export const instanceWorlds = (id: string) => invoke<World[]>("instance_worlds", { id });
export const exportWorld = (id: string, folder: string) => invoke<string | null>("export_world", { id, folder });
export const mapShow = (url: string, x: number, y: number, w: number, h: number) => invoke<void>("map_show", { url, x, y, w, h });
export const mapHide = () => invoke<void>("map_hide");

export interface InstInfo { dir: string; jar_ready: boolean; jar_size: number | null; loader_installed: boolean }
export interface ContentMeta { file: string; name: string; desc: string; icon: string | null }
export const instanceInfo = (id: string) => invoke<InstInfo | null>("instance_info", { id });
export const contentMeta = (id: string, folder: string, names: string[]) => invoke<ContentMeta[]>("content_meta", { id, folder, names });
export const addContent = (id: string, folder: string, paths: string[]) => invoke<number>("add_content", { id, folder, paths });
export const pickFiles = (name: string, exts: string[]) => invoke<string[]>("pick_files", { name, exts });
export const resolveInstalled = (id: string, folder: string, name: string) => invoke<{ project: string | null; title: string; desc: string; author: string; downloads: number; icon: string }>("resolve_installed", { id, folder, name });

export const loginCancel = () => invoke<void>("login_cancel");

/** loader id -> Minecraft versions it supports (loaders whose metadata could not be fetched are missing) */
export const loaderSupport = () => invoke<Record<string, string[]>>("loader_support");

export interface VersionRow { id: string; url: string; filename: string; name: string; number: string; vtype: string; game_versions: string[]; loaders: string[]; downloads: number; date: string }
export const projectVersionRows = (id: string) => invoke<VersionRow[]>("project_version_rows", { id });
export const reinstallInstance = (id: string, change?: { version: string; kind: string; loader: string; loaderVersion: string }) =>
  invoke<Instance>("reinstall_instance", { id, version: change?.version ?? null, kind: change?.kind ?? null, loader: change?.loader ?? null, loaderVersion: change?.loaderVersion ?? null });
