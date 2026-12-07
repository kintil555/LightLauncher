<script setup lang="ts">
import { computed, ref, watch } from "vue";
import { useRouter } from "vue-router";
import {
  createInstance, gameVersions, listInstances, loaderList, loaderVersions, onProgress,
  type Instance, type VersionEntry,
} from "../api";

const router = useRouter();
const list = ref<Instance[]>([]);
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

const kinds = [["release", "Release"], ["snapshot", "Snapshot"], ["old_beta", "Old Beta"], ["old_alpha", "Old Alpha"]];
const shown = computed(() => versions.value.filter((v) => v.kind === kind.value));
const ready = computed(() => !!version.value && (loader.value === "vanilla" || !!loaderVer.value) && !creating.value);

onProgress(async () => {
  try {
    list.value = await listInstances();
    if (!versions.value.length) {
      [versions.value, loaders.value] = await Promise.all([gameVersions(), loaderList()]);
    }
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
    name.value = "";
    router.push(`/instances/${inst.id}`);
  } catch (e) {
    error.value = String(e);
  } finally {
    creating.value = false;
  }
}
</script>

<template>
  <div class="cols">
    <section>
      <h3>Your instances</h3>
      <p v-if="!list.length" class="muted">Nothing here yet.</p>
      <div class="list">
        <article v-for="i in list" :key="i.id" class="card item" @click="router.push(`/instances/${i.id}`)">
          <strong>{{ i.name }}</strong> <span class="muted">{{ i.version }} · {{ i.loader }}</span>
        </article>
      </div>
    </section>
    <section class="card form">
      <h3>New instance</h3>
      <input v-model="name" class="inp" placeholder="Name" />
      <select v-model="kind" class="inp"><option v-for="k in kinds" :key="k[0]" :value="k[0]">{{ k[1] }}</option></select>
      <select v-model="version" class="inp"><option v-for="v in shown" :key="v.id" :value="v.id">{{ v.id }}</option></select>
      <select v-model="loader" class="inp"><option v-for="l in loaders" :key="l[0]" :value="l[0]">{{ l[1] }}</option></select>
      <select v-if="loader !== 'vanilla'" v-model="loaderVer" class="inp"><option v-for="v in loaderVers" :key="v" :value="v">{{ v }}</option></select>
      <button class="btn accent" :disabled="!ready" @click="create">Create &amp; download</button>
      <p v-if="error" class="err">{{ error }}</p>
    </section>
  </div>
</template>

<style scoped>
.cols { display: grid; grid-template-columns: 1fr 320px; gap: 16px; align-items: start; }
.list { display: grid; gap: 8px; }
.item { cursor: pointer; }
.item:hover { background: var(--card-hover); }
.form { display: flex; flex-direction: column; gap: 8px; }
h3 { margin: 0 0 8px; }
</style>
