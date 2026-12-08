<script setup lang="ts">
import { onMounted, ref } from "vue";
import { installModpack, projectVersionsAll, versionLabel, type ProjVersion } from "../api";
import Modal from "./Modal.vue";
import Select from "./Select.vue";

/** Version chooser for installing (or updating, `update` = instance id) a modpack. */
const props = defineProps<{ project: string; update?: string; icon?: string }>();
const emit = defineEmits<{ close: [] }>();
const versions = ref<ProjVersion[] | null>(null);
const sel = ref(0);
const error = ref("");

onMounted(async () => {
  try {
    versions.value = await projectVersionsAll(props.project);
  } catch (e) {
    error.value = String(e);
  }
});

async function go() {
  const v = versions.value?.[sel.value];
  if (!v) return;
  try {
    await installModpack(props.project, v.id, v.url, v.filename, props.update ?? null, props.icon || null);
    emit("close");
  } catch (e) {
    error.value = String(e);
  }
}
</script>

<template>
  <Modal :title="update ? 'Update modpack' : 'Install modpack'" @close="emit('close')">
    <p v-if="error" class="err">{{ error }}</p>
    <p v-else-if="!versions" class="muted">Loading versions…</p>
    <p v-else-if="!versions.length" class="muted">No versions published.</p>
    <template v-else>
      <Select v-model="sel" label="Version" :options="versions.map((v, i) => ({ value: i, label: versionLabel(v) }))" />
      <div class="row"><button class="btn accent" @click="go">{{ update ? "Update" : "Install" }}</button></div>
    </template>
  </Modal>
</template>
