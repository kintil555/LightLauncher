<script setup lang="ts">
// Port of the egui skins tab (`skins.rs`): preview column, saved-skin cards, add / edit dialog.
import { computed, onMounted, ref, watch } from "vue";
import { pickFile, readFileB64, skinApply, skinDelete, skinSelect, skinUpsert, type SkinEntry } from "../api";
import { app } from "../app";
import CapeThumb from "../components/CapeThumb.vue";
import Icon from "../components/Icon.vue";
import Modal from "../components/Modal.vue";
import SkinPreview from "../components/SkinPreview.vue";
import { ellipsize, tileColor } from "../lib/format";
import { renderSkin } from "../lib/skinRender";
import { importCurrent, loadSkins, setSaved, skins, syncAccount } from "../lib/skins";

const msg = ref<{ ok: boolean; text: string } | null>(null);
const busy = ref(false);
const renders = ref<Record<string, string>>({});

const sel = computed(() => skins.saved.skins.find((s) => s.id === skins.saved.selected));
const signed = computed(() => !!app.acc.account);
const capes = computed(() => skins.profile?.capes ?? []);
const capePng = (id: string | null | undefined) => capes.value.find((c) => c.id === id)?.png ?? null;

onMounted(() => void loadSkins().catch((e) => (msg.value = { ok: false, text: String(e) })));

watch(
  () => skins.saved.skins.map((e) => [e.id, skins.textures[e.id], e.slim, capePng(e.cape)] as const),
  async (list) => {
    for (const [id, tex, slim, cape] of list) {
      if (!tex) continue;
      const url = await renderSkin(tex, slim, cape).catch(() => "");
      renders.value[id] = url;
    }
  },
  { immediate: true },
);

async function guard(f: () => Promise<unknown>) {
  msg.value = null;
  try {
    await f();
  } catch (e) {
    msg.value = { ok: false, text: String(e) };
  }
}
const choose = (id: string) => guard(async () => setSaved(await skinSelect(id)));
const importNow = () => guard(() => importCurrent(null));
async function apply() {
  const e = sel.value;
  if (!e) return;
  busy.value = true;
  await guard(async () => {
    await skinApply(e.id, capes.value.map((c) => c.id));
    msg.value = { ok: true, text: "Skin applied to your account" };
    await syncAccount();
  });
  busy.value = false;
}

// ----- add / edit dialog -----
interface Draft { editing: string | null; name: string; slim: boolean; cape: string | null; png: string | null; preview: string | null; err: string }
const draft = ref<Draft | null>(null);
const openNew = () => (draft.value = { editing: null, name: "", slim: false, cape: null, png: null, preview: null, err: "" });
async function openEdit(e: SkinEntry) {
  await choose(e.id);
  draft.value = { editing: e.id, name: e.name, slim: e.slim, cape: e.cape, png: null, preview: skins.textures[e.id] ?? null, err: "" };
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
    if (!d.name.trim()) d.name = p.split(/[\\/]/).pop()?.replace(/\.png$/i, "") ?? "Skin";
  } catch (e) {
    d.err = String(e);
  }
}
async function saveDraft() {
  const d = draft.value;
  if (!d) return;
  try {
    const s = await skinUpsert(d.editing, d.name, d.slim, d.cape, d.png);
    if (d.editing && d.png) delete skins.textures[d.editing];
    await setSaved(d.editing ? await skinSelect(d.editing) : s);
    draft.value = null;
  } catch (e) {
    d.err = String(e);
  }
}
async function removeDraft() {
  const d = draft.value;
  if (!d?.editing) return;
  try {
    await setSaved(await skinDelete(d.editing));
    delete skins.textures[d.editing];
    draft.value = null;
  } catch (e) {
    d.err = String(e);
  }
}
</script>

<template>
  <div class="skins">
    <div class="head"><h2>Skins</h2><span class="beta">Beta</span></div>
    <div class="cols">
      <aside class="side">
        <h3>Preview</h3>
        <SkinPreview class="view" :skin="sel ? skins.textures[sel.id] ?? null : null" :slim="sel?.slim ?? false" :cape="capePng(sel?.cape)" empty="No skin selected" />
        <div class="muted small">Drag to rotate</div>
        <h3 v-if="sel">{{ ellipsize(sel.name, 26) }}</h3>
        <div class="actions">
          <template v-if="sel">
            <button class="btn" @click="openEdit(sel)">Edit</button>
            <button class="btn" @click="openEdit(sel)">Change cape</button>
          </template>
          <button class="btn accent" :disabled="!sel || !signed || busy" @click="apply">{{ busy ? "Applying…" : "Apply to account" }}</button>
          <button v-if="skins.profile?.skin" class="btn" @click="importNow">Import current skin</button>
        </div>
        <div v-if="!signed" class="muted small">Sign in to apply skins and use capes.</div>
        <div v-if="msg" class="small" :class="msg.ok ? 'ok' : 'err'">{{ msg.text }}</div>
        <div v-if="skins.error" class="small err">{{ skins.error }}</div>
      </aside>

      <section class="saved">
        <h3>Saved skins</h3>
        <div class="grid">
          <button class="tile add" @click="openNew"><b>+</b><span>Add a skin</span></button>
          <div v-for="e in skins.saved.skins" :key="e.id" class="tile" :class="{ on: e.id === skins.saved.selected }" :style="{ '--tint': tileColor(e.name) }"
            role="button" tabindex="0" @click="choose(e.id)" @keydown.enter="choose(e.id)">
            <img v-if="renders[e.id]" :src="renders[e.id]" alt="" />
            <span class="name">{{ ellipsize(e.name, 16) }}</span>
            <button class="pen" title="Edit" @click.stop="openEdit(e)"><Icon n="edit" :size="14" /></button>
          </div>
        </div>
      </section>
    </div>

    <Modal v-if="draft" :title="draft.editing ? 'Edit skin' : 'Adding a skin'" :width="602" @close="draft = null">
      <div class="dlg">
        <SkinPreview class="dview" :skin="draft.preview" :slim="draft.slim" :cape="capePng(draft.cape)" empty="Choose a texture" />
        <div class="form">
          <strong>Name</strong>
          <input v-model="draft.name" class="inp" placeholder="My skin" />
          <strong>Texture</strong>
          <div><button class="btn" @click="chooseTexture"><Icon n="upload" :size="16" />Replace texture</button></div>
          <div v-if="draft.err" class="err small">{{ draft.err }}</div>
          <strong>Arm style</strong>
          <div class="tabs-row"><button class="chip" :class="{ on: !draft.slim }" @click="draft.slim = false">Wide</button><button class="chip" :class="{ on: draft.slim }" @click="draft.slim = true">Slim</button></div>
          <strong>Cape</strong>
          <div class="capes">
            <button class="cape" :class="{ on: !draft.cape }" @click="draft.cape = null"><span class="muted">No<br />cape</span></button>
            <button v-for="c in capes" :key="c.id" class="cape" :class="{ on: draft.cape === c.id }" :title="c.alias" @click="draft.cape = c.id"><CapeThumb :src="c.png" /></button>
          </div>
          <div v-if="!signed" class="muted small">Sign in to use your capes.</div>
          <div v-else-if="skins.profile && !capes.length" class="muted small">No capes on this account.</div>
          <div class="row">
            <button class="btn accent" :disabled="!draft.editing && !draft.png" @click="saveDraft"><Icon n="check" :size="16" />{{ draft.editing ? "Save" : "Add skin" }}</button>
            <button class="btn" @click="draft = null"><Icon n="close" :size="15" />Cancel</button>
            <button v-if="draft.editing" class="btn dsoft" @click="removeDraft"><Icon n="trash" :size="16" />Delete</button>
          </div>
        </div>
      </div>
    </Modal>
  </div>
</template>

<style scoped>
/* centred as a whole, like the egui page: 280px preview + up to 760px of cards */
.skins { display: flex; flex-direction: column; gap: 12px; height: 100%; width: min(100%, 1076px); margin: 0 auto; }
.head { display: flex; align-items: center; gap: 8px; }
.beta { padding: 0 6px; font-size: 11px; border-radius: 4px; background: var(--accent-dim); color: #fff; }
.cols { flex: 1; min-height: 0; display: grid; grid-template-columns: 280px minmax(0, 1fr); gap: 36px; }
.side { display: flex; flex-direction: column; gap: 8px; min-height: 0; overflow: auto; }
h3 { margin: 0; font-size: 18px; }
.view { flex: 1 0 150px; max-height: 380px; }
.actions { display: flex; flex-wrap: wrap; gap: 8px; }
.small { font-size: 12px; }
.saved { display: flex; flex-direction: column; gap: 8px; min-height: 0; }
.grid { overflow: auto; display: grid; grid-template-columns: repeat(auto-fill, minmax(150px, 1fr)); gap: 12px; align-content: start; padding-right: 6px; }
.tile { position: relative; display: flex; flex-direction: column; align-items: center; justify-content: flex-end; aspect-ratio: 5 / 7; min-width: 0; padding: 12px 10px 10px; border-radius: 14px; border: 1px solid var(--card-hover); cursor: pointer; overflow: hidden; background: linear-gradient(135deg, color-mix(in srgb, var(--card) 78%, var(--tint)), color-mix(in srgb, var(--card) 70%, #000)); }
.tile:hover { background: linear-gradient(135deg, color-mix(in srgb, var(--card) 64%, var(--tint)), color-mix(in srgb, var(--card) 70%, #000)); }
.tile.on { border: 2px solid var(--accent); }
.tile.add { justify-content: center; gap: 6px; --tint: var(--accent-dim); }
.add b { font-size: 40px; font-weight: 400; line-height: 1; color: var(--accent); }
.tile img { position: absolute; left: 10px; top: 12px; width: calc(100% - 20px); height: calc(100% - 50px); object-fit: contain; }
.name { font-size: 15px; white-space: nowrap; }
.pen { position: absolute; right: 8px; top: 8px; width: 26px; height: 26px; display: grid; place-items: center; padding: 0; border: 0; border-radius: 8px; background: rgba(0, 0, 0, .43); visibility: hidden; }
.pen:hover { background: var(--card-hover); }
.tile:hover .pen, .tile.on .pen, .pen:focus-visible { visibility: visible; }
.dlg { display: grid; grid-template-columns: 200px minmax(0, 1fr); gap: 22px; align-items: start; }
.dview { height: 300px; }
.form { display: grid; gap: 8px; }
.capes { display: flex; flex-wrap: wrap; gap: 8px; max-height: 170px; overflow: auto; }
.cape { width: 56px; height: 80px; padding: 0; display: grid; place-items: center; border-radius: 10px; border: 1px solid var(--card-hover); background: color-mix(in srgb, var(--card) 90%, var(--accent-dim)); }
.cape.on { border: 2px solid var(--accent); }
</style>
