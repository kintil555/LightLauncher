<script setup lang="ts">
import { computed, nextTick, onMounted, onUnmounted, ref, watch } from "vue";
import { useRoute } from "vue-router";
import { gameVersions, instanceWorlds, mapHide, mapShow, type World } from "../api";
import { app } from "../app";
import Select from "../components/Select.vue";

// WKD World Explorer in a native child webview (an iframe cannot fill the site's seed form).
// The seed / version travel in the URL fragment; an init script inside the page reads them.
const route = useRoute();
const area = ref<HTMLDivElement>();
const seed = ref("");
const version = ref("");
const versions = ref<string[]>([]);
const pickInst = ref("");
const worlds = ref<World[]>([]);
const source = ref("");
const worldSel = ref(-1);
const error = ref("");
let applied: { seed: string; version: string } | null = null;
let ro: ResizeObserver | undefined;
// The native webview sits above all HTML: once the page is gone it must never come back,
// or it swallows every click on the next page (async calls can finish after unmount).
let alive = true;

const hidden = computed(() => app.accountOpen || app.settingsOpen || app.newOpen || Object.values(app.overlays).some(Boolean));

function url(): string {
  const frag: string[] = [];
  const s = seed.value.trim();
  if (s) frag.push(`lbseed=${encodeURIComponent(seed.value.trim())}`);
  if (version.value) frag.push(`lbver=${encodeURIComponent(version.value)}`);
  return `https://wkd.gg/minecraft/world-explorer/?latest=release#${frag.join("&")}`;
}

// Calls are serialised: a resize burst used to fire many overlapping map_show calls at the native side.
let running = false;
let again = false;
async function place() {
  if (running) {
    again = true;
    return;
  }
  running = true;
  try {
    do {
      again = false;
      const el = area.value;
      if (!alive || !el || hidden.value) break;
      const r = el.getBoundingClientRect();
      if (r.width < 10 || r.height < 10) break;
      try {
        await mapShow(url(), r.left, r.top, r.width, r.height);
        if (!alive || hidden.value) await mapHide();
      } catch (e) {
        error.value = String(e);
      }
    } while (again);
  } finally {
    running = false;
  }
}

/** Load the typed seed / chosen version into the map (not on every keystroke). */
function load() {
  applied = { seed: seed.value, version: version.value };
  void place();
}

async function pickInstance() {
  await nextTick();
  worldSel.value = -1;
  worlds.value = pickInst.value ? await instanceWorlds(pickInst.value) : [];
}
function pickWorld(i: number) {
  worldSel.value = i;
  const w = worlds.value[i];
  if (!w) return;
  if (w.seed) {
    seed.value = w.seed;
    source.value = w.name;
  }
  const iv = app.instances.find((x) => x.id === pickInst.value)?.version ?? "";
  version.value = w.version && versions.value.includes(w.version) ? w.version : versions.value.includes(iv) ? iv : "";
  load();
}

onMounted(async () => {
  try {
    versions.value = (await gameVersions()).filter((v) => v.kind === "release").map((v) => v.id);
  } catch (e) {
    error.value = String(e);
  }
  if (!alive) return;
  if (area.value) {
    ro = new ResizeObserver(() => void place());
    ro.observe(area.value);
  }
  window.addEventListener("resize", place);
  if (route.query.inst) {
    // "Open in Seed Map" from the instance Worlds tab
    pickInst.value = String(route.query.inst);
    await pickInstance();
    if (!alive) return;
    const wi = worlds.value.findIndex((w) => w.name === route.query.world);
    if (wi >= 0) pickWorld(wi);
  }
  load();
});
onUnmounted(() => {
  alive = false;
  ro?.disconnect();
  window.removeEventListener("resize", place);
  void mapHide();
});
watch(hidden, (h) => {
  if (h) void mapHide();
  else void place();
});
watch(version, () => {
  if (applied && version.value !== applied.version) load();
});
</script>

<template>
  <div class="page-map">
    <div class="row top">
      <h2>Seed Map</h2><span v-if="source" class="muted">• {{ source }}</span>
      <label>Seed</label>
      <input v-model="seed" class="inp" placeholder="number or text" @input="source = ''" @keydown.enter="load" />
      <button class="btn" @click="load">Load</button>
      <Select v-model="version" :options="[{ value: '', label: 'Latest' }, ...versions.map((v) => ({ value: v, label: v }))]" />
      <Select v-model="pickInst" placeholder="From instance…" :options="app.instances.map((i) => ({ value: i.id, label: i.name }))" @update:model-value="pickInstance" />
      <Select v-if="pickInst" v-model="worldSel" :placeholder="worlds.length ? 'World…' : 'No worlds'" :options="worlds.map((w, i) => ({ value: i, label: `${w.name}  ${w.version ?? ''}` }))" @update:model-value="pickWorld(Number($event))" />
    </div>
    <p v-if="error" class="err">{{ error }}</p>
    <div ref="area" class="area card" />
  </div>
</template>

<style scoped>
.page-map { display: grid; grid-template-rows: auto auto 1fr; height: calc(100vh - 60px - 96px); gap: 8px; }
.top { flex-wrap: wrap; }
h2 { margin: 0; }
.area { min-height: 200px; padding: 0; }
</style>
