<script setup lang="ts">
import { onMounted, reactive, ref } from "vue";
import { deleteInstance, duplicateInstance, instanceInfo, openInstanceFolder, openPath, pickFile, testJava, updateInstance, type InstInfo, type Instance } from "../api";
import { loaderLabel } from "../lib/format";
import Icon from "./Icon.vue";
import Modal from "./Modal.vue";

const props = defineProps<{ inst: Instance; running: boolean }>();
const emit = defineEmits<{ close: []; duplicated: [id: string]; deleted: [] }>();

const TABS = ["General", "Installation", "Window", "Java and memory", "Launch hooks"];
const tab = ref(0);
const f = reactive<Instance>({ ...props.inst });
const armed = ref(false);
const msg = ref("");
const err = ref("");
const info = ref<InstInfo | null>(null);
onMounted(async () => (info.value = await instanceInfo(props.inst.id).catch(() => null)));
const openMods = () => info.value && openPath(`${info.value.dir}${info.value.dir.includes("\\") ? "\\" : "/"}mods`);
const kindLabel = (k: string) => ({ release: "Release", snapshot: "Snapshot", old_beta: "Beta", old_alpha: "Alpha" } as Record<string, string>)[k] ?? k;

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
    emit("deleted");
  });
}
</script>

<template>
  <Modal title="Instance settings" :width="560" @close="emit('close')">
    <div class="tabs-row">
      <button v-for="(t, i) in TABS" :key="t" class="chip" :class="{ on: tab === i }" @click="tab = i">{{ t }}</button>
    </div>
    <p v-if="err" class="err">{{ err }}</p>
    <div class="body">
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
        <h4>Platform</h4><div>{{ loaderLabel(f.loader) }}</div>
        <h4>Game version</h4><div>{{ kindLabel(f.kind) }} {{ f.version }}</div>
        <template v-if="f.loader !== 'vanilla'"><h4>Loader version</h4><div>{{ f.loader_version }}  •  {{ info?.loader_installed ? "installed" : "not installed" }}</div></template>
        <template v-if="f.modpack_id"><h4>Modpack</h4><div>{{ f.modpack_id }} • version {{ f.modpack_version }}</div><p class="hint">Update it from the instance page.</p></template>
        <p class="hint">The game version and loader are fixed when an instance is created. Create a new instance to change them.</p>
        <button class="btn" @click="openMods">Open mods folder</button>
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
        <div class="row"><input v-model.number="f.max_ram" class="grow" type="range" min="512" max="16384" step="256" @change="save" /><b>{{ f.max_ram }} MB</b></div>
        <h4>Java arguments</h4>
        <p class="hint">Extra JVM arguments, separated by spaces.</p>
        <input v-model="f.java_args as string" class="inp" placeholder="-XX:+UseG1GC -Dfoo=bar" @blur="save" />
        <h4>Environment variables</h4>
        <p class="hint">One KEY=VALUE per line.</p>
        <textarea v-model="f.env_vars as string" class="inp" rows="3" placeholder="KEY=VALUE" @blur="save" />
      </template>

      <template v-else>
        <h4>Pre-launch</h4><p class="hint">Runs before the game starts. If it fails, the launch is cancelled.</p>
        <input v-model="f.pre_launch as string" class="inp" placeholder="echo starting" @blur="save" />
        <h4>Wrapper</h4><p class="hint">Command the java command is wrapped in, e.g. gamemoderun.</p>
        <input v-model="f.wrapper as string" class="inp" placeholder="gamemoderun" @blur="save" />
        <h4>Post-exit</h4><p class="hint">Runs after the game closes.</p>
        <input v-model="f.post_exit as string" class="inp" placeholder="echo done" @blur="save" />
        <p class="hint">Hooks run in the instance folder with INST_ID, INST_NAME, INST_DIR and INST_MC_VER set.</p>
      </template>
    </div>
  </Modal>
</template>

<style scoped>
.body { display: grid; gap: 8px; align-content: start; height: 380px; overflow: auto; padding-right: 6px; }
h4 { margin: 8px 0 0; font-size: 15px; }
.hint { margin: 0; font-size: 12.5px; color: var(--muted); }
.num { width: 96px; }
.off { opacity: .5; }
textarea.inp { resize: vertical; }
.btn { justify-self: start; }
input[type="range"] { accent-color: var(--accent); }
input[type="checkbox"] { accent-color: var(--accent); }
</style>
