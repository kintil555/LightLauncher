<script setup lang="ts">
import Icon from "./Icon.vue";
import { computed, ref, watch } from "vue";
import { setOverlay } from "../app";
import { clearFinishedDownloads, downloads, onProgress, type Download } from "../api";

const list = ref<Download[]>([]);
const open = ref(false);
watch(open, (v) => setOverlay("downloads", v));

onProgress(async () => {
  list.value = await downloads().catch(() => list.value);
});

const running = computed(() => list.value.filter((d) => d.status === "running"));
const frac = computed(() => {
  const t = running.value.reduce((a, d) => a + d.total, 0);
  return t > 0 ? Math.min(1, running.value.reduce((a, d) => a + d.done, 0) / t) : 0;
});
const pct = (d: Download) => (d.total > 0 ? Math.min(100, Math.round((d.done / d.total) * 100)) : 0);
const failed = (d: Download) => (typeof d.status === "object" ? d.status.failed : "");
const size = (d: Download) => (d.count ? `${d.done}/${d.total}` : `${(d.done / 1048576).toFixed(1)} / ${(d.total / 1048576).toFixed(1)} MB`);
</script>

<template>
  <div class="dl">
    <button class="btn" :class="{ accent: running.length }" title="Downloads" @click="open = !open"><Icon n="download" :size="16" /><template v-if="running.length">{{ Math.round(frac * 100) }}%</template></button>
    <div v-if="open" class="card pop">
      <div class="row"><strong class="grow">Downloads</strong><button class="btn" @click="clearFinishedDownloads()">Clear finished</button></div>
      <p v-if="!list.length" class="muted">Nothing downloading.</p>
      <div v-for="d in list" :key="d.id" class="item">
        <div class="row"><span class="grow">{{ d.label }}</span><span class="muted">{{ d.status === "done" ? "Done" : failed(d) ? "Failed" : size(d) }}</span></div>
        <div v-if="d.status === 'running'" class="bar"><i :style="{ width: pct(d) + '%' }" /></div>
        <div v-if="failed(d)" class="err">{{ failed(d) }}</div>
      </div>
    </div>
  </div>
</template>

<style scoped>
.pop { position: fixed; right: 16px; top: 64px; width: 360px; max-height: 60vh; overflow: auto; display: grid; gap: 10px; background: var(--modal); z-index: 20; }
.item { display: grid; gap: 4px; }
</style>
