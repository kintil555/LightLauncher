<script setup lang="ts">
import { computed, ref, watch } from "vue";
import { useRoute, useRouter } from "vue-router";
import {
  contentDelete, contentToggle, deleteInstance, duplicateInstance, instanceContent, instanceLogs, listInstances, onProgress,
  openInstanceFolder, pickFile, play, runningInstances, stop, testJava, updateInstance, type Folder, type Instance,
} from "../api";
import PackPick from "../components/PackPick.vue";
import { loaderLabel } from "../lib/format";

const route = useRoute();
const router = useRouter();
const id = computed(() => String(route.params.id));
const inst = ref<Instance | null>(null);
const state = ref<boolean | undefined>(undefined); // undefined = idle, false = preparing, true = running
const error = ref("");
const armed = ref(false);
const packOpen = ref(false);

type TabId = Folder | "logs" | "settings";
const tabs: [TabId, string][] = [
  ["mods", "Mods"], ["resourcepacks", "Resource packs"], ["shaderpacks", "Shaders"],
  ["datapacks", "Datapacks"], ["saves", "Worlds"], ["logs", "Logs"], ["settings", "Settings"],
];
const tab = ref<TabId>("mods");
const items = ref<string[]>([]);
const logs = ref<string[]>([]);
const javaMsg = ref("");

async function refresh() {
  try {
    const cur = (await listInstances()).find((i) => i.id === id.value) ?? null;
    // keep the form untouched while the person edits settings
    if (!inst.value || tab.value !== "settings") inst.value = cur;
    const run = await runningInstances();
    state.value = id.value in run ? run[id.value] : undefined;
    if (tab.value === "logs") logs.value = await instanceLogs(id.value);
    else if (tab.value !== "settings") items.value = await instanceContent(id.value, tab.value);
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
const dup = () => run(async () => router.push(`/instances/${(await duplicateInstance(id.value)).id}`));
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
const save = () => inst.value && run(() => updateInstance(inst.value!));
async function browseJava() {
  const p = await pickFile("Java", []);
  if (p && inst.value) {
    inst.value.java = p;
    await save();
  }
}
async function checkJava() {
  try {
    javaMsg.value = `OK: ${await testJava(inst.value?.java === "java" ? "java" : inst.value!.java)}`;
  } catch (e) {
    javaMsg.value = `Failed: ${e}`;
  }
}
const disabled = (n: string) => n.endsWith(".disabled");
const toggleable = computed(() => tab.value === "mods" || tab.value === "resourcepacks" || tab.value === "shaderpacks");
</script>

<template>
  <div v-if="inst">
    <div class="row head">
      <h2>{{ inst.name }}</h2>
      <span class="muted">{{ loaderLabel(inst.loader) }} {{ inst.version }} {{ inst.loader_version }}</span>
      <span style="flex: 1" />
      <button v-if="state === undefined" class="btn accent" @click="run(() => play(id))">▶ Play</button>
      <button v-else class="btn danger" :disabled="state === false" @click="run(() => stop(id))">{{ state ? "⏹ Stop" : "Preparing…" }}</button>
      <button v-if="inst.modpack_id" class="btn" :disabled="state !== undefined" @click="packOpen = true">Update modpack</button>
      <button class="btn" @click="openInstanceFolder(id)">Open folder</button>
      <button class="btn" :disabled="state !== undefined" @click="dup">Duplicate</button>
      <button class="btn" :disabled="state !== undefined" @click="remove" @blur="armed = false">{{ armed ? "Click again to delete" : "Delete" }}</button>
    </div>
    <p v-if="error" class="err">{{ error }}</p>
    <div class="tabs-row"><button v-for="t in tabs" :key="t[0]" class="chip" :class="{ on: tab === t[0] }" @click="tab = t[0]">{{ t[1] }}</button></div>

    <pre v-if="tab === 'logs'" class="card logs">{{ logs.join("\n") || "No output yet." }}</pre>

    <div v-else-if="tab === 'settings'" class="card stack form">
      <label>Name</label><input v-model="inst.name" class="inp" @blur="save" />
      <label>Max memory: {{ inst.max_ram }} MB</label>
      <input v-model.number="inst.max_ram" type="range" min="512" max="16384" step="256" @change="save" />
      <label>Java <span class="muted">("java" = managed runtime)</span></label>
      <div class="row"><input v-model="inst.java" class="inp grow" @blur="save" /><button class="btn" @click="browseJava">Browse…</button><button class="btn" @click="checkJava">Test</button></div>
      <div v-if="javaMsg" class="muted">{{ javaMsg }}</div>
      <label>JVM arguments</label><input v-model="inst.java_args as string" class="inp" @blur="save" />
      <label>Environment variables <span class="muted">(KEY=VALUE per line)</span></label><textarea v-model="inst.env_vars as string" class="inp" rows="3" @blur="save" />
      <label class="row"><input v-model="inst.fullscreen as boolean" type="checkbox" @change="save" /> Fullscreen</label>
      <div class="row"><label>Window</label><input v-model.number="inst.width as number" class="inp num" type="number" min="0" @blur="save" /> × <input v-model.number="inst.height as number" class="inp num" type="number" min="0" @blur="save" /><span class="muted">0 = game default</span></div>
      <label>Command before launch</label><input v-model="inst.pre_launch as string" class="inp" @blur="save" />
      <label>Wrapper command <span class="muted">(e.g. gamemoderun)</span></label><input v-model="inst.wrapper as string" class="inp" @blur="save" />
      <label>Command after exit</label><input v-model="inst.post_exit as string" class="inp" @blur="save" />
    </div>

    <div v-else class="card">
      <p v-if="!items.length" class="muted">Empty. Add content from Discover.</p>
      <div v-for="n in items" :key="n" class="row file">
        <span class="grow" :class="{ off: disabled(n) }">{{ n }}</span>
        <button v-if="toggleable" class="btn" @click="run(() => contentToggle(id, tab as Folder, n))">{{ disabled(n) ? "Enable" : "Disable" }}</button>
        <button v-if="tab !== 'saves'" class="btn" @click="run(() => contentDelete(id, tab as Folder, n))">Remove</button>
      </div>
    </div>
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
