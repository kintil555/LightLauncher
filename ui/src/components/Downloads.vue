<script setup lang="ts">
// Downloads button + popup (egui `downloads_popup`). Opens by itself when a new download starts.
import { computed, ref, watch } from "vue";
import { clearFinishedDownloads, downloads, onProgress, type Download } from "../api";
import { setOverlay } from "../app";
import { fmtBytes } from "../lib/format";
import Icon from "./Icon.vue";

const list = ref<Download[]>([]);
const open = ref(false);
watch(open, (v) => setOverlay("downloads", v));

const seen = new Set<number>();
let primed = false;
async function refresh() {
  list.value = await downloads().catch(() => list.value);
  for (const d of list.value) {
    if (primed && !seen.has(d.id) && d.status === "running") open.value = true;
    seen.add(d.id);
  }
  primed = true;
}
onProgress(() => void refresh());

const newest = computed(() => [...list.value].reverse());
const running = computed(() => list.value.filter((d) => d.status === "running"));
const frac = computed(() => {
  const t = running.value.reduce((a, d) => a + d.total, 0);
  return t > 0 ? Math.min(1, running.value.reduce((a, d) => a + d.done, 0) / t) : 0;
});
const pct = (d: Download) => (d.status === "done" ? 100 : d.total > 0 ? Math.min(100, (d.done / d.total) * 100) : 0);
const failed = (d: Download) => (typeof d.status === "object" ? d.status.failed : "");
const state = (d: Download) =>
  d.status === "done" ? "Done" : failed(d) ? `Failed: ${failed(d)}` : d.count ? `${d.done} / ${d.total} files` : `${fmtBytes(d.done)} / ${fmtBytes(d.total)}`;
async function clear() {
  await clearFinishedDownloads();
  await refresh();
}
</script>

<template>
  <div>
    <button class="btn tall" :class="{ accent: running.length }" title="Downloads" @click="open = !open"><Icon n="download" :size="16" /><template v-if="running.length">{{ Math.floor(frac * 100) }}%</template></button>
    <div v-if="open" class="pop">
      <div class="row"><strong class="title grow">Downloads</strong><button class="btn sm" @click="clear">Clear finished</button></div>
      <p v-if="!list.length" class="muted">Nothing downloading.</p>
      <div v-for="d in newest" :key="d.id" class="item">
        <span>{{ d.label }}</span>
        <div class="progress"><i :style="{ width: pct(d) + '%' }" /></div>
        <span class="s" :class="d.status === 'done' ? 'ok' : failed(d) ? 'err' : 'muted'">{{ state(d) }}</span>
      </div>
    </div>
  </div>
</template>

<style scoped>
.pop { position: fixed; right: 16px; top: 60px; width: 368px; max-height: 60vh; overflow: auto; display: grid; gap: 10px; padding: 14px; background: var(--popup); border: 1px solid var(--card-hover); border-radius: 14px; box-shadow: 0 12px 32px rgba(0, 0, 0, .45); z-index: 30; }
.title { font-size: 18px; color: var(--accent); }
.item { display: grid; gap: 4px; }
.s { font-size: 13px; }
</style>
