<script setup lang="ts">
import { computed, ref, watch } from "vue";
import { useRoute, useRouter } from "vue-router";
import {
  deleteInstance, duplicateInstance, instanceContent, instanceLogs, listInstances, onProgress,
  openInstanceFolder, play, runningInstances, stop, type Folder, type Instance,
} from "../api";

const route = useRoute();
const router = useRouter();
const id = computed(() => String(route.params.id));
const inst = ref<Instance | null>(null);
const state = ref<boolean | undefined>(undefined); // undefined = idle, false = preparing, true = running
const error = ref("");
const armed = ref(false);

const tabs: [Folder | "logs", string][] = [
  ["mods", "Mods"], ["resourcepacks", "Resource packs"], ["shaderpacks", "Shaders"],
  ["datapacks", "Datapacks"], ["saves", "Worlds"], ["logs", "Logs"],
];
const tab = ref<Folder | "logs">("mods");
const items = ref<string[]>([]);
const logs = ref<string[]>([]);

async function refresh() {
  try {
    inst.value = (await listInstances()).find((i) => i.id === id.value) ?? null;
    const run = await runningInstances();
    state.value = id.value in run ? run[id.value] : undefined;
    if (tab.value === "logs") logs.value = await instanceLogs(id.value);
    else items.value = await instanceContent(id.value, tab.value);
  } catch (e) {
    error.value = String(e);
  }
}
onProgress(() => void refresh());
watch([tab, id], () => void refresh());

async function run(f: () => Promise<unknown>) {
  error.value = "";
  try {
    await f();
    await refresh();
  } catch (e) {
    error.value = String(e);
  }
}

async function dup() {
  await run(async () => {
    const c = await duplicateInstance(id.value);
    router.push(`/instances/${c.id}`);
  });
}

async function remove() {
  if (!armed.value) {
    armed.value = true;
    return;
  }
  await run(async () => {
    await deleteInstance(id.value);
    router.replace("/instances");
  });
}
</script>

<template>
  <div v-if="inst">
    <div class="row head">
      <h2>{{ inst.name }}</h2>
      <span class="muted">{{ inst.version }} · {{ inst.loader }} {{ inst.loader_version }}</span>
      <span style="flex: 1" />
      <button v-if="state === undefined" class="btn accent" @click="run(() => play(id))">Play</button>
      <button v-else class="btn danger" :disabled="state === false" @click="run(() => stop(id))">{{ state ? "Stop" : "Preparing…" }}</button>
      <button class="btn" @click="openInstanceFolder(id)">Open folder</button>
      <button class="btn" :disabled="state !== undefined" @click="dup">Duplicate</button>
      <button class="btn" :disabled="state !== undefined" @click="remove" @blur="armed = false">{{ armed ? "Click again to delete" : "Delete" }}</button>
    </div>
    <p v-if="error" class="err">{{ error }}</p>
    <div class="row tabs">
      <button v-for="t in tabs" :key="t[0]" class="btn" :class="{ accent: tab === t[0] }" @click="tab = t[0]">{{ t[1] }}</button>
    </div>
    <pre v-if="tab === 'logs'" class="card logs">{{ logs.join("\n") || "No output yet." }}</pre>
    <div v-else class="card">
      <p v-if="!items.length" class="muted">Empty.</p>
      <div v-for="f in items" :key="f">{{ f }}</div>
    </div>
  </div>
  <p v-else class="muted">Instance not found.</p>
</template>

<style scoped>
.head h2 { margin: 0; }
.tabs { margin: 12px 0; flex-wrap: wrap; }
.logs { max-height: 60vh; overflow: auto; font: 12px/1.4 ui-monospace, Consolas, monospace; white-space: pre-wrap; margin: 0; }
</style>
