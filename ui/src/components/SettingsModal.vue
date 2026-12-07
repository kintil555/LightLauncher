<script setup lang="ts">
import { computed, onMounted, onUnmounted, ref } from "vue";
import {
  deletePaths, locations, migrateData, migrationState, openPath, pickFile, pickFolder, saveCurseforgeKey, saveSettings, scanStorage,
  testJava, type Locations, type Mig, type Usage,
} from "../api";
import { app } from "../app";
import { fmtBytes } from "../lib/format";
import { ACCENT_PRESETS, applyTheme, DEFAULT_ACCENT, hexToRgb, rgbToHex } from "../lib/theme";
import DockPreview from "./DockPreview.vue";
import Modal from "./Modal.vue";

const emit = defineEmits<{ close: [] }>();
type Tab = "prefs" | "java" | "res" | "dir";
const tab = ref<Tab>("prefs");
const tabs: [Tab, string][] = [["prefs", "Preferences"], ["java", "Java"], ["res", "Resources"], ["dir", "Directory"]];

// ----- preferences -----
const accent = computed(() => app.settings.accent ?? DEFAULT_ACCENT);
async function commit() {
  applyTheme(app.settings);
  await saveSettings({ ...app.settings });
}
async function setAccent(c: [number, number, number]) {
  app.settings.accent = c;
  await commit();
}
async function setGlass(on: boolean) {
  app.settings.glass = on;
  await commit();
}
async function setDock(v: number) {
  app.settings.dock = v;
  await commit();
}

// ----- java -----
const javaMsg = ref("");
const javaOk = ref(true);
async function browseJava() {
  const p = await pickFile("Java", []);
  if (p) {
    app.settings.java_path = p;
    await commit();
  }
}
async function checkJava() {
  const p = app.settings.java_path.trim() || "java";
  try {
    javaMsg.value = `OK: ${await testJava(p)}`;
    javaOk.value = true;
  } catch (e) {
    javaMsg.value = `Failed: ${e}`;
    javaOk.value = false;
  }
}

// ----- resources -----
const usage = ref<Usage | null>(null);
const resMsg = ref("");
async function scan() {
  usage.value = null;
  usage.value = await scanStorage();
}
async function clean(items: { path: string }[], what: string) {
  const failed = await deletePaths(items.map((i) => i.path));
  resMsg.value = failed ? `${what}: ${failed} item(s) could not be removed` : `${what} removed`;
  await scan();
}
const sum = (l: { size: number }[]) => l.reduce((a, i) => a + i.size, 0);

// ----- directory -----
const loc = ref<Locations | null>(null);
const mig = ref<Mig | null>(null);
const newDir = ref("");
const deleteOld = ref(true);
const cfKey = ref("");
const dirErr = ref("");
let timer: number | undefined;

async function chooseDir() {
  const p = await pickFolder();
  if (p) newDir.value = p;
}
async function startMove() {
  dirErr.value = "";
  try {
    await migrateData(newDir.value, deleteOld.value);
    poll();
  } catch (e) {
    dirErr.value = String(e);
  }
}
function poll() {
  window.clearInterval(timer);
  timer = window.setInterval(async () => {
    mig.value = await migrationState();
    if (!mig.value.running) {
      window.clearInterval(timer);
      loc.value = await locations();
    }
  }, 300);
}
async function saveKey() {
  await saveCurseforgeKey(cfKey.value);
  loc.value = await locations();
  cfKey.value = "";
}
const migPct = computed(() => (mig.value && mig.value.total > 0 ? Math.round((mig.value.done / mig.value.total) * 100) : 0));

onMounted(async () => {
  loc.value = await locations();
  void scan();
});
onUnmounted(() => window.clearInterval(timer));
</script>

<template>
  <Modal title="App settings" :width="640" @close="emit('close')">
    <div class="tabs-row"><button v-for="t in tabs" :key="t[0]" class="chip" :class="{ on: tab === t[0] }" @click="tab = t[0]">{{ t[1] }}</button></div>

    <section v-if="tab === 'prefs'" class="stack">
      <strong>Accent colour</strong>
      <div class="row sw">
        <button v-for="p in ACCENT_PRESETS" :key="p[0]" class="swatch" :class="{ on: accent.join() === p[1].join() }" :style="{ background: `rgb(${p[1].join(' ')})` }" :title="p[0]" @click="setAccent(p[1])" />
        <input type="color" :value="rgbToHex(accent)" title="Custom" @change="setAccent(hexToRgb(($event.target as HTMLInputElement).value))" />
      </div>
      <strong>Look</strong>
      <div class="row">
        <button class="card pref" :class="{ sel: !app.settings.glass }" @click="setGlass(false)">Flat<span class="muted">Solid panels (default)</span></button>
        <button class="card pref" :class="{ sel: app.settings.glass }" @click="setGlass(true)">Glass<span class="muted">Frosted glass over a wallpaper</span></button>
      </div>
      <strong>Dock</strong>
      <div class="row">
        <button class="card pref prev" :class="{ sel: app.settings.dock === 0 }" @click="setDock(0)"><DockPreview :variant="0" />Floating<span class="muted">Centred capsule</span></button>
        <button class="card pref prev" :class="{ sel: app.settings.dock === 1 }" @click="setDock(1)"><DockPreview :variant="1" />Variant 1<span class="muted">Full-width bar</span></button>
      </div>
    </section>

    <section v-else-if="tab === 'java'" class="stack">
      <label>Default Java executable <span class="muted">(empty = managed runtime per Minecraft version)</span></label>
      <div class="row">
        <input v-model="app.settings.java_path" class="inp grow" placeholder="auto" @blur="commit" />
        <button class="btn" @click="browseJava">Browse…</button>
        <button class="btn" @click="checkJava">Test</button>
      </div>
      <div v-if="javaMsg" :class="javaOk ? 'ok' : 'err'">{{ javaMsg }}</div>
      <div class="muted">Per-instance Java is set on the instance page.</div>
    </section>

    <section v-else-if="tab === 'res'" class="stack">
      <p v-if="!usage" class="muted">Scanning…</p>
      <template v-else>
        <div class="row"><strong class="grow">Total {{ fmtBytes(usage.total) }}</strong><button class="btn" @click="scan">Rescan</button></div>
        <div v-for="p in usage.parts" :key="p[0]" class="row"><span class="grow">{{ p[0] }}</span><span class="muted">{{ fmtBytes(p[1]) }}</span></div>
        <div class="row"><span class="grow">Cache (installers, downloads, natives)</span><span class="muted">{{ fmtBytes(sum(usage.cache)) }}</span><button class="btn" :disabled="!usage.cache.length" @click="clean(usage.cache, 'Cache')">Clean</button></div>
        <div class="row"><span class="grow">Unused game versions ({{ usage.unused_versions.length }})</span><span class="muted">{{ fmtBytes(sum(usage.unused_versions)) }}</span><button class="btn" :disabled="!usage.unused_versions.length" @click="clean(usage.unused_versions, 'Unused versions')">Clean</button></div>
        <div class="row"><span class="grow">Orphan instance folders ({{ usage.orphans.length }})</span><span class="muted">{{ fmtBytes(sum(usage.orphans)) }}</span><button class="btn" :disabled="!usage.orphans.length" @click="clean(usage.orphans, 'Orphans')">Clean</button></div>
        <strong>Managed Java runtimes</strong>
        <div v-if="!usage.runtimes.length" class="muted">None downloaded yet.</div>
        <div v-for="r in usage.runtimes" :key="r.path" class="row"><span class="grow">{{ r.name }}</span><span class="muted">{{ fmtBytes(r.size) }}</span><button class="btn" @click="clean([r], r.name)">Delete</button></div>
        <div v-if="resMsg" class="ok">{{ resMsg }}</div>
      </template>
    </section>

    <section v-else class="stack">
      <template v-if="loc">
        <strong>App data folder</strong>
        <div class="row"><code class="grow">{{ loc.data }}</code><button class="btn" @click="openPath(loc.data)">Open</button></div>
        <div class="row"><input v-model="newDir" class="inp grow" placeholder="New location…" /><button class="btn" @click="chooseDir">Browse…</button></div>
        <label class="row"><input v-model="deleteOld" type="checkbox" /> Delete the old folder after copying</label>
        <div class="row"><button class="btn accent" :disabled="!newDir || mig?.running" @click="startMove">Move data</button></div>
        <div v-if="mig?.running" class="stack"><span class="muted">{{ mig.stage }}</span><div class="bar"><i :style="{ width: migPct + '%' }" /></div></div>
        <div v-if="mig?.result && 'Ok' in mig.result" class="ok">{{ mig.result.Ok }}</div>
        <div v-if="mig?.result && 'Err' in mig.result" class="err">{{ mig.result.Err }}</div>
        <div v-if="dirErr" class="err">{{ dirErr }}</div>
        <strong>Config file</strong>
        <div class="row"><code class="grow">{{ loc.config }}</code><button class="btn" @click="openPath(loc.config)">Open</button></div>
        <strong>CurseForge API key <span class="muted">{{ loc.curseforge_key_set ? "(set)" : "(not set)" }}</span></strong>
        <div class="row"><input v-model="cfKey" class="inp grow" placeholder="paste a key to replace" /><button class="btn" :disabled="!cfKey" @click="saveKey">Save</button></div>
      </template>
    </section>
  </Modal>
</template>

<style scoped>
.sw { flex-wrap: wrap; }
.swatch { width: 30px; height: 30px; border-radius: 50%; border: 2px solid transparent; }
.swatch.on { border-color: #fff; }
.pref { display: grid; gap: 2px; text-align: left; border: 2px solid transparent; min-width: 200px; }
.prev { width: 280px; }
.pref.sel { border-color: var(--accent); }
code { background: var(--card); padding: 4px 8px; border-radius: 8px; overflow-wrap: anywhere; }
</style>
