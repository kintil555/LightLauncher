<script setup lang="ts">
import Icon from "../components/Icon.vue";
import { SkinViewer, WalkingAnimation } from "skinview3d";
import { computed, nextTick, onMounted, onUnmounted, ref, watch } from "vue";
import {
  pickFile, readFileB64, skinApply, skinDelete, skinImport, skinMarkImported, skinProfile, skinSelect, skinsList, skinTexture, skinUpsert,
  type SkinEntry, type SkinProfile, type SkinsSaved,
} from "../api";
import { app } from "../app";
import SkinHead from "../components/SkinHead.vue";
import Modal from "../components/Modal.vue";

const saved = ref<SkinsSaved>({ selected: null, skins: [], imported: [] });
const profile = ref<SkinProfile | null>(null);
const textures = ref<Record<string, string>>({});
const msg = ref<{ ok: boolean; text: string } | null>(null);
const busy = ref(false);
const canvas = ref<HTMLCanvasElement>();
let viewer: SkinViewer | null = null;

const sel = computed<SkinEntry | undefined>(() => saved.value.skins.find((s) => s.id === saved.value.selected));
const signed = computed(() => !!app.acc.account);

async function tex(id: string) {
  if (!(id in textures.value)) textures.value[id] = await skinTexture(id).catch(() => "");
  return textures.value[id];
}

async function reload(s?: SkinsSaved) {
  saved.value = s ?? (await skinsList());
  for (const e of saved.value.skins) void tex(e.id);
}

async function show() {
  const e = sel.value;
  if (!viewer || !e) return;
  const url = await tex(e.id);
  if (!url) return;
  await viewer.loadSkin(url, { model: e.slim ? "slim" : "default" });
  const cape = profile.value?.capes.find((c) => c.id === e.cape);
  if (cape) await viewer.loadCape(cape.png);
  else viewer.resetCape();
}

onMounted(async () => {
  await reload();
  await nextTick();
  if (canvas.value) {
    viewer = new SkinViewer({ canvas: canvas.value, width: 300, height: 420, zoom: 0.75 });
    viewer.animation = new WalkingAnimation();
    viewer.autoRotate = true;
    viewer.autoRotateSpeed = 0.6;
  }
  await show();
  await loadProfile();
});
onUnmounted(() => viewer?.dispose());
watch(() => [saved.value.selected, saved.value.skins.map((s) => s.id + s.slim + s.cape).join()], () => void show());

async function loadProfile() {
  if (!app.acc.account) return;
  try {
    profile.value = await skinProfile();
    const acc = app.acc.account;
    // first time this account is seen: save its current skin as a preset
    if (profile.value.skin && !saved.value.imported.includes(acc.uuid)) {
      const cape = profile.value.capes.find((c) => c.active)?.id ?? null;
      await reload(await skinImport(acc.name, profile.value.skin, profile.value.slim, cape, acc.uuid));
    } else if (!saved.value.imported.includes(acc.uuid)) {
      await reload(await skinMarkImported(acc.uuid));
    }
  } catch (e) {
    msg.value = { ok: false, text: String(e) };
  }
}

async function choose(id: string) {
  await reload(await skinSelect(id));
}
async function apply() {
  if (!sel.value) return;
  busy.value = true;
  msg.value = null;
  try {
    await skinApply(sel.value.id, profile.value?.capes.map((c) => c.id) ?? []);
    msg.value = { ok: true, text: "Skin applied to your account" };
  } catch (e) {
    msg.value = { ok: false, text: String(e) };
  } finally {
    busy.value = false;
  }
}

// ----- edit dialog -----
interface Draft { editing: string | null; name: string; slim: boolean; cape: string | null; png: string | null; preview: string | null; err: string }
const draft = ref<Draft | null>(null);
async function openNew() {
  draft.value = { editing: null, name: "", slim: false, cape: null, png: null, preview: null, err: "" };
}
async function openEdit(e: SkinEntry) {
  draft.value = { editing: e.id, name: e.name, slim: e.slim, cape: e.cape, png: null, preview: await tex(e.id), err: "" };
}
async function chooseTexture() {
  const d = draft.value;
  if (!d) return;
  const p = await pickFile("PNG skin", ["png"]);
  if (!p) return;
  try {
    d.png = await readFileB64(p);
    d.preview = `data:image/png;base64,${d.png}`;
    d.err = "";
    if (!d.name) d.name = p.split(/[\\/]/).pop()?.replace(/\.png$/i, "") ?? "Skin";
  } catch (e) {
    d.err = String(e);
  }
}
async function saveDraft() {
  const d = draft.value;
  if (!d) return;
  try {
    delete textures.value[d.editing ?? ""];
    const s = await skinUpsert(d.editing, d.name, d.slim, d.cape, d.png);
    if (d.editing) textures.value = Object.fromEntries(Object.entries(textures.value).filter(([k]) => k !== d.editing));
    await reload(s);
    draft.value = null;
  } catch (e) {
    d.err = String(e);
  }
}
async function removeDraft() {
  const d = draft.value;
  if (!d?.editing) return;
  await reload(await skinDelete(d.editing));
  draft.value = null;
}
</script>

<template>
  <div class="cols">
    <aside class="card stack side">
      <canvas ref="canvas" class="view" />
      <div class="center"><strong>{{ sel?.name ?? "No skin selected" }}</strong></div>
      <button class="btn accent" :disabled="!sel || !signed || busy" @click="apply">Apply to account</button>
      <div v-if="!signed" class="muted">Sign in (top bar) to apply skins and use your capes.</div>
      <div v-if="msg" :class="msg.ok ? 'ok' : 'err'">{{ msg.text }}</div>
    </aside>
    <section class="stack">
      <div class="row"><h2 class="grow">Skins</h2><button class="btn accent" @click="openNew">+ Add skin</button></div>
      <p v-if="!saved.skins.length" class="muted">No skins yet. Add a 64×64 PNG, or sign in to import your current one.</p>
      <div class="grid">
        <article v-for="e in saved.skins" :key="e.id" class="card sk" :class="{ on: e.id === saved.selected }" @click="choose(e.id)">
          <SkinHead :src="textures[e.id] || null" :size="72" />
          <strong>{{ e.name }}</strong>
          <span class="muted">{{ e.slim ? "Slim" : "Wide" }}</span>
          <button class="btn" @click.stop="openEdit(e)">Edit</button>
        </article>
      </div>
    </section>

    <Modal v-if="draft" :title="draft.editing ? 'Edit skin' : 'Adding a skin'" :width="460" @close="draft = null">
      <div class="row"><SkinHead :src="draft.preview" :size="96" /><div class="stack grow">
        <label>Name</label><input v-model="draft.name" class="inp" placeholder="My skin" />
        <button class="btn" @click="chooseTexture"><Icon n="upload" :size="16" />{{ draft.editing ? "Replace texture" : "Choose a texture" }}</button>
      </div></div>
      <div v-if="draft.err" class="err">{{ draft.err }}</div>
      <label>Arm style</label>
      <div class="tabs-row"><button class="chip" :class="{ on: !draft.slim }" @click="draft.slim = false">Wide</button><button class="chip" :class="{ on: draft.slim }" @click="draft.slim = true">Slim</button></div>
      <label>Cape</label>
      <div class="tabs-row">
        <button class="chip" :class="{ on: !draft.cape }" @click="draft.cape = null">No cape</button>
        <button v-for="c in profile?.capes ?? []" :key="c.id" class="chip" :class="{ on: draft.cape === c.id }" @click="draft.cape = c.id">{{ c.alias }}</button>
      </div>
      <div v-if="!signed" class="muted">Sign in to use your capes.</div>
      <div v-else-if="profile && !profile.capes.length" class="muted">No capes on this account.</div>
      <div class="row">
        <button class="btn accent" :disabled="!draft.editing && !draft.png" @click="saveDraft"><Icon n="check" :size="16" />{{ draft.editing ? "Save" : "Add skin" }}</button>
        <button class="btn" @click="draft = null"><Icon n="close" :size="15" />Cancel</button>
        <button v-if="draft.editing" class="btn danger" @click="removeDraft"><Icon n="trash" :size="16" />Delete</button>
      </div>
    </Modal>
  </div>
</template>

<style scoped>
.cols { display: grid; grid-template-columns: 340px minmax(0, 1fr); gap: 16px; align-items: start; }
.side { justify-items: center; }
.view { width: 300px; height: 420px; }
.center { text-align: center; }
.grid { display: grid; grid-template-columns: repeat(auto-fill, minmax(150px, 1fr)); gap: 10px; }
.sk { display: grid; gap: 6px; justify-items: center; cursor: pointer; border: 2px solid transparent; }
.sk.on { border-color: var(--accent); }
h2 { margin: 0; }
</style>
