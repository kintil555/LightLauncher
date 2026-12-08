<script setup lang="ts">
// "Create instance", Modrinth style: name, loader chips (greyed when the Minecraft version has no build of that loader),
// game version, loader version. Creating installs everything (Java, loader, libraries, assets) right away.
import { onMounted, ref } from "vue";
import { useRouter } from "vue-router";
import { createInstance, installContent } from "../api";
import { refreshApp } from "../app";
import { useLoaderPick } from "../lib/loaderPick";
import LoaderPicker from "./LoaderPicker.vue";
import Modal from "./Modal.vue";

/** `pending`: content to install into the new instance as soon as it exists (Discover > Install > New instance). */
const props = defineProps<{ pending?: { project: string; title: string; ptype: string } }>();
const emit = defineEmits<{ close: []; created: [id: string] }>();
const router = useRouter();

const pick = useLoaderPick();
const name = ref("");
const creating = ref(false);
const error = ref("");
onMounted(() => void pick.load());

async function create() {
  if (!pick.valid.value || creating.value) return;
  creating.value = true;
  error.value = "";
  try {
    const p = pick;
    const inst = await createInstance(name.value.trim() || p.autoName.value, p.version.value, p.entry.value?.kind ?? "release", p.loader.value, p.loaderVer.value);
    if (props.pending) await installContent(inst.id, props.pending.project, props.pending.title, props.pending.ptype);
    await refreshApp();
    emit("created", inst.id);
    emit("close");
    if (!props.pending) await router.push(`/instances/${inst.id}`);
  } catch (e) {
    error.value = String(e);
  } finally {
    creating.value = false;
  }
}
</script>

<template>
  <Modal title="Create instance" :width="480" @close="emit('close')">
    <div v-if="pending" class="card row pend"><span class="muted">Installs</span><b>{{ pending.title }}</b></div>
    <label class="field"><b>Name</b><input v-model="name" class="inp" :placeholder="pick.autoName.value" @keydown.enter="create" /></label>
    <LoaderPicker :pick="pick" />
    <p v-if="error || pick.error.value" class="err">{{ error || pick.error.value }}</p>
    <div class="row foot">
      <button class="btn" @click="emit('close')">Cancel</button>
      <button class="btn accent" :disabled="!pick.valid.value || creating" @click="create"><i v-if="creating" class="spin" />{{ creating ? "Creating…" : "Create" }}</button>
    </div>
  </Modal>
</template>

<style scoped>
.field { display: grid; gap: 8px; }
.field > b { font-weight: 600; }
.pend { gap: 8px; padding: 10px 14px; }
.foot { justify-content: flex-end; margin-top: 4px; }
</style>
