<script setup lang="ts">
import Icon from "../components/Icon.vue";
import { computed, onErrorCaptured, ref, watch } from "vue";
import { useRoute, useRouter } from "vue-router";
import { installContentVersion, openUrl, projectInfo, projectMembers, projectVersionRows, type ProjectInfo, type VersionRow } from "../api";
import { app } from "../app";
import Description from "../components/Description.vue";
import InstallPick from "../components/InstallPick.vue";
import Lightbox from "../components/Lightbox.vue";
import Modal from "../components/Modal.vue";
import Select from "../components/Select.vue";
import PackPick from "../components/PackPick.vue";
import { fmtNum, loaderLabel } from "../lib/format";

const route = useRoute();
const router = useRouter();
const id = computed(() => String(route.params.id));
const local = computed(() => id.value.startsWith("local:"));
const title = computed(() => String(route.query.title ?? ""));
const info = ref<ProjectInfo | null>(null);
const error = ref("");
const tab = ref<"desc" | "gallery" | "versions">("desc");
const note = ref("");
const pick = ref(false);
const packPick = ref(false);

// Versions are a separate, lazy request (the full list is huge for popular mods); a stale answer for a
// project the user already left is dropped.
const team = ref<[string, string][]>([]);
const rows = ref<VersionRow[] | null>(null);
const rowsErr = ref("");
let seq = 0;
const tries = ref(0);
// A render error used to leave the skeleton up forever with no message; now it shows up and can be retried.
onErrorCaptured((e) => {
  error.value = `Could not display this page: ${e instanceof Error ? e.message : String(e)}`;
  return false;
});
const withTimeout = <T,>(p: Promise<T>, ms: number) =>
  Promise.race([p, new Promise<T>((_, rej) => setTimeout(() => rej(new Error("Timed out loading this project. Check your connection.")), ms))]);
watch([id, tries], async () => {
  const my = ++seq;
  info.value = null;
  rows.value = null;
  team.value = [];
  rowsErr.value = "";
  error.value = "";
  tab.value = "desc";
  if (local.value) return;
  try {
    const i = await withTimeout(projectInfo(id.value), 30000);
    if (my !== seq) return;
    info.value = i; // description + sidebar show now; the team arrives later and never blocks them
    projectMembers(id.value).then((m) => { if (my === seq) team.value = m; }).catch(() => undefined);
  } catch (e) {
    if (my === seq) error.value = String(e);
  }
}, { immediate: true });
watch(tab, async (t) => {
  if (t !== "versions" || rows.value) return;
  const my = seq;
  try {
    const r = await projectVersionRows(id.value);
    if (my === seq) rows.value = r;
  } catch (e) {
    if (my === seq) rowsErr.value = String(e);
  }
});
const desc = computed(() => String(route.query.desc ?? ""));
const author = computed(() => String(route.query.author ?? ""));
const downloads = computed(() => Number(route.query.downloads ?? 0));
const icon = computed(() => String(route.query.icon ?? ""));
const cap = (s: string) => s.charAt(0).toUpperCase() + s.slice(1);
const members = computed(() => (team.value.length ? team.value : ((info.value?.members as [string, string][] | undefined) ?? [])));
const source = computed(() => (id.value.startsWith("cf:") ? "CurseForge" : "Modrinth"));
const mcText = (v: string[]) => [...v].reverse().slice(0, 4).join(", ") + (v.length > 4 ? ` +${v.length - 4}` : "");
const ptype = computed(() => String(route.query.ptype ?? "mod"));

// Gallery viewer
const lb = ref(-1);

// Versions tab: install one version into an instance, or download the file through the browser.
const vsel = ref<VersionRow | null>(null);
const vinst = ref("");
const verr = ref("");
const canInstall = computed(() => !id.value.startsWith("cf:") && ptype.value !== "modpack");
const instOf = (iid: string) => app.instances.find((i) => i.id === iid);
/** Warns when the chosen version does not list the instance's Minecraft version / loader. */
const mismatch = computed(() => {
  const v = vsel.value, ins = instOf(vinst.value);
  if (!v || !ins) return "";
  const bad: string[] = [];
  if (v.game_versions.length && !v.game_versions.includes(ins.version)) bad.push(`Minecraft ${ins.version}`);
  if (ptype.value === "mod" && v.loaders.length && !v.loaders.includes(ins.loader)) bad.push(loaderLabel(ins.loader));
  return bad.length ? `This version does not list ${bad.join(" / ")}. It may not work.` : "";
});
function askInstall(v: VersionRow) {
  vsel.value = v;
  vinst.value = app.instances[0]?.id ?? "";
  verr.value = "";
}
async function doInstall() {
  const v = vsel.value;
  if (!v || !vinst.value) return;
  try {
    await installContentVersion(vinst.value, id.value, v.id, `${title.value} ${v.number}`, ptype.value);
    note.value = `Installing ${title.value} ${v.number}… (see downloads)`;
    vsel.value = null;
  } catch (e) {
    verr.value = String(e);
  }
}
</script>

<template>
  <div>
    <button class="btn back" @click="router.back()"><Icon n="back" :size="15" />Back</button>
    <div class="card phead">
      <img v-if="icon" :src="icon" width="80" height="80" class="pic" alt="" />
      <div v-else class="pic ph">{{ (title[0] ?? "?").toUpperCase() }}</div>
      <div class="grow">
        <h2>{{ title }}</h2>
        <div v-if="desc" class="muted">{{ desc }}</div>
        <div v-if="!local" class="muted s">{{ author ? `by ${author}  •  ` : "" }}{{ fmtNum(downloads) }} downloads<template v-if="info">  •  {{ fmtNum(info.followers) }} followers</template>  •  {{ source }}</div>
        <div v-if="info?.categories.length" class="tags"><span v-for="c in info.categories.slice(0, 8)" :key="c" class="tag">{{ c }}</span></div>
      </div>
      <button v-if="!local" class="btn accent install" @click="ptype === 'modpack' ? (packPick = true) : (pick = true)"><Icon n="download" :size="16" />Install</button>
    </div>
    <p v-if="error" class="err">{{ error }} <button class="btn" @click="tries++">Retry</button></p>
    <div v-else-if="!info && !local" class="layout">
      <div class="card sk"><i style="width: 60%" /><i /><i /><i style="width: 80%" /><i class="img" /><i /><i style="width: 45%" /></div>
      <aside class="card sk"><i style="width: 50%" /><i /><i style="width: 70%" /></aside>
    </div>
    <p v-else-if="!info" class="muted">This file is not on Modrinth.</p>
    <div v-else class="layout">
      <div>
        <div class="tabs-row">
          <button class="chip" :class="{ on: tab === 'desc' }" @click="tab = 'desc'">Description</button>
          <button v-if="info.gallery.length" class="chip" :class="{ on: tab === 'gallery' }" @click="tab = 'gallery'">Gallery ({{ info.gallery.length }})</button>
          <button class="chip" :class="{ on: tab === 'versions' }" @click="tab = 'versions'">Versions<template v-if="rows"> ({{ rows.length }})</template></button>
        </div>
        <p v-if="note" class="ok">{{ note }}</p>
        <div v-if="tab === 'desc'" class="card"><Description v-if="info.body.trim()" :source="info.body" /><span v-else class="muted">No description.</span></div>
        <div v-else-if="tab === 'gallery'" class="gal">
          <button v-for="(g, k) in info.gallery" :key="g.url" class="shot" :title="g.title || 'Open'" @click="lb = k">
            <span class="thumb"><img :src="g.url" loading="lazy" alt="" /><span class="zoom"><Icon n="search" :size="18" /></span></span>
            <span v-if="g.title || g.desc" class="meta"><b v-if="g.title">{{ g.title }}</b><span v-if="g.desc" class="muted s">{{ g.desc }}</span></span>
          </button>
        </div>
        <div v-else class="stack">
          <p v-if="rowsErr" class="err">{{ rowsErr }}</p>
          <p v-else-if="!rows" class="muted row"><i class="spin" />Loading versions…</p>
          <p v-else-if="!rows.length" class="muted">No versions.</p>
          <div v-for="(v, i) in rows ?? []" :key="i" class="card vrow">
            <div class="grow vtxt">
              <div class="row"><span class="vname">{{ v.name || v.number }}</span><span class="vbadge" :class="'vt-' + v.vtype">{{ cap(v.vtype) }}</span></div>
              <div class="muted s">{{ v.number }}  •  {{ v.loaders.map(loaderLabel).join(", ") }}  •  {{ mcText(v.game_versions) }}</div>
              <div v-if="v.date" class="muted s">{{ fmtNum(v.downloads) }} downloads  •  {{ v.date }}</div>
            </div>
            <button v-if="canInstall && v.id" class="btn accent sm" title="Install this version into an instance" @click="askInstall(v)"><Icon n="plus" :size="14" />Install</button>
            <button v-if="v.url" class="btn sm" :title="`Download ${v.filename || 'file'}`" @click="openUrl(v.url)"><Icon n="download" :size="14" />Download</button>
          </div>
        </div>
      </div>
      <aside class="stack">
        <div class="card stack">
          <strong class="acc">Compatibility</strong>
          <template v-if="info.game_versions.length"><div class="sub">Minecraft: Java Edition</div><div class="tags"><span v-for="v in [...info.game_versions].reverse().slice(0, 14)" :key="v" class="tag">{{ v }}</span><span v-if="info.game_versions.length > 14" class="muted s">+{{ info.game_versions.length - 14 }}</span></div></template>
          <template v-if="info.loaders.length"><div class="sub">Platforms</div><div class="tags"><span v-for="l in info.loaders.slice(0, 12)" :key="l" class="tag">{{ loaderLabel(l) }}</span></div></template>
          <template v-if="info.client || info.server"><div class="sub">Environments</div><div v-if="info.client">Client: {{ cap(info.client) }}</div><div v-if="info.server">Server: {{ cap(info.server) }}</div></template>
          <template v-else-if="info.env"><div class="sub">Environments</div><div>{{ info.env }}</div></template>
        </div>
        <div v-if="info.links.length || info.donations.length" class="card stack">
          <strong class="acc">Links</strong>
          <a v-for="l in info.links" :key="l[1]" href="#" @click.prevent="openUrl(l[1])">{{ l[0] }}</a>
          <a v-for="l in info.donations" :key="l[1]" href="#" @click.prevent="openUrl(l[1])">Donate ({{ l[0] }})</a>
        </div>
        <div v-if="members.length" class="card stack">
          <strong class="acc">Creators</strong>
          <div v-for="m in members" :key="m[0]" class="row"><span>{{ m[0] }}</span><span v-if="m[1]" class="muted s">{{ m[1] }}</span></div>
        </div>
        <div class="card stack">
          <strong class="acc">Details</strong>
          <div v-if="downloads" class="row kv"><span class="muted">Downloads</span><span class="grow r">{{ fmtNum(downloads) }}</span></div>
          <div class="row kv"><span class="muted">Followers</span><span class="grow r">{{ fmtNum(info.followers) }}</span></div>
          <div v-if="info.license" class="row kv"><span class="muted">Licensed</span><span class="grow r">{{ info.license }}</span></div>
          <div v-if="info.published" class="row kv"><span class="muted">Published</span><span class="grow r">{{ String(info.published).slice(0, 10) }}</span></div>
          <div v-if="info.updated" class="row kv"><span class="muted">Updated</span><span class="grow r">{{ String(info.updated).slice(0, 10) }}</span></div>
        </div>
      </aside>
    </div>
    <InstallPick v-if="pick" :project="id" :title="title" :ptype="ptype" @close="pick = false" @done="(m: string) => (note = m)" />
    <PackPick v-if="packPick" :project="id" :icon="icon" @close="packPick = false" />
    <Lightbox v-if="info && lb >= 0" :items="info.gallery" :start="lb" @close="lb = -1" />
    <Modal v-if="vsel" title="Install version" :width="420" @close="vsel = null">
      <div class="ok">{{ title }} {{ vsel.number }}</div>
      <div class="muted s">{{ vsel.filename }}  •  {{ vsel.loaders.map(loaderLabel).join(", ") }}  •  {{ mcText(vsel.game_versions) }}</div>
      <Select v-if="app.instances.length" v-model="vinst" label="Instance" :options="app.instances.map((i) => ({ value: i.id, label: `${i.name} (${loaderLabel(i.loader)} ${i.version})` }))" />
      <p v-else class="muted">No instances yet. Create one first, or use Download.</p>
      <p v-if="mismatch" class="warn">{{ mismatch }}</p>
      <p v-if="verr" class="err">{{ verr }}</p>
      <div class="row"><button class="btn accent" :disabled="!vinst" @click="doInstall">Install</button><button class="btn" @click="vsel = null">Cancel</button></div>
    </Modal>
  </div>
</template>

<style scoped>
.layout { display: grid; grid-template-columns: minmax(0, 1fr) 264px; gap: 16px; align-items: start; }
/* gallery: uniform 16:9 tiles (the old <figure> default margins squeezed every card), click opens the lightbox */
.gal { display: grid; grid-template-columns: repeat(auto-fill, minmax(280px, 1fr)); gap: 14px; }
.shot { display: grid; align-content: start; gap: 0; margin: 0; padding: 0; text-align: left; color: inherit; font: inherit; cursor: zoom-in; overflow: hidden; border-radius: 14px; border: 1px solid var(--card-hover); background: var(--card); transition: transform .16s, border-color .16s, box-shadow .16s; }
.shot:hover { transform: translateY(-3px); border-color: color-mix(in srgb, var(--accent) 60%, transparent); box-shadow: 0 12px 28px rgba(0, 0, 0, .35); }
.thumb { position: relative; display: block; aspect-ratio: 16 / 9; overflow: hidden; background: var(--card-hover); }
.thumb img { width: 100%; height: 100%; object-fit: cover; display: block; transition: transform .35s cubic-bezier(.2, .8, .2, 1); }
.shot:hover .thumb img { transform: scale(1.06); }
.zoom { position: absolute; right: 10px; bottom: 10px; width: 34px; height: 34px; display: grid; place-items: center; border-radius: 50%; color: #fff; background: rgba(10, 12, 24, .55); border: 1px solid rgba(255, 255, 255, .3); opacity: 0; transform: scale(.85); transition: opacity .16s, transform .16s; }
.shot:hover .zoom { opacity: 1; transform: none; }
.meta { display: grid; gap: 2px; padding: 10px 12px 12px; }
.meta b { font-weight: 600; }
.vrow { display: flex; align-items: center; gap: 10px; }
.vtxt { min-width: 0; display: grid; gap: 2px; }
.vname { font-weight: 500; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
.vbadge { flex: none; font-size: 11.5px; padding: 1px 8px; border-radius: 999px; background: var(--card-hover); }
.warn { color: rgb(255, 170, 60); font-size: 12.5px; margin: 0; }
.back { margin-bottom: 8px; }
.vt-release { color: var(--accent); }
.vt-beta { color: rgb(255, 170, 60); }
.vt-alpha { color: var(--danger); }
.install { width: 130px; height: 38px; flex: none; align-self: center; font-size: 15px; }
.ph { width: 80px; height: 80px; display: grid; place-items: center; font-size: 34px; background: var(--card-hover); flex: none; }
h2 { margin: 0 0 4px; }
.phead { display: flex; align-items: flex-start; gap: 16px; margin-bottom: 10px; }
.phead .grow { min-width: 0; display: grid; gap: 5px; }
.pic { border-radius: 14px; object-fit: cover; flex: none; }
.s { font-size: 12.5px; }
.acc { color: var(--accent); font-weight: 500; }
.sub { font-size: 12px; font-weight: 600; color: var(--muted); margin-top: 2px; }
.tags { display: flex; flex-wrap: wrap; gap: 5px; }
.tag { background: var(--card-hover); border-radius: 999px; padding: 2px 9px; font-size: 12px; }
.kv { font-size: 12.5px; }
.sk { display: grid; gap: 10px; }
.sk i { display: block; height: 12px; width: 100%; border-radius: 6px; background: linear-gradient(90deg, var(--card-hover), color-mix(in srgb, var(--card-hover) 55%, var(--card)), var(--card-hover)); background-size: 200% 100%; animation: shimmer 1.2s linear infinite; }
.sk i.img { height: 160px; }
@keyframes shimmer { to { background-position: -200% 0; } }
.r { text-align: right; }
@media (max-width: 980px) { .layout { grid-template-columns: 1fr; } }
</style>
