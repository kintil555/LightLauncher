<script setup lang="ts">
// App settings: port of `appsettings.rs` of the egui app (sidebar tabs, same sections and wording).
import { computed, onMounted, onUnmounted, ref, watch } from "vue";
import {
  appVersion, defaultRoot, deletePaths, locations, migrateData, migrationState, migrationTarget, openPath, pathExists, pickFile, pickFolder,
  saveCurseforgeKey, saveSettings, scanStorage, testJava, downloads, type Locations, type Mig, type Usage, type UsageItem,
} from "../api";
import { app, refreshApp } from "../app";
import { fmtBytes } from "../lib/format";
import { ACCENT_PRESETS, applyTheme, DEFAULT_ACCENT, hexToRgb, rgbToHex } from "../lib/theme";
import Icon from "./Icon.vue";
import PrefCard from "./PrefCard.vue";

const emit = defineEmits<{ close: [] }>();
type Tab = "prefs" | "java" | "res" | "dir";
const tab = ref<Tab>("prefs");
const TABS: [Tab, string, string][] = [["prefs", "palette", "Preferences"], ["java", "coffee", "Java installations"], ["res", "chart", "Resource management"], ["dir", "folderopen", "App directory"]];
const version = ref("");
const status = ref<[string, boolean] | null>(null);
/** Destructive buttons need a second click. */
const armed = ref("");
function confirm(key: string, run: () => void) {
  if (armed.value !== key) {
    armed.value = key;
    return;
  }
  armed.value = "";
  run();
}
watch(tab, () => (armed.value = ""));

// ----- preferences -----
const accent = computed(() => app.settings.accent ?? DEFAULT_ACCENT);
const dock = computed(() => (app.settings.dock === 1 ? 1 : 0));
async function commit() {
  applyTheme(app.settings);
  try {
    await saveSettings({ ...app.settings });
  } catch (e) {
    status.value = [String(e), false];
  }
}
function patch(p: Partial<typeof app.settings>) {
  Object.assign(app.settings, p);
  void commit();
}
const previewAccent = (e: Event) => {
  app.settings.accent = hexToRgb((e.target as HTMLInputElement).value);
  applyTheme(app.settings);
};

// ----- java -----
const javaMsg = ref("");
const testing = ref(false);
const javaMissing = ref(false);
async function checkExists() {
  const p = app.settings.java_path.trim();
  javaMissing.value = !!p && !(await pathExists(p).catch(() => true));
}
async function setJava(p: string) {
  app.settings.java_path = p;
  javaMsg.value = "";
  await commit();
  await checkExists();
}
async function browseJava() {
  const p = await pickFile("Java", []);
  if (p) await setJava(p);
}
async function checkJava() {
  testing.value = true;
  javaMsg.value = "";
  try {
    javaMsg.value = `OK: ${await testJava(app.settings.java_path.trim() || "java")}`;
  } catch (e) {
    javaMsg.value = `Failed: ${e}`;
  } finally {
    testing.value = false;
  }
}

// ----- storage -----
const usage = ref<Usage | null>(null);
const scanning = ref(false);
const working = ref(false);
const downloading = ref(false);
const busyReason = computed(() => (Object.keys(app.busy).length ? "an instance is running" : downloading.value ? "downloads are in progress" : ""));
const idle = computed(() => !busyReason.value && !working.value);
async function scan() {
  scanning.value = true;
  try {
    usage.value = await scanStorage();
  } catch (e) {
    status.value = [String(e), false];
  } finally {
    scanning.value = false;
  }
}
async function remove(items: UsageItem[], what: string) {
  working.value = true;
  status.value = null;
  try {
    const failed = await deletePaths(items.map((i) => i.path));
    status.value = failed ? [`Removed ${what}, but ${failed} item(s) could not be deleted (in use?).`, false] : [`Removed ${what}.`, true];
  } catch (e) {
    status.value = [String(e), false];
  } finally {
    working.value = false;
  }
  await scan();
}
const sum = (l: UsageItem[]) => l.reduce((a, i) => a + i.size, 0);
const frac = (size: number) => (usage.value?.total ? (size / usage.value.total) * 100 : 0);
const CLEAN = computed(() => {
  const u = usage.value;
  if (!u) return [];
  return [
    { key: "cache", text: "Cache: loader installers, modpack downloads, extracted natives", tip: "", verb: "Clear", what: "cache", items: u.cache },
    { key: "versions", text: `Unused game versions (${u.unused_versions.length})`, tip: "Versions no instance uses. Libraries and assets stay. Downloaded again when needed.", verb: "Remove", what: "unused game versions", items: u.unused_versions },
    { key: "orphans", text: `Orphan instance folders (${u.orphans.length})`, tip: `Folders without an instance entry. Worlds inside are deleted too.\n${u.orphans.map((o) => o.name).join("\n")}`, verb: "Delete", what: "orphan instance folders", items: u.orphans },
  ];
});

// ----- directory -----
const loc = ref<Locations | null>(null);
const defRoot = ref("");
const mig = ref<Mig | null>(null);
const target = ref<{ path: string; error: string | null } | null>(null);
const deleteOld = ref(true);
const cfKey = ref("");
let timer: number | undefined;
const rows = computed(() => {
  const root = loc.value?.data ?? "";
  const sep = root.includes("\\") ? "\\" : "/";
  const sub: [string, string][] = [["Instances", "instances"], ["Game versions", "versions"], ["Libraries", "libraries"], ["Assets", "assets"], ["Java runtimes", "runtimes"], ["Skins", "skins"]];
  return [["App data folder", root], ...sub.map(([l, d]) => [l, `${root}${sep}${d}`])];
});
const files = computed(() => {
  const root = loc.value?.data ?? "";
  const sep = root.includes("\\") ? "\\" : "/";
  return [`${root}${sep}config.json`, `${root}${sep}settings.json`];
});
async function setTarget(p: string) {
  status.value = null;
  target.value = await migrationTarget(p);
}
async function chooseDir() {
  const p = await pickFolder();
  if (p) await setTarget(p);
}
async function startMove() {
  if (!target.value) return;
  try {
    await migrateData(target.value.path, deleteOld.value);
    mig.value = await migrationState();
    poll();
  } catch (e) {
    status.value = [String(e), false];
  }
}
function poll() {
  window.clearInterval(timer);
  timer = window.setInterval(async () => {
    mig.value = await migrationState();
    if (mig.value.running) return;
    window.clearInterval(timer);
    const r = mig.value.result;
    if (r) status.value = "Ok" in r ? [r.Ok, true] : [r.Err, false];
    target.value = null;
    loc.value = await locations();
    await refreshApp();
    await scan();
  }, 300);
}
async function saveKey() {
  await saveCurseforgeKey(cfKey.value);
  loc.value = await locations();
  cfKey.value = "";
}
const migPct = computed(() => (mig.value && mig.value.total > 0 ? Math.round((mig.value.done / mig.value.total) * 100) : 0));

const esc = (e: KeyboardEvent) => { if (e.key === "Escape") emit("close"); };
onMounted(async () => {
  window.addEventListener("keydown", esc);
  void checkExists();
  void scan();
  version.value = await appVersion().catch(() => "");
  loc.value = await locations();
  defRoot.value = await defaultRoot();
  downloading.value = (await downloads()).some((d) => d.status === "running");
  mig.value = await migrationState();
  if (mig.value.running) poll();
});
onUnmounted(() => {
  window.removeEventListener("keydown", esc);
  window.clearInterval(timer);
});
</script>

<template>
  <Teleport to="body">
    <div class="veil" @mousedown.self="emit('close')">
      <section class="win" role="dialog" aria-label="Settings">
        <header><h3 class="grow">Settings</h3><button class="btn x" title="Close" @click="emit('close')"><Icon n="close" :size="15" /></button></header>
        <div class="body">
          <nav class="side">
            <div class="cap">APP</div>
            <button v-for="t in TABS" :key="t[0]" class="navbtn" :class="{ on: tab === t[0] }" @click="tab = t[0]"><Icon :n="t[1]" :size="17" />{{ t[2] }}</button>
            <span class="grow" />
            <div class="muted ver">EmeraldLauncher {{ version }}</div>
          </nav>

          <div class="content">
            <p v-if="status" :class="status[1] ? 'ok' : 'err'">{{ status[0] }}</p>
            <p v-if="busyReason && (tab === 'res' || tab === 'dir')" class="muted">Cleanup and moving data are disabled: {{ busyReason }}.</p>

            <template v-if="tab === 'prefs'">
              <section>
                <h4>Appearance</h4><p class="muted">Pick how the whole launcher looks.</p>
                <div class="two">
                  <PrefCard title="Default" sub="Flat dark surfaces" :selected="!app.settings.glass" :glass="false" :dock="dock" @click="patch({ glass: false })" />
                  <PrefCard title="Liquid glass" sub="Refractive glass with light-catching edges" :selected="app.settings.glass" :glass="true" :dock="dock" @click="patch({ glass: true })" />
                </div>
              </section>
              <section>
                <h4>Dock</h4><p class="muted">Layout of the bottom bar (instance picker, Play, Home, Discover, Instance).</p>
                <div class="two">
                  <PrefCard title="Default dock" sub="Separate floating buttons" :selected="dock === 0" :glass="app.settings.glass" :dock="0" @click="patch({ dock: 0 })" />
                  <PrefCard title="Variant 1" sub="Full-width bar docked at the bottom" :selected="dock === 1" :glass="app.settings.glass" :dock="1" @click="patch({ dock: 1 })" />
                </div>
              </section>
              <section>
                <h4>Accent color</h4><p class="muted">Buttons, highlights and the active dock item.</p>
                <div class="row wrap">
                  <button v-for="p in ACCENT_PRESETS" :key="p[0]" class="swatch" :class="{ on: accent.join() === p[1].join() }" :style="{ '--c': `rgb(${p[1].join(' ')})` }" :title="p[0]" @click="patch({ accent: p[1] })" />
                  <span class="muted">Custom</span>
                  <input class="picker" type="color" :value="rgbToHex(accent)" title="Custom" @input="previewAccent" @change="commit" />
                </div>
              </section>
              <div><button class="btn" @click="patch({ accent: null, glass: false, dock: 0 })">Reset to defaults</button></div>
            </template>

            <section v-else-if="tab === 'java'">
              <h4>Java installations</h4><p class="muted">Default Java for instances whose Java path is `java`. Instances with their own path keep it.</p>
              <label>Default Java executable</label>
              <div class="row">
                <input v-model="app.settings.java_path" class="inp grow" placeholder="Empty = auto (managed runtime per Minecraft version)" @input="javaMsg = ''" @change="setJava(app.settings.java_path)" />
                <button class="btn" @click="browseJava">Browse…</button>
                <button class="btn" :disabled="testing" @click="checkJava">Test</button>
                <button class="btn" title="Clear: use managed runtimes" @click="setJava('')">Auto</button>
              </div>
              <p v-if="javaMissing" class="err">File not found. Launcher falls back to auto Java.</p>
              <p v-if="testing" class="muted">Testing…</p>
              <p v-else-if="javaMsg" :class="javaMsg.startsWith('OK') ? 'ok' : 'err'">{{ javaMsg }}</p>
              <strong class="mt">Managed Java runtimes</strong>
              <p v-if="!usage?.runtimes.length" class="muted">None downloaded yet. They are downloaded when an instance needs one.</p>
              <div v-for="r in usage?.runtimes ?? []" :key="r.path" class="row">
                <span class="grow">{{ r.name }}  ({{ fmtBytes(r.size) }})</span>
                <button class="btn" @click="openPath(r.path)">Open</button>
                <button class="btn dsoft" :disabled="!idle" @click="confirm(`rt:${r.name}`, () => remove([r], r.name))">{{ armed === `rt:${r.name}` ? "Click again to confirm" : "Delete" }}</button>
              </div>
            </section>

            <section v-else-if="tab === 'res'">
              <h4>Resource management</h4><p class="muted">See what takes space and remove what can be downloaded again.</p>
              <div v-if="!usage" class="row"><i class="spin" /><span class="muted">Calculating…</span></div>
              <template v-else>
                <div class="row"><strong class="grow">Total: {{ fmtBytes(usage.total) }}</strong><i v-if="scanning" class="spin" /><button class="btn" :disabled="scanning" @click="scan">Refresh</button></div>
                <div v-for="p in usage.parts" :key="p[0]" class="part">
                  <span class="muted">{{ p[0] }}</span><div class="progress"><i :style="{ width: frac(p[1]) + '%' }" /></div><span>{{ fmtBytes(p[1]) }}</span>
                </div>
                <strong class="mt">Clean up</strong>
                <div v-for="c in CLEAN" :key="c.key" class="row">
                  <span class="grow" :title="c.tip">{{ c.text }}</span>
                  <span v-if="!c.items.length" class="muted">Nothing to clean</span>
                  <button v-else class="btn dsoft" :disabled="!idle" @click="confirm(c.key, () => remove(c.items, c.what))">{{ armed === c.key ? "Click again to confirm" : `${c.verb} ${fmtBytes(sum(c.items))}` }}</button>
                </div>
                <div v-if="working" class="row"><i class="spin" /><span class="muted">Cleaning…</span></div>
              </template>
            </section>

            <template v-else-if="loc">
              <section>
                <h4>App directory</h4><p class="muted">Where EmeraldLauncher keeps its data.</p>
                <div v-for="r in rows" :key="r[0]" class="path">
                  <div class="row"><strong class="grow">{{ r[0] }}</strong><button class="btn" @click="openPath(r[1])">Open</button></div>
                  <code>{{ r[1] }}</code>
                </div>
                <strong>Settings and account files</strong>
                <code v-for="f in files" :key="f">{{ f }}</code>
              </section>
              <section>
                <h4>Move app data</h4><p class="muted">Move everything (instances, game files, runtimes, account) to another folder, for example another drive.</p>
                <strong>Current location</strong><code>{{ loc.data }}</code>
                <template v-if="mig?.running">
                  <span>{{ mig.stage }}  {{ fmtBytes(mig.done) }} / {{ fmtBytes(mig.total) }}</span>
                  <div class="progress"><i :style="{ width: migPct + '%' }" /></div>
                  <span class="muted">Do not close the launcher until this finishes.</span>
                </template>
                <template v-else>
                  <div class="row">
                    <button class="btn" :disabled="!idle" @click="chooseDir">Choose new folder…</button>
                    <button v-if="loc.data !== defRoot" class="btn" :disabled="!idle" @click="setTarget(defRoot)">Reset to default location</button>
                  </div>
                  <template v-if="target">
                    <strong>New location</strong><code>{{ target.path }}</code>
                    <label class="row"><input v-model="deleteOld" type="checkbox" /> Delete old folder contents after a successful move</label>
                    <p v-if="target.error" class="err">{{ target.error }}</p>
                    <template v-else>
                      <div class="row"><button class="btn accent" :disabled="!idle" @click="startMove">Move data</button><button class="btn" @click="target = null">Cancel</button></div>
                      <p class="muted">Make sure the target drive has enough free space. On failure nothing is changed.</p>
                    </template>
                  </template>
                </template>
              </section>
              <section>
                <h4>CurseForge API key</h4><p class="muted">{{ loc.curseforge_key_set ? "A key is set." : "No key set: CurseForge results are off." }}</p>
                <div class="row"><input v-model="cfKey" class="inp grow" type="password" placeholder="Paste a key to replace" /><button class="btn" :disabled="!cfKey" @click="saveKey">Save</button></div>
              </section>
            </template>
          </div>
        </div>
      </section>
    </div>
  </Teleport>
</template>

<style scoped>
.veil { position: fixed; inset: 0; z-index: 50; background: rgba(0, 0, 0, .63); display: grid; place-items: center; }
.win { width: clamp(480px, calc(100vw - 80px), 860px); height: clamp(360px, calc(100vh - 80px), 580px); display: grid; grid-template-rows: auto minmax(0, 1fr); background: var(--bg); border: 1px solid var(--card-hover); border-radius: 16px; overflow: hidden; box-shadow: 0 18px 50px rgba(0, 0, 0, .5); }
html.glass .win { background: var(--modal); backdrop-filter: blur(26px) saturate(1.1); }
header { display: flex; align-items: center; padding: 14px 20px; border-bottom: 1px solid var(--card-hover); }
h3 { margin: 0; font-size: 20px; }
.x { width: 30px; padding: 0; }
.body { display: grid; grid-template-columns: 216px minmax(0, 1fr); min-height: 0; }
.side { display: flex; flex-direction: column; gap: 4px; padding: 12px; border-right: 1px solid var(--card-hover); }
.cap { font-size: 11px; font-weight: 700; color: var(--muted); }
.navbtn { display: flex; gap: 10px; align-items: center; height: 34px; padding: 0 10px; border: 0; border-radius: 8px; background: transparent; text-align: left; white-space: nowrap; }
.navbtn:hover { background: var(--card-hover); }
.navbtn.on { background: color-mix(in srgb, var(--card) 78%, var(--accent)); color: var(--accent); }
.ver { font-size: 12px; }
.content { overflow: auto; padding: 14px 20px; display: flex; flex-direction: column; gap: 20px; }
section { display: flex; flex-direction: column; gap: 10px; }
h4 { margin: 0; font-size: 18px; }
p { margin: 0; }
h4 + p { margin-top: -8px; }
.two { display: grid; grid-template-columns: 1fr 1fr; gap: 12px; }
.wrap { flex-wrap: wrap; }
.swatch { width: 34px; height: 34px; padding: 2px; border-radius: 50%; border: 2px solid transparent; background: linear-gradient(135deg, color-mix(in srgb, var(--c) 78%, #000), color-mix(in srgb, var(--c) 58%, #fff)) content-box; }
.swatch:hover { border-color: var(--c); }
.swatch.on { border-color: var(--text); }
.picker { width: 44px; height: 28px; padding: 0; border: 0; background: transparent; }
.mt { margin-top: 8px; }
.part { display: grid; grid-template-columns: 150px minmax(0, 300px) auto; gap: 10px; align-items: center; }
.path { display: grid; gap: 4px; }
code { font: 12px ui-monospace, Consolas, monospace; color: var(--muted); overflow-wrap: anywhere; }
@media (max-width: 700px) { .body { grid-template-columns: 150px minmax(0, 1fr); } }
</style>
