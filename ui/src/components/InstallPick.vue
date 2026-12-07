<script setup lang="ts">
import { ref } from "vue";
import { installContent } from "../api";
import { app } from "../app";
import { loaderLabel } from "../lib/format";
import Modal from "./Modal.vue";
import NewInstance from "./NewInstance.vue";
import Select from "./Select.vue";

/** "Install to…": choose an existing instance or create a new one for this project. */
const props = defineProps<{ project: string; title: string; ptype: string }>();
const emit = defineEmits<{ close: []; done: [msg: string] }>();
const sel = ref(app.instances[0]?.id ?? "");
const error = ref("");
const creating = ref(false);

async function go() {
  try {
    await installContent(sel.value, props.project, props.title, props.ptype);
    emit("done", `Installing ${props.title}… (see downloads)`);
    emit("close");
  } catch (e) {
    error.value = String(e);
  }
}
</script>

<template>
  <NewInstance v-if="creating" :pending="{ project, title, ptype }" @close="creating = false" @created="emit('done', `Creating an instance for ${title}…`); emit('close')" />
  <Modal v-else title="Install to…" :width="400" @close="emit('close')">
    <div class="ok">{{ title }}</div>
    <p class="muted">Choose where this goes.</p>
    <Select v-if="app.instances.length" v-model="sel" label="Instance" :options="app.instances.map((i) => ({ value: i.id, label: `${i.name} (${loaderLabel(i.loader)} ${i.version})` }))" />
    <p v-else class="muted">No instances yet.</p>
    <p v-if="error" class="err">{{ error }}</p>
    <div class="row"><button class="btn accent" :disabled="!sel" @click="go">Install</button><button class="btn" @click="creating = true">+ New instance</button></div>
  </Modal>
</template>
