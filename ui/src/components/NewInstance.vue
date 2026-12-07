<script setup lang="ts">
import { computed, onMounted, ref, watch } from "vue";
import { useRouter } from "vue-router";
import { createInstance, gameVersions, installContent, loaderList, loaderPreferred, loaderVersions, type VersionEntry } from "../api";
import { refreshApp } from "../app";
import Modal from "./Modal.vue";
import Select from "./Select.vue";

/** `pending`: content to install into the new instance as soon as it exists (Discover > Install > New instance). */
const props = defineProps<{ pending?: { project: string; title: string; ptype: string } }>();
const emit = defineEmits<{ close: []; created: [id: string] }>();
const router = useRouter();

const versions = ref<VersionEntry[]>([]);
const loaders = ref<[string, string][]>([]);
const error = ref("");
const name = ref("");
const kind = ref("release");
const version = ref("");
const loader = ref("vanilla");
const loaderVer = ref("");
const loaderVers = ref<string[]>([]);
const creating = ref(false);
const loadingLoader = ref(false);

const kinds: [string, string][] = [["release", "Release"], ["snapshot", "Snapshot"], ["old_beta", "Old Beta"], ["old_alpha", "Old Alpha"]];
const shown = computed(() => versions.value.filter((v) => v.kind === kind.value));
const ready = computed(() => !!version.value && (loader.value === "vanilla" || !!loaderVer.value) && !creating.value);

onMounted(async () => {
  try {
    [versions.value, loaders.value] = await Promise.all([gameVersions(), loaderList()]);
  } catch (e) {
    error.value = String(e);
  }
});
watch(shown, (s) => { if (!s.some((v) => v.id === version.value)) version.value = s[0]?.id ?? ""; });
watch([loader, version], async () => {
  loaderVers.value = [];
  loaderVer.value = "";
  if (loader.value === "vanilla" || !version.value) return;
  const want = loader.value;
  loadingLoader.value = true;
  error.value = "";
  try {
    const v = await loaderVersions(want, version.value);
    if (want === loader.value) {
      loaderVers.value = v;
      loaderVer.value = await loaderPreferred(v);
    }
  } catch (e) {
    error.value = String(e);
  } finally {
    if (want === loader.value) loadingLoader.value = false;
  }
});

async function create() {
  creating.value = true;
  error.value = "";
  try {
    const inst = await createInstance(name.value, version.value, kind.value, loader.value, loaderVer.value);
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
  <Modal title="New instance" :width="380" @close="emit('close')">
    <label class="field">Name<input v-model="name" class="inp" placeholder="My instance" /></label>
    <Select v-model="kind" label="Type" :options="kinds.map((k) => ({ value: k[0], label: k[1] }))" />
    <Select v-model="version" label="Version" placeholder="loading…" :options="shown.map((v) => ({ value: v.id, label: v.id }))" />
    <Select v-model="loader" label="Loader" :options="loaders.map((l) => ({ value: l[0], label: l[1] }))" />
    <template v-if="loader !== 'vanilla'">
      <p v-if="loadingLoader" class="muted">Loading loader versions…</p>
      <p v-else-if="!loaderVers.length" class="err">Not available for this Minecraft version.</p>
      <Select v-else v-model="loaderVer" label="Loader version" :options="loaderVers.map((v) => ({ value: v, label: v }))" />
    </template>
    <p v-if="error" class="err">{{ error }}</p>
    <div class="row"><button class="btn accent" :disabled="!ready" @click="create">Create &amp; download</button></div>
  </Modal>
</template>

<style scoped>
.field { display: grid; gap: 6px; }
</style>
