<script setup lang="ts">
import { ref } from "vue";
import { useRouter } from "vue-router";
import { listInstances, onProgress, play, runningInstances, stop, type Instance } from "../api";

const router = useRouter();
const list = ref<Instance[]>([]);
const busy = ref<Record<string, boolean>>({});
const error = ref("");

async function refresh() {
  [list.value, busy.value] = await Promise.all([listInstances(), runningInstances()]);
}
onProgress(() => void refresh().catch((e) => (error.value = String(e))));

async function toggle(i: Instance) {
  error.value = "";
  try {
    if (i.id in busy.value) await stop(i.id);
    else await play(i.id);
    await refresh();
  } catch (e) {
    error.value = String(e);
  }
}
</script>

<template>
  <div>
    <p v-if="error" class="err">{{ error }}</p>
    <p v-if="!list.length" class="muted">No instances yet. Create one under Instances.</p>
    <div class="grid">
      <article v-for="i in list" :key="i.id" class="card inst" @click="router.push(`/instances/${i.id}`)">
        <strong>{{ i.name }}</strong>
        <span class="muted">{{ i.version }} · {{ i.loader }}</span>
        <button class="btn" :class="{ accent: !(i.id in busy), danger: i.id in busy }" @click.stop="toggle(i)">
          {{ i.id in busy ? (busy[i.id] ? "Stop" : "Preparing…") : "Play" }}
        </button>
      </article>
    </div>
  </div>
</template>

<style scoped>
.grid { display: grid; grid-template-columns: repeat(auto-fill, minmax(220px, 1fr)); gap: 10px; }
.inst { display: flex; flex-direction: column; gap: 6px; cursor: pointer; }
.inst:hover { background: var(--card-hover); }
</style>
