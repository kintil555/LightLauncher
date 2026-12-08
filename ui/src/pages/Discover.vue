<script setup lang="ts">
import Icon from "../components/Icon.vue";
import { computed, onMounted, ref, watch } from "vue";
import { useRoute, useRouter } from "vue-router";
import { curseforgeAvailable, importModpack, installContent, pickFile, prefetchProject, searchProjects, type Filters, type Hit } from "../api";
import { app } from "../app";
import CategoryFilter from "../components/CategoryFilter.vue";
import { noFilters } from "../lib/filters";
import InstallPick from "../components/InstallPick.vue";
import PackPick from "../components/PackPick.vue";
import Select from "../components/Select.vue";
import { fmtNum, loaderLabel } from "../lib/format";

const PER_PAGE = 10;
const router = useRouter();
const route = useRoute();
const allTypes: [string, string][] = [["mod", "Mods"], ["resourcepack", "Resource packs"], ["shader", "Shaders"], ["modpack", "Modpacks"]];
const ptype = ref("mod");
const q = ref("");
const hits = ref<Hit[]>([]);
const filters = ref<Filters>(noFilters());
let seq = 0; // only the newest search may update the list
const page = ref(0);
const busy = ref(false);
const error = ref("");
const note = ref("");
const target = ref(""); // instance id, "" = any
const cf = ref(true);
const pick = ref<Hit | null>(null);
const packPick = ref<{ id: string; icon: string } | null>(null);
// "Browse content" on an instance page opens Discover for that instance and content type
if (route.query.inst) target.value = String(route.query.inst);
if (route.query.type) ptype.value = String(route.query.type);
if (target.value && ptype.value === "modpack") ptype.value = "mod";
/** Modpacks create their own instance, so the tab is hidden while browsing for one instance. */
const types = computed(() => (target.value ? allTypes.filter((t) => t[0] !== "modpack") : allTypes));
watch(target, (t) => {
  if (t && ptype.value === "modpack") setType("mod");
});

const inst = computed(() => app.instances.find((i) => i.id === target.value));
const pages = computed(() => Math.max(1, Math.ceil(hits.value.length / PER_PAGE)));
/** Up to five page numbers around the current one (egui `pager`). */
const nums = computed(() => {
  const hi = Math.min(Math.max(0, page.value - 2) + 5, pages.value);
  const lo = Math.max(0, hi - 5);
  return Array.from({ length: hi - lo }, (_, i) => lo + i);
});
const shown = computed(() => hits.value.slice(page.value * PER_PAGE, (page.value + 1) * PER_PAGE));

onMounted(async () => {
  cf.value = await curseforgeAvailable();
  await run();
});
watch([ptype, target, filters], () => void run());
/** Categories differ per content type, so switching type clears them (sort order stays). */
function setType(t: string) {
  if (t === ptype.value) return;
  ptype.value = t;
  filters.value = { ...noFilters(), sort: filters.value.sort };
}

async function run() {
  const mine = ++seq;
  busy.value = true;
  error.value = "";
  page.value = 0;
  try {
    const i = inst.value;
    const isMod = ptype.value === "mod";
    const loaders = i && isMod && i.loader !== "vanilla" ? [i.loader] : [];
    const found = await searchProjects(q.value, ptype.value, i && ptype.value !== "modpack" ? i.version : null, loaders, filters.value);
    if (mine === seq) hits.value = found;
  } catch (e) {
    if (mine === seq) {
      hits.value = [];
      error.value = String(e);
    }
  } finally {
    if (mine === seq) busy.value = false;
  }
}

async function install(h: Hit) {
  error.value = "";
  note.value = "";
  if (ptype.value === "modpack") {
    packPick.value = { id: h.id, icon: h.icon };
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
      <button v-for="t in types" :key="t[0]" class="chip" :class="{ on: ptype === t[0] }" @click="setType(t[0])">{{ t[1] }}</button>
      <span class="grow" />
      <Select v-model="target" :options="[{ value: '', label: 'Any version' }, ...app.instances.map((i) => ({ value: i.id, label: `${i.name} (${i.version} · ${loaderLabel(i.loader)})` }))]" />
    </div>
    <form class="row bar-row" @submit.prevent="run">
      <input v-model="q" class="inp grow" :placeholder="ptype === 'modpack' ? 'Search modpacks' : 'Search Modrinth & CurseForge'" />
      <button class="btn accent" type="submit" :disabled="busy">Search</button>
      <button v-if="ptype === 'modpack'" class="btn" type="button" @click="importFile"><Icon n="download" :size="16" />Import .mrpack / CurseForge .zip</button>
    </form>
    <CategoryFilter v-model="filters" :ptype="ptype" />
    <p v-if="!cf" class="muted small">CurseForge is off (no API key configured); showing Modrinth only.</p>
    <p v-if="error" class="err">{{ error }}</p>
    <p v-if="note" class="ok">{{ note }}</p>
    <p v-if="busy" class="muted">Searching…</p>
    <p v-else-if="!hits.length && !error" class="muted">Nothing found for these filters.</p>
    <div v-if="hits.length" class="row pager">
      <button class="btn" :disabled="page === 0" @click="page--"><Icon n="back" :size="14" />Prev</button>
      <button v-for="n in nums" :key="n" class="chip" :class="{ on: n === page }" @click="page = n">{{ n + 1 }}</button>
      <button class="btn" :disabled="page + 1 >= pages" @click="page++">Next<Icon n="fwd" :size="14" /></button>
      <span class="muted">{{ hits.length }} results  •  page {{ page + 1 }} of {{ pages }}</span>
    </div>
    <div class="list">
      <article v-for="h in shown" :key="h.id" class="card hit" @mouseenter="prefetchProject(h.id)">
        <img v-if="h.icon" :src="h.icon" width="56" height="56" loading="lazy" alt="" />
        <div v-else class="ph" />
        <div class="grow">
          <strong class="link" title="View description" @click="open(h)">{{ h.title }}</strong>
          <div class="muted by">by {{ h.author }} · <Icon n="download" :size="12" /> {{ fmtNum(h.downloads) }}</div>
          <div class="desc">{{ h.desc }}</div>
        </div>
        <button class="btn tall" style="width: 72px" @click="open(h)">Details</button>
        <button class="btn accent tall" style="width: 104px" @click="install(h)"><Icon n="download" :size="16" />Install</button>
      </article>
    </div>
    <InstallPick v-if="pick" :project="pick.id" :title="pick.title" :ptype="pick.ptype || ptype" @close="pick = null" @done="(m: string) => (note = m)" />
    <PackPick v-if="packPick" :project="packPick.id" :icon="packPick.icon" @close="packPick = null" />
  </div>
</template>

<style scoped>
.bar-row, .pager { margin-bottom: 12px; }
.small { font-size: 11px; }
.list { display: grid; gap: 8px; }
.hit { display: flex; gap: 12px; align-items: center; padding: 18px; }
.hit img, .ph { width: 56px; height: 56px; border-radius: 10px; object-fit: cover; background: var(--card-hover); flex: none; }
.link { cursor: pointer; font-size: 16px; font-weight: 500; color: var(--accent); }
.by { font-size: 12.5px; }
.desc { font-size: 13.5px; overflow: hidden; display: -webkit-box; -webkit-line-clamp: 2; -webkit-box-orient: vertical; }
.link:hover { text-decoration: underline; }
</style>
