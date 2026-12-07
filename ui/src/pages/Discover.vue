<script setup lang="ts">
import { computed, onMounted, ref, watch } from "vue";
import { useRouter } from "vue-router";
import { installContent, listInstances, searchProjects, type Hit, type Instance } from "../api";

const router = useRouter();
const types: [string, string][] = [["mod", "Mods"], ["resourcepack", "Resource packs"], ["shader", "Shaders"]];
const ptype = ref("mod");
const q = ref("");
const hits = ref<Hit[]>([]);
const busy = ref(false);
const error = ref("");
const note = ref("");
const instances = ref<Instance[]>([]);
const target = ref(""); // instance id, "" = no filter

const inst = computed(() => instances.value.find((i) => i.id === target.value));

onMounted(async () => {
  instances.value = await listInstances();
  await run();
});
watch([ptype, target], () => void run());

async function run() {
  busy.value = true;
  error.value = "";
  try {
    // Filter by the target instance's Minecraft version and loader (mods only; packs/shaders are loader-agnostic).
    const i = inst.value;
    const loaders = i && ptype.value === "mod" && i.loader !== "vanilla" ? [i.loader] : [];
    hits.value = await searchProjects(q.value, ptype.value, i ? i.version : null, loaders);
  } catch (e) {
    error.value = String(e);
  } finally {
    busy.value = false;
  }
}

async function install(h: Hit) {
  error.value = "";
  note.value = "";
  if (!target.value) {
    error.value = "Pick a target instance first.";
    return;
  }
  try {
    await installContent(target.value, h.id, h.title, h.ptype || ptype.value);
    note.value = `Installing ${h.title}… (see downloads)`;
  } catch (e) {
    error.value = String(e);
  }
}
</script>

<template>
  <div>
    <div class="row tabs">
      <button v-for="t in types" :key="t[0]" class="btn" :class="{ accent: ptype === t[0] }" @click="ptype = t[0]">{{ t[1] }}</button>
      <span style="flex: 1" />
      <select v-model="target" class="inp">
        <option value="">Any version</option>
        <option v-for="i in instances" :key="i.id" :value="i.id">{{ i.name }} ({{ i.version }} · {{ i.loader }})</option>
      </select>
    </div>
    <form class="row bar-row" @submit.prevent="run">
      <input v-model="q" class="inp grow" placeholder="Search Modrinth…" />
      <button class="btn" type="submit" :disabled="busy">Search</button>
    </form>
    <p v-if="error" class="err">{{ error }}</p>
    <p v-if="note" class="muted">{{ note }}</p>
    <div class="list">
      <article v-for="h in hits" :key="h.id" class="card hit">
        <img v-if="h.icon" :src="h.icon" width="56" height="56" loading="lazy" />
        <div class="grow">
          <strong class="link" @click="router.push({ path: `/project/${h.id}`, query: { title: h.title } })">{{ h.title }}</strong> <span class="muted">by {{ h.author }}</span>
          <div class="muted">{{ h.desc }}</div>
        </div>
        <button class="btn accent" @click="install(h)">Install</button>
      </article>
    </div>
  </div>
</template>

<style scoped>
.tabs, .bar-row { margin-bottom: 12px; }
.grow { flex: 1; }
.link { cursor: pointer; }
.link:hover { color: var(--accent); }
.list { display: grid; gap: 8px; }
.hit { display: flex; gap: 12px; align-items: center; }
.hit img { border-radius: 10px; object-fit: cover; }
</style>
