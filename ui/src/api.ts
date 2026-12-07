// Typed wrappers over the Tauri commands in src-tauri/src/lib.rs. One function per command.
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { onMounted, onUnmounted } from "vue";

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
  // flattened LaunchOpts
  [k: string]: unknown;
}
export type DlStatus = "running" | "done" | { failed: string };
export interface Download { id: number; label: string; done: number; total: number; count: boolean; status: DlStatus }
export interface Settings { java_path: string; accent: [number, number, number] | null; glass: boolean; dock: number }
export type Folder = "mods" | "resourcepacks" | "shaderpacks" | "datapacks" | "saves";

export const searchProjects = (q: string, ptype: string, mc: string | null, loaders: string[]) =>
  invoke<Hit[]>("search_projects", { q, ptype, mc, loaders });

export const gameVersions = () => invoke<VersionEntry[]>("game_versions");
export const loaderList = () => invoke<[string, string][]>("loader_list");
export const loaderVersions = (loader: string, mc: string) => invoke<string[]>("loader_versions", { loader, mc });

export const listInstances = () => invoke<Instance[]>("list_instances");
export const createInstance = (name: string, version: string, kind: string, loader: string, loaderVersion: string) =>
  invoke<Instance>("create_instance", { name, version, kind, loader, loaderVersion });
export const updateInstance = (inst: Instance) => invoke<void>("update_instance", { inst });
export const deleteInstance = (id: string) => invoke<void>("delete_instance", { id });
export const duplicateInstance = (id: string) => invoke<Instance>("duplicate_instance", { id });
export const play = (id: string) => invoke<void>("play", { id });
export const stop = (id: string) => invoke<void>("stop", { id });
export const runningInstances = () => invoke<Record<string, boolean>>("running_instances");
export const instanceLogs = (id: string) => invoke<string[]>("instance_logs", { id });
export const instanceContent = (id: string, folder: Folder) => invoke<string[]>("instance_content", { id, folder });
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
  onMounted(async () => {
    fn();
    off = await listen("progress", fn);
  });
  onUnmounted(() => off?.());
}

export interface GalleryImage { url: string; title: string; desc: string }
export interface ProjectInfo {
  body: string; categories: string[]; loaders: string[]; game_versions: string[]; license: string;
  followers: number; published: string; updated: string; env: string; links: [string, string][];
  client: string; server: string; donations: [string, string][]; gallery: GalleryImage[];
  [k: string]: unknown;
}
export const projectInfo = (id: string) => invoke<ProjectInfo>("project_info", { id });
export const openUrl = (url: string) => invoke<void>("open_url", { url });
