<script setup lang="ts">
import Icon from "../components/Icon.vue";
import { computed, ref, watch } from "vue";
import { useRoute } from "vue-router";
import { openUrl, projectInfo, projectVersionsAll, versionLabel, type ProjectInfo, type ProjVersion } from "../api";
import Description from "../components/Description.vue";
import InstallPick from "../components/InstallPick.vue";
import PackPick from "../components/PackPick.vue";
import { fmtNum } from "../lib/format";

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
const ptype = computed(() => String(route.query.ptype ?? "mod"));
</script>

<template>
  <div>
    <h2 v-if="title">{{ title }}</h2>
    <p v-if="error" class="err">{{ error }}</p>
    <p v-else-if="!info" class="muted">Loading…</p>
    <div v-else class="layout">
      <div>
        <div class="tabs-row">
          <button class="chip" :class="{ on: tab === 'desc' }" @click="tab = 'desc'">Description</button>
          <button class="chip" :class="{ on: tab === 'gallery' }" @click="tab = 'gallery'">Gallery ({{ info.gallery.length }})</button>
          <button class="chip" :class="{ on: tab === 'versions' }" @click="tab = 'versions'">Versions ({{ versions?.length ?? "…" }})</button>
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
          <strong>Details</strong>
          <div class="muted">{{ fmtNum(info.followers) }} followers</div>
          <div class="muted">License: {{ info.license }}</div>
          <div class="muted">Client: {{ info.client }} · Server: {{ info.server }}</div>
          <div class="muted">Updated {{ info.updated.slice(0, 10) }}</div>
        </div>
        <div class="card stack">
          <strong>Compatibility</strong>
          <div class="muted">{{ info.loaders.join(", ") }}</div>
          <div class="muted">{{ info.game_versions.slice(-6).join(", ") }}</div>
        </div>
        <div v-if="info.links.length || info.donations.length" class="card stack">
          <strong>Links</strong>
          <button v-for="l in [...info.links, ...info.donations]" :key="l[1]" class="btn" @click="openUrl(l[1])">{{ l[0] }}</button>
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
h2 { margin: 0 0 8px; }
@media (max-width: 980px) { .layout { grid-template-columns: 1fr; } }
</style>
