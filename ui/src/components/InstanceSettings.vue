<script setup lang="ts">
import { computed, onMounted, reactive, ref } from "vue";
import { deleteInstance, duplicateInstance, exportWorld, instanceInfo, instanceWorlds, openInstanceFolder, openPath, pickFile, reinstallInstance, testJava, totalRam, updateInstance, type InstInfo, type Instance, type World } from "../api";
import { app, refreshApp } from "../app";
import { forgetIcon } from "../lib/instanceIcon";
import { loaderIcon, loaderLabel } from "../lib/format";
import { useLoaderPick } from "../lib/loaderPick";
import Icon from "./Icon.vue";
import LoaderPicker from "./LoaderPicker.vue";
import Modal from "./Modal.vue";

const props = defineProps<{ inst: Instance; running: boolean }>();
const emit = defineEmits<{ close: []; duplicated: [id: string]; deleted: [] }>();

// Modrinth App layout: sidebar of sections, content on the right.
const TABS: [string, string][] = [["General", "info"], ["Installation", "wrench"], ["Window", "window"], ["Java and memory", "coffee"], ["Launch hooks", "code"], ["Worlds", "map"]];
const tab = ref(0);
const f = reactive<Instance>({ ...props.inst });
// slider stops at physical RAM minus 2 GB for the OS (16 GB when unknown); the launcher also clamps at launch
const ramMax = ref(16384);
onMounted(async () => {
  const t = await totalRam().catch(() => 0);
  if (t > 0) ramMax.value = Math.max(1024, Math.floor((t - 2048) / 256) * 256);
});
const armed = ref(false);
const msg = ref("");
const err = ref("");
const info = ref<InstInfo | null>(null);
onMounted(async () => (info.value = await instanceInfo(props.inst.id).catch(() => null)));

// ---- Installation: change Minecraft / loader version, or repair ----
const pick = useLoaderPick({ version: props.inst.version, loader: props.inst.loader, loaderVersion: props.inst.loader_version });
onMounted(() => void pick.load());
const changed = computed(() => pick.version.value !== f.version || pick.loader.value !== f.loader || (pick.loader.value !== "vanilla" && pick.loaderVer.value !== f.loader_version));
const installing = ref(false);
async function install(change: boolean) {
  installing.value = true;
  msg.value = "";
  await run(async () => {
    const out = await reinstallInstance(f.id, change ? { version: pick.version.value, kind: pick.entry.value?.kind ?? f.kind, loader: pick.loader.value, loaderVersion: pick.loaderVer.value } : undefined);
    Object.assign(f, out);
    await refreshApp();
    msg.value = change ? "Installing the new version… (see downloads)" : "Repairing: missing files are downloaded again… (see downloads)";
  });
  installing.value = false;
}
const openMods = () => info.value && openPath(`${info.value.dir}${info.value.dir.includes("\\") ? "\\" : "/"}mods`);
const kindLabel = (k: string) => ({ release: "Release", snapshot: "Snapshot", old_beta: "Beta", old_alpha: "Alpha" } as Record<string, string>)[k] ?? k;

// ---- Worlds: export as WorldCard PNG ----
const worlds = ref<World[] | null>(null);
const exporting = ref("");
onMounted(() => void run(async () => (worlds.value = await instanceWorlds(props.inst.id))));
async function exportCard(w: World) {
  exporting.value = w.folder;
  msg.value = "";
  await run(async () => {
    const path = await exportWorld(f.id, w.folder);
    if (path) msg.value = `Saved: ${path}`;
  });
  exporting.value = "";
}

async function run(fn: () => Promise<unknown>) {
  err.value = "";
  try {
    await fn();
  } catch (e) {
    err.value = String(e);
  }
}
const save = () => run(() => updateInstance({ ...f }));
async function browse() {
  const p = await pickFile("Select java executable", []);
  if (p) {
    f.java = p;
    await save();
  }
}
async function auto() {
  f.java = "java";
  await save();
}
async function check() {
  try {
    msg.value = `OK: ${await testJava(f.java)}`;
  } catch (e) {
    msg.value = `Failed: ${e}`;
  }
}
async function resetWindow() {
  f.fullscreen = false;
  f.width = 0;
  f.height = 0;
  await save();
}
const dup = () => run(async () => emit("duplicated", (await duplicateInstance(f.id)).id));
async function del() {
  if (!armed.value) {
    armed.value = true;
    return;
  }
  await run(async () => {
    await deleteInstance(f.id);
    // drop it from every list right away (sidebar, dock, grid), then resync with the backend
    app.instances = app.instances.filter((i) => i.id !== f.id);
    forgetIcon(f.id);
    emit("deleted");
    void refreshApp();
  });
}
</script>

<template>
  <Modal :title="`${f.name} · Settings`" :width="780" @close="emit('close')">
    <div class="split">
    <nav class="side">
      <button v-for="(t, i) in TABS" :key="t[0]" class="sbtn" :class="{ on: tab === i }" @click="tab = i; msg = ''"><Icon :n="t[1]" :size="17" />{{ t[0] }}</button>
    </nav>
    <div class="body">
      <p v-if="err" class="err">{{ err }}</p>
      <template v-if="tab === 0">
        <h4>Name</h4>
        <input v-model="f.name" class="inp" @blur="save" />
        <h4>Instance folder</h4>
        <p class="hint">{{ info?.dir }}</p>
        <button class="btn" @click="openInstanceFolder(f.id)"><Icon n="folder" :size="16" />Open folder</button>
        <h4>Duplicate instance</h4>
        <p class="hint">Creates a copy with all files, mods and worlds. It is not linked to the original.</p>
        <button class="btn" :disabled="running" @click="dup"><Icon n="copy" :size="16" />Duplicate</button>
        <h4>Delete instance</h4>
        <p class="hint">Permanently deletes the instance and everything in it. This cannot be undone.</p>
        <button class="btn dsoft" :disabled="running" @click="del" @blur="armed = false"><Icon n="trash" :size="16" />{{ armed ? "Click again to delete" : "Delete instance" }}</button>
        <p v-if="running" class="hint">Stop the instance to duplicate or delete it.</p>
      </template>

      <template v-else-if="tab === 1">
        <h4>Currently installed</h4>
        <div class="card row cur">
          <img :src="loaderIcon(f.loader)" width="36" height="36" alt="" />
          <div class="grow">
            <div>{{ loaderLabel(f.loader) }} {{ f.loader !== "vanilla" ? f.loader_version : "" }}</div>
            <div class="hint">Minecraft {{ f.version }}<template v-if="f.loader !== 'vanilla'">  •  {{ info?.loader_installed ? "loader installed" : "loader not installed" }}</template>  •  {{ info?.jar_ready ? "game files ready" : "game files missing" }}</div>
          </div>
        </div>
        <template v-if="f.modpack_id">
          <h4>Modpack</h4><div>{{ f.modpack_id }} • version {{ f.modpack_version }}</div>
          <p class="hint">This instance is linked to a modpack: its platform and versions come from the pack. Update it from the instance page.</p>
        </template>
        <template v-else>
          <h4>Change version</h4>
          <p class="hint">Mods made for another loader or Minecraft version may stop working after a change.</p>
          <LoaderPicker :pick="pick" :disabled="running || installing" />
          <p v-if="pick.error.value" class="err">{{ pick.error.value }}</p>
          <div class="row">
            <button class="btn accent" :disabled="!changed || !pick.valid.value || running || installing" @click="install(true)"><Icon n="download" :size="16" />Install</button>
            <button class="btn" :disabled="!changed" @click="pick.version.value = f.version; pick.loader.value = f.loader">Reset</button>
          </div>
        </template>
        <h4>Repair instance</h4>
        <p class="hint">Downloads missing or broken game files, libraries, assets and the loader again. Mods and worlds are kept.</p>
        <button class="btn" :disabled="running || installing" @click="install(false)"><Icon n="refresh" :size="16" />Repair</button>
        <p v-if="msg" class="ok hint">{{ msg }}</p>
        <p v-if="running" class="hint">Stop the instance to change or repair it.</p>
        <button class="btn" @click="openMods"><Icon n="folder" :size="16" />Open mods folder</button>
      </template>

      <template v-else-if="tab === 2">
        <h4>Fullscreen</h4>
        <p class="hint">Start the game in fullscreen (--fullscreen).</p>
        <label class="row"><input v-model="f.fullscreen" type="checkbox" @change="save" /> Launch in fullscreen</label>
        <h4>Window size</h4>
        <p class="hint">Width and height of the game window. 0 keeps the game default.</p>
        <div class="row" :class="{ off: f.fullscreen }">
          <span>Width</span><input v-model.number="f.width" class="inp num" type="number" min="0" max="7680" step="10" :disabled="f.fullscreen as boolean" @blur="save" />
          <span>Height</span><input v-model.number="f.height" class="inp num" type="number" min="0" max="4320" step="10" :disabled="f.fullscreen as boolean" @blur="save" />
        </div>
        <button class="btn" @click="resetWindow">Reset to default</button>
      </template>

      <template v-else-if="tab === 3">
        <h4>Java executable</h4>
        <p class="hint">"java" downloads and uses the right runtime automatically.</p>
        <div class="row"><input v-model="f.java" class="inp grow" @blur="save" /><button class="btn" @click="browse">Browse</button><button class="btn" @click="auto">Auto</button><button class="btn" @click="check">Test</button></div>
        <p v-if="msg" class="hint">{{ msg }}</p>
        <h4>Memory allocated</h4>
        <p class="hint">Maximum heap size (-Xmx).</p>
        <div class="row"><input v-model.number="f.max_ram" class="grow" type="range" min="512" :max="ramMax" step="256" @change="save" /><b>{{ f.max_ram }} MB</b></div>
        <h4>Java arguments</h4>
        <p class="hint">Extra JVM arguments, separated by spaces.</p>
        <input v-model="f.java_args as string" class="inp" placeholder="-XX:+UseG1GC -Dfoo=bar" @blur="save" />
        <h4>Environment variables</h4>
        <p class="hint">One KEY=VALUE per line.</p>
        <textarea v-model="f.env_vars as string" class="inp" rows="3" placeholder="KEY=VALUE" @blur="save" />
      </template>

      <template v-else-if="tab === 4">
        <h4>Pre-launch</h4><p class="hint">Runs before the game starts. If it fails, the launch is cancelled.</p>
        <input v-model="f.pre_launch as string" class="inp" placeholder="echo starting" @blur="save" />
        <h4>Wrapper</h4><p class="hint">Command the java command is wrapped in, e.g. gamemoderun.</p>
        <input v-model="f.wrapper as string" class="inp" placeholder="gamemoderun" @blur="save" />
        <h4>Post-exit</h4><p class="hint">Runs after the game closes.</p>
        <input v-model="f.post_exit as string" class="inp" placeholder="echo done" @blur="save" />
        <p class="hint">Hooks run in the instance folder with INST_ID, INST_NAME, INST_DIR and INST_MC_VER set.</p>
      </template>

      <template v-else>
        <h4>Export world</h4>
        <p class="hint">Saves a world as a PNG picture that is also a ZIP. Rename it to .zip and extract it to get the world folder.</p>
        <p class="hint">Share it as a file or document: apps that re-compress photos remove the world.</p>
        <p v-if="worlds && !worlds.length" class="hint">No worlds yet.</p>
        <div v-for="w in worlds ?? []" :key="w.folder" class="card row cur">
          <div class="grow">
            <div>{{ w.name }}</div>
            <div class="hint">{{ w.folder }}<template v-if="w.version">  •  {{ w.version }}</template></div>
          </div>
          <button class="btn" :disabled="running || exporting !== ''" @click="exportCard(w)"><Icon n="download" :size="16" />{{ exporting === w.folder ? "Exporting…" : "Export PNG" }}</button>
        </div>
        <p v-if="msg" class="ok hint">{{ msg }}</p>
        <p v-if="running" class="hint">Stop the instance to export a world.</p>
      </template>
    </div>
    </div>
  </Modal>
</template>

<style scoped>
.split { display: grid; grid-template-columns: 190px minmax(0, 1fr); gap: 16px; }
.side { display: grid; gap: 4px; align-content: start; padding-right: 12px; border-right: 1px solid var(--card-hover); }
.sbtn { display: flex; align-items: center; gap: 10px; height: 38px; padding: 0 12px; border: 0; border-radius: 10px; background: transparent; color: var(--muted); text-align: left; transition: background .12s, color .12s; }
.sbtn:hover { background: var(--card-hover); color: var(--text); }
.sbtn.on { background: color-mix(in srgb, var(--accent) 20%, transparent); color: var(--text); font-weight: 600; }
.cur { gap: 12px; padding: 12px; }
.cur img { object-fit: contain; }
.body { display: grid; gap: 8px; align-content: start; height: 460px; overflow: auto; padding-right: 6px; }
h4 { margin: 8px 0 0; font-size: 15px; }
.hint { margin: 0; font-size: 12.5px; color: var(--muted); }
.num { width: 96px; }
.off { opacity: .5; }
textarea.inp { resize: vertical; }
.btn { justify-self: start; }
input[type="range"] { accent-color: var(--accent); }
input[type="checkbox"] { accent-color: var(--accent); }
</style>
