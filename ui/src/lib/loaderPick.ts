// Loader + game version + loader version picking, shared by "Create instance" and the settings Installation tab.
// Modrinth behaviour: loaders without a build for the picked Minecraft version are greyed out; the game version list
// shows releases unless "Show all versions" is on; the loader version is Stable / Latest / Other.
import { computed, ref, watch } from "vue";
import { gameVersions, loaderList, loaderSupport, loaderVersions, type VersionEntry } from "../api";
import { loaderLabel } from "./format";

export type VerType = "stable" | "latest" | "other";

// Session caches: the Mojang manifest and loader support lists do not change while the app runs.
let versionsCache: VersionEntry[] | null = null;
let loadersCache: [string, string][] | null = null;
let supportCache: Record<string, Set<string>> | null = null;

const isStable = (v: string) => !/-(.*)(alpha|beta|pre|rc|snapshot)/i.test(v);

export function useLoaderPick(init?: { version?: string; loader?: string; loaderVersion?: string }) {
  const versions = ref<VersionEntry[]>(versionsCache ?? []);
  const loaders = ref<[string, string][]>(loadersCache ?? []);
  const support = ref<Record<string, Set<string>>>(supportCache ?? {});
  const supportLoading = ref(!supportCache);
  const error = ref("");
  const showAll = ref(false);
  const version = ref(init?.version ?? "");
  const loader = ref(init?.loader ?? "vanilla");
  const verType = ref<VerType>(init?.loaderVersion ? "other" : "stable");
  const loaderVer = ref(init?.loaderVersion ?? "");
  const loaderVers = ref<string[]>([]);
  const loadingLoader = ref(false);

  const shown = computed(() => versions.value.filter((v) => showAll.value || v.kind === "release" || v.id === init?.version));
  const entry = computed(() => versions.value.find((v) => v.id === version.value));
  const autoName = computed(() => (version.value ? `${loaderLabel(loader.value)} ${version.value}` : "My instance"));
  /** true / false once known; undefined while the loader's metadata is loading or could not be fetched */
  const supports = (l: string, mc: string): boolean | undefined => (l === "vanilla" ? true : support.value[l] ? support.value[l].has(mc) : undefined);
  const unsupported = (l: string) => !!version.value && supports(l, version.value) === false;
  const stableVer = computed(() => loaderVers.value.find(isStable) ?? "");
  const valid = computed(() => !!version.value && (loader.value === "vanilla" || !!loaderVer.value) && !unsupported(loader.value));

  async function load() {
    try {
      if (!versionsCache || !loadersCache) [versionsCache, loadersCache] = await Promise.all([gameVersions(), loaderList()]);
      versions.value = versionsCache;
      loaders.value = loadersCache;
      if (init?.version && versionsCache.find((v) => v.id === init.version)?.kind !== "release") showAll.value = true;
      if (!version.value) version.value = shown.value[0]?.id ?? "";
    } catch (e) {
      error.value = String(e);
    }
    if (supportCache) return;
    try {
      const s = await loaderSupport();
      supportCache = Object.fromEntries(Object.entries(s).map(([k, v]) => [k, new Set(v)]));
      support.value = supportCache;
    } catch {
      /* chips stay enabled; the loader version list still tells */
    } finally {
      supportLoading.value = false;
    }
  }

  // Hiding snapshots while one is selected falls back to the newest release.
  watch(shown, (s) => { if (s.length && !s.some((v) => v.id === version.value)) version.value = s[0].id; });
  // A version without the chosen loader drops back to Vanilla, like Modrinth.
  watch([version, support], () => { if (unsupported(loader.value)) loader.value = "vanilla"; });

  function pickVer() {
    if (verType.value === "stable") loaderVer.value = stableVer.value;
    else if (verType.value === "latest" || !loaderVers.value.includes(loaderVer.value)) loaderVer.value = loaderVers.value[0] ?? "";
  }
  watch(verType, pickVer);

  let req = 0;
  watch([loader, version], async () => {
    const my = ++req;
    const keep = loaderVer.value;
    loaderVers.value = [];
    loaderVer.value = "";
    if (loader.value === "vanilla" || !version.value || unsupported(loader.value)) return;
    loadingLoader.value = true;
    error.value = "";
    try {
      const v = await loaderVersions(loader.value, version.value);
      if (my !== req) return;
      loaderVers.value = v;
      if (verType.value === "other" && v.includes(keep)) loaderVer.value = keep;
      else {
        if (verType.value === "stable" && !v.some(isStable)) verType.value = "latest";
        pickVer();
      }
    } catch (e) {
      if (my === req) error.value = String(e);
    } finally {
      if (my === req) loadingLoader.value = false;
    }
  }, { immediate: true });

  const pickLoader = (l: string) => { if (!unsupported(l)) loader.value = l; };

  return {
    versions, loaders, supportLoading, error, showAll, version, loader, verType, loaderVer, loaderVers, loadingLoader,
    shown, entry, autoName, unsupported, stableVer, valid, load, pickLoader,
  };
}
export type LoaderPick = ReturnType<typeof useLoaderPick>;
