<script setup lang="ts">
import Icon from "../components/Icon.vue";
import { computed, onMounted, ref, watch } from "vue";
import { useRoute, useRouter } from "vue-router";
import { curseforgeAvailable, importModpack, installContent, pickFile, searchProjects, type Hit } from "../api";
import { app } from "../app";
import InstallPick from "../components/InstallPick.vue";
import PackPick from "../components/PackPick.vue";
import { fmtNum, loaderLabel } from "../lib/format";

const PER_PAGE = 10;
const router = useRouter();
const route = useRoute();
const types: [string, string][] = [["mod", "Mods"], ["resourcepack", "Resource packs"], ["shader", "Shaders"], ["modpack", "Modpacks"]];
const ptype = ref("mod");
const q = ref("");
const hits = ref<Hit[]>([]);
const page = ref(0);
const busy = ref(false);
const error = ref("");
const note = ref("");
const target = ref(""); // instance id, "" = any
const cf = ref(true);
const pick = ref<Hit | null>(null);
const packPick = ref<string | null>(null);
// "Browse content" on an instance page opens Discover for that instance and content type
if (route.query.inst) target.value = String(route.query.inst);
if (route.query.type) ptype.value = String(route.query.type);

const inst = computed(() => app.instances.find((i) => i.id === target.value));
const pages = computed(() => Math.max(1, Math.ceil(hits.value.length / PER_PAGE)));
const shown = computed(() => hits.value.slice(page.value * PER_PAGE, (page.value + 1) * PER_PAGE));

onMounted(async () => {
  cf.value = await curseforgeAvailable();
  await run();
});
watch([ptype, target], () => void run());

async function run() {
  busy.value = true;
  error.value = "";
  page.value = 0;
  try {
    const i = inst.value;
    const isMod = ptype.value === "mod";
    const loaders = i && isMod && i.loader !== "vanilla" ? [i.loader] : [];
    hits.value = await searchProjects(q.value, ptype.value, i && ptype.value !== "modpack" ? i.version : null, loaders);
  } catch (e) {
    error.value = String(e);
  } finally {
    busy.value = false;
  }
}

async function install(h: Hit) {
  error.value = "";
  note.value = "";
  if (ptype.value === "modpack") {
    packPick.value = h.id;
  } else if (target.value) {
    try {
      await installContent(target.value, h.id, h.title, h.ptype || ptype.value);
      note.value = `Installing ${h.title}… (see downloads)`;
    } catch (e) {
      error.value = String(e);
    }
  } else {
    pick.value = h;
  }
}
async function importFile() {
  const p = await pickFile("Modpack", ["mrpack", "zip"]);
  if (p) {
    await importModpack(p);
    note.value = "Importing modpack… (see downloads)";
  }
}
const open = (h: Hit) => router.push({ path: `/project/${h.id}`, query: { title: h.title, ptype: h.ptype || ptype.value, desc: h.desc, author: h.author, downloads: String(h.downloads), icon: h.icon } });
</script>

<template>
  <div>
    <div class="row head"><h2 class="grow">Discover</h2></div>
    <p v-if="inst" class="ok">Installing into {{ inst.name }} • {{ loaderLabel(inst.loader) }} {{ inst.version }} <button class="btn" @click="target = ''"><Icon n="close" :size="14" />Any instance</button></p>
    <div class="tabs-row">
      <button v-for="t in types" :key="t[0]" class="chip" :class="{ on: ptype === t[0] }" @click="ptype = t[0]">{{ t[1] }}</button>
      <span class="grow" />
      <select v-model="target" class="inp">
        <option value="">Any version</option>
        <option v-for="i in app.instances" :key="i.id" :value="i.id">{{ i.name }} ({{ i.version }} · {{ loaderLabel(i.loader) }})</option>
      </select>
    </div>
    <form class="row bar-row" @submit.prevent="run">
      <input v-model="q" class="inp grow" :placeholder="ptype === 'modpack' ? 'Search modpacks' : 'Search Modrinth & CurseForge'" />
      <button class="btn accent" type="submit" :disabled="busy">Search</button>
      <button v-if="ptype === 'modpack'" class="btn" type="button" @click="importFile"><Icon n="download" :size="16" />Import .mrpack / CurseForge .zip</button>
    </form>
    <p v-if="!cf" class="muted small">CurseForge is off (no API key configured); showing Modrinth only.</p>
    <p v-if="error" class="err">{{ error }}</p>
    <p v-if="note" class="ok">{{ note }}</p>
    <p v-if="busy" class="muted">Searching…</p>
    <p v-else-if="!hits.length && !error" class="muted">Nothing found for this version and loader.</p>
    <div v-if="hits.length > PER_PAGE" class="row pager">
      <button class="btn" :disabled="page === 0" @click="page--">‹</button><span>Page {{ page + 1 }} / {{ pages }}</span><button class="btn" :disabled="page + 1 >= pages" @click="page++">›</button>
    </div>
    <div class="list">
      <article v-for="h in shown" :key="h.id" class="card hit">
        <img v-if="h.icon" :src="h.icon" width="56" height="56" loading="lazy" alt="" />
        <div v-else class="ph" />
        <div class="grow">
          <strong class="link" @click="open(h)">{{ h.title }}</strong> <span class="muted">by {{ h.author }} · <Icon n="download" :size="12" /> {{ fmtNum(h.downloads) }}</span>
          <div class="muted">{{ h.desc }}</div>
        </div>
        <button class="btn accent" @click="install(h)"><Icon n="download" :size="16" />Install</button>
      </article>
    </div>
    <InstallPick v-if="pick" :project="pick.id" :title="pick.title" :ptype="pick.ptype || ptype" @close="pick = null" @done="(m: string) => (note = m)" />
    <PackPick v-if="packPick" :project="packPick" @close="packPick = null" />
  </div>
</template>

<style scoped>
.head h2 { margin: 0; }
.bar-row, .pager { margin-bottom: 12px; }
.small { font-size: 11px; }
.list { display: grid; gap: 8px; }
.hit { display: flex; gap: 12px; align-items: center; }
.hit img, .ph { width: 56px; height: 56px; border-radius: 10px; object-fit: cover; background: var(--card-hover); flex: none; }
.link { cursor: pointer; }
.link:hover { color: var(--accent); }
</style>
