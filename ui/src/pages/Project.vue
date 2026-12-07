<script setup lang="ts">
import Icon from "../components/Icon.vue";
import { computed, ref, watch } from "vue";
import { useRoute } from "vue-router";
import { openUrl, projectInfo, projectVersionsAll, versionLabel, type ProjectInfo, type ProjVersion } from "../api";
import Description from "../components/Description.vue";
import InstallPick from "../components/InstallPick.vue";
import PackPick from "../components/PackPick.vue";
import { fmtNum, loaderLabel } from "../lib/format";

const route = useRoute();
const id = computed(() => String(route.params.id));
const title = computed(() => String(route.query.title ?? ""));
const info = ref<ProjectInfo | null>(null);
const versions = ref<ProjVersion[] | null>(null);
const error = ref("");
const tab = ref<"desc" | "gallery" | "versions">("desc");
const note = ref("");
const pick = ref(false);
const packPick = ref(false);

watch(id, async () => {
  info.value = null;
  versions.value = null;
  error.value = "";
  tab.value = "desc";
  try {
    info.value = await projectInfo(id.value);
    versions.value = await projectVersionsAll(id.value).catch(() => []);
  } catch (e) {
    error.value = String(e);
  }
}, { immediate: true });
const desc = computed(() => String(route.query.desc ?? ""));
const author = computed(() => String(route.query.author ?? ""));
const downloads = computed(() => Number(route.query.downloads ?? 0));
const icon = computed(() => String(route.query.icon ?? ""));
const cap = (s: string) => s.charAt(0).toUpperCase() + s.slice(1);
const members = computed(() => (info.value?.members as [string, string][] | undefined) ?? []);
const ptype = computed(() => String(route.query.ptype ?? "mod"));
</script>

<template>
  <div>
    <div v-if="title" class="row phead">
      <img v-if="icon" :src="icon" width="72" height="72" class="pic" alt="" />
      <div class="grow">
        <h2>{{ title }}</h2>
        <div v-if="desc" class="muted">{{ desc }}</div>
        <div class="muted s">{{ author ? `by ${author}  •  ` : "" }}<template v-if="downloads"><Icon n="download" :size="12" /> {{ fmtNum(downloads) }}  •  </template>{{ info?.categories?.join(", ") }}</div>
      </div>
    </div>
    <p v-if="error" class="err">{{ error }}</p>
    <p v-else-if="!info" class="muted">Loading…</p>
    <div v-else class="layout">
      <div>
        <div class="tabs-row">
          <button class="chip" :class="{ on: tab === 'desc' }" @click="tab = 'desc'">Description</button>
          <button v-if="info.gallery.length" class="chip" :class="{ on: tab === 'gallery' }" @click="tab = 'gallery'">Gallery ({{ info.gallery.length }})</button>
          <button v-if="versions?.length" class="chip" :class="{ on: tab === 'versions' }" @click="tab = 'versions'">Versions ({{ versions?.length ?? "…" }})</button>
          <span class="grow" />
          <button class="btn accent" @click="ptype === 'modpack' ? (packPick = true) : (pick = true)"><Icon n="download" :size="16" />Install</button>
        </div>
        <p v-if="note" class="ok">{{ note }}</p>
        <div v-if="tab === 'desc'" class="card"><Description :source="info.body" /></div>
        <div v-else-if="tab === 'gallery'" class="gal">
          <figure v-for="g in info.gallery" :key="g.url" class="card"><img :src="g.url" loading="lazy" alt="" /><figcaption v-if="g.title">{{ g.title }}</figcaption></figure>
          <p v-if="!info.gallery.length" class="muted">No images.</p>
        </div>
        <div v-else class="card">
          <p v-if="!versions" class="muted">Loading…</p>
          <div v-for="v in versions" :key="v.id" class="row ver"><span class="grow">{{ versionLabel(v) }}</span><span class="muted">{{ v.vtype }}</span></div>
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
    <PackPick v-if="packPick" :project="id" @close="packPick = false" />
  </div>
</template>

<style scoped>
.layout { display: grid; grid-template-columns: minmax(0, 1fr) 280px; gap: 16px; align-items: start; }
.gal { display: grid; grid-template-columns: repeat(auto-fill, minmax(260px, 1fr)); gap: 10px; }
.gal img { width: 100%; border-radius: 8px; }
.ver { padding: 4px 0; }
h2 { margin: 0 0 4px; }
.phead { gap: 14px; margin-bottom: 10px; }
.pic { border-radius: 14px; image-rendering: auto; }
.s { font-size: 12.5px; }
.acc { color: var(--accent); font-weight: 500; }
.sub { font-size: 12px; font-weight: 600; color: var(--muted); margin-top: 2px; }
.tags { display: flex; flex-wrap: wrap; gap: 5px; }
.tag { background: var(--card-hover); border-radius: 999px; padding: 2px 9px; font-size: 12px; }
.kv { font-size: 12.5px; }
.r { text-align: right; }
@media (max-width: 980px) { .layout { grid-template-columns: 1fr; } }
</style>
