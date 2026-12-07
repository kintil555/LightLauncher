<script setup lang="ts">
import { computed, onMounted, ref, watch } from "vue";
import { useRouter } from "vue-router";
import { createInstance, gameVersions, installContent, loaderList, loaderVersions, type VersionEntry } from "../api";
import { refreshApp } from "../app";
import Modal from "./Modal.vue";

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
  try {
    const v = await loaderVersions(want, version.value);
    if (want === loader.value) {
      loaderVers.value = v;
      loaderVer.value = v[0] ?? "";
    }
  } catch (e) {
    error.value = String(e);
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
  <Modal title="New instance" @close="emit('close')">
    <input v-model="name" class="inp" placeholder="Name" />
    <div class="tabs-row"><button v-for="k in kinds" :key="k[0]" class="chip" :class="{ on: kind === k[0] }" @click="kind = k[0]">{{ k[1] }}</button></div>
    <select v-model="version" class="inp"><option v-for="v in shown" :key="v.id" :value="v.id">{{ v.id }}</option></select>
    <div class="tabs-row"><button v-for="l in loaders" :key="l[0]" class="chip" :class="{ on: loader === l[0] }" @click="loader = l[0]">{{ l[1] }}</button></div>
    <select v-if="loader !== 'vanilla'" v-model="loaderVer" class="inp"><option v-for="v in loaderVers" :key="v" :value="v">{{ v }}</option></select>
    <p v-if="error" class="err">{{ error }}</p>
    <div class="row"><button class="btn accent" :disabled="!ready" @click="create">Create &amp; download</button></div>
  </Modal>
</template>
