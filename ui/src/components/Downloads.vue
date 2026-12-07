<script setup lang="ts">
import { computed, ref } from "vue";
import { clearFinishedDownloads, downloads, onProgress, type Download } from "../api";

const list = ref<Download[]>([]);
const open = ref(false);

onProgress(async () => {
  list.value = await downloads().catch(() => list.value);
});

const active = computed(() => list.value.filter((d) => d.status === "running").length);
const pct = (d: Download) => (d.total > 0 ? Math.min(100, Math.round((d.done / d.total) * 100)) : 0);
const failed = (d: Download) => (typeof d.status === "object" ? d.status.failed : "");
const size = (d: Download) => (d.count ? `${d.done}/${d.total}` : `${(d.done / 1048576).toFixed(1)} / ${(d.total / 1048576).toFixed(1)} MB`);
</script>

<template>
  <div v-if="list.length" class="dl">
    <button class="btn" @click="open = !open">⬇ {{ active ? `${active} running` : "Downloads" }}</button>
    <div v-if="open" class="card pop">
      <div class="row"><strong class="grow">Downloads</strong><button class="btn" @click="clearFinishedDownloads()">Clear finished</button></div>
      <div v-for="d in list" :key="d.id" class="item">
        <div class="row"><span class="grow">{{ d.label }}</span><span class="muted">{{ d.status === "done" ? "Done" : failed(d) ? "Failed" : size(d) }}</span></div>
        <div v-if="d.status === 'running'" class="bar"><i :style="{ width: pct(d) + '%' }" /></div>
        <div v-if="failed(d)" class="err">{{ failed(d) }}</div>
      </div>
    </div>
  </div>
</template>

<style scoped>
.dl { position: fixed; right: 16px; top: 10px; z-index: 10; }
.pop { position: absolute; right: 0; top: 40px; width: 360px; max-height: 60vh; overflow: auto; display: grid; gap: 10px; background: var(--panel); }
.grow { flex: 1; }
.item { display: grid; gap: 4px; }
</style>
