<script setup lang="ts">
import { computed, ref, watch } from "vue";
import { useRoute, useRouter } from "vue-router";
import {
  contentDelete, contentToggle, instanceContent, instanceLogs, listInstances, onProgress,
  openInstanceFolder, play, runningInstances, stop, type Folder, type Instance,
} from "../api";
import Icon from "../components/Icon.vue";
import InstanceSettings from "../components/InstanceSettings.vue";
import PackPick from "../components/PackPick.vue";
import { loaderLabel } from "../lib/format";

const route = useRoute();
const router = useRouter();
const id = computed(() => String(route.params.id));
const inst = ref<Instance | null>(null);
const state = ref<boolean | undefined>(undefined); // undefined = idle, false = preparing, true = running
const error = ref("");
const packOpen = ref(false);
const setOpen = ref(false);

type TabId = Folder | "logs";
const tabs: [TabId, string][] = [
  ["mods", "Mods"], ["resourcepacks", "Resource packs"], ["shaderpacks", "Shaders"],
  ["datapacks", "Datapacks"], ["saves", "Worlds"], ["logs", "Logs"],
];
const tab = ref<TabId>("mods");
const items = ref<string[]>([]);
const logs = ref<string[]>([]);

async function refresh() {
  try {
    const cur = (await listInstances()).find((i) => i.id === id.value) ?? null;
    inst.value = cur;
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
const afterDup = (nid: string) => { setOpen.value = false; router.push(`/instances/${nid}`); };
const afterDel = () => { setOpen.value = false; router.replace("/instances"); };
const disabled = (n: string) => n.endsWith(".disabled");
const toggleable = computed(() => tab.value === "mods" || tab.value === "resourcepacks" || tab.value === "shaderpacks");
</script>

<template>
  <div v-if="inst">
    <div class="row head">
      <h2>{{ inst.name }}</h2>
      <span class="muted">{{ loaderLabel(inst.loader) }} {{ inst.version }} {{ inst.loader_version }}</span>
      <span style="flex: 1" />
      <button v-if="state === undefined" class="btn accent" @click="run(() => play(id))"><Icon n="play" :size="15" />Play</button>
      <button v-else class="btn danger" :disabled="state === false" @click="run(() => stop(id))"><Icon v-if="state" n="stop" :size="15" />{{ state ? "Stop" : "Preparing…" }}</button>
      <button v-if="inst.modpack_id" class="btn" :disabled="state !== undefined" @click="packOpen = true">Update modpack</button>
      <button class="btn" @click="openInstanceFolder(id)"><Icon n="folder" :size="16" />Open folder</button>
      <button class="btn" @click="setOpen = true"><Icon n="gear" :size="16" />Settings</button>
    </div>
    <p v-if="error" class="err">{{ error }}</p>
    <div class="tabs-row"><button v-for="t in tabs" :key="t[0]" class="chip" :class="{ on: tab === t[0] }" @click="tab = t[0]">{{ t[1] }}</button></div>

    <pre v-if="tab === 'logs'" class="card logs">{{ logs.join("\n") || "No output yet." }}</pre>

    <div v-else class="card">
      <p v-if="!items.length" class="muted">Empty. Add content from Discover.</p>
      <div v-for="n in items" :key="n" class="row file">
        <span class="grow" :class="{ off: disabled(n) }">{{ n }}</span>
        <button v-if="toggleable" class="btn" @click="run(() => contentToggle(id, tab as Folder, n))">{{ disabled(n) ? "Enable" : "Disable" }}</button>
        <button v-if="tab !== 'saves'" class="btn" @click="run(() => contentDelete(id, tab as Folder, n))">Remove</button>
      </div>
    </div>
    <InstanceSettings v-if="setOpen" :inst="inst" :running="state !== undefined" @close="setOpen = false; refresh()" @duplicated="afterDup" @deleted="afterDel" />
    <PackPick v-if="packOpen" :project="inst.modpack_id" :update="id" @close="packOpen = false" />
  </div>
  <p v-else class="muted">Instance not found.</p>
</template>

<style scoped>
.head h2 { margin: 0; }
.head { flex-wrap: wrap; }
.logs { max-height: 60vh; overflow: auto; font: 12px/1.4 ui-monospace, Consolas, monospace; white-space: pre-wrap; margin: 0; }
.form { max-width: 620px; }
.num { width: 90px; }
.file { padding: 4px 0; }
.off { opacity: .5; text-decoration: line-through; }
textarea.inp { resize: vertical; }
</style>
