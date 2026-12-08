<script setup lang="ts">
import { computed, ref, watch } from "vue";
import { useRoute, useRouter } from "vue-router";
import {
  addContent, checkUpdates, contentDelete, installContentVersion, contentMeta, contentToggle, instanceContent, instanceInfo, instanceLogs, instanceWorlds, listInstances, onProgress,
  openInstanceFolder, pickFiles, resolveInstalled, play, runningInstances, stop, type ContentMeta, type Folder, type UpdateItem, type InstInfo, type Instance, type World,
} from "../api";
import Icon from "../components/Icon.vue";
import IconPicker from "../components/IconPicker.vue";
import InstanceIcon from "../components/InstanceIcon.vue";
import InstanceSettings from "../components/InstanceSettings.vue";
import Modal from "../components/Modal.vue";
import PackPick from "../components/PackPick.vue";
import { fmtBytes, loaderLabel } from "../lib/format";

const route = useRoute();
const router = useRouter();
const id = computed(() => String(route.params.id));
const inst = ref<Instance | null>(null);
const info = ref<InstInfo | null>(null);
const state = ref<boolean | undefined>(undefined); // undefined = idle, false = preparing, true = running
const error = ref("");
const packOpen = ref(false);
const setOpen = ref(false);
const iconOpen = ref(false);

type Tab = "content" | "files" | "worlds" | "logs";
const TABS: [Tab, string][] = [["content", "Content"], ["files", "Files"], ["worlds", "Worlds"], ["logs", "Logs"]];
const KINDS: [Folder, string, string][] = [["mods", "Mods", "mod"], ["resourcepacks", "Resource packs", "resourcepack"], ["shaderpacks", "Shaders", "shader"]];
const tab = ref<Tab>("content");
const sub = ref(0);
const rows = ref<ContentMeta[]>([]);
const worlds = ref<World[]>([]);
const logs = ref<string[]>([]);
let logEnd = 0;
const kindLabel = (k: string) => ({ release: "Release", snapshot: "Snapshot", old_beta: "Beta", old_alpha: "Alpha" } as Record<string, string>)[k] ?? k;
const folder = computed(() => KINDS[sub.value][0]);

async function refresh() {
  try {
    inst.value = (await listInstances()).find((i) => i.id === id.value) ?? null;
    info.value = await instanceInfo(id.value);
    const run = await runningInstances();
    state.value = id.value in run ? run[id.value] : undefined;
    if (tab.value === "logs") {
      // only new lines cross the IPC bridge; a chatty game used to re-send the whole buffer ~10×/s
      const [from, lines] = await instanceLogs(id.value, logEnd);
      logs.value = from === logEnd ? logs.value.concat(lines).slice(-4000) : lines;
      logEnd = from + lines.length;
    }
    else if (tab.value === "worlds") worlds.value = await instanceWorlds(id.value);
    else if (tab.value === "content") {
      const names = (await instanceContent(id.value, folder.value)).filter((n) => !n.startsWith("."));
      rows.value = await contentMeta(id.value, folder.value, names);
    }
  } catch (e) {
    error.value = String(e);
  }
}
onProgress(() => void refresh());
watch(id, () => { logEnd = 0; logs.value = []; });
watch([tab, sub, id], () => void refresh(), { immediate: true });

async function run(f: () => Promise<unknown>) {
  error.value = "";
  try {
    await f();
    await refresh();
  } catch (e) {
    error.value = String(e);
  }
}
async function addFiles() {
  const files = await pickFiles("Content", folder.value === "mods" ? ["jar"] : ["zip"]);
  if (files.length) await run(() => addContent(id.value, folder.value, files));
}
const browse = () => router.push({ name: "discover", query: { inst: id.value, type: KINDS[sub.value][2] } });
const detail = ref<{ title: string; desc: string } | null>(null);
async function details(r: ContentMeta) {
  error.value = "";
  try {
    const x = await resolveInstalled(id.value, folder.value, r.file);
    if (x.project) router.push({ name: "project", params: { id: x.project }, query: { title: x.title, ptype: KINDS[sub.value][2], desc: x.desc, author: x.author, downloads: String(x.downloads), icon: x.icon } });
    else detail.value = { title: x.title || r.file, desc: x.desc || "No description available (file not found on Modrinth)." };
  } catch (e) {
    error.value = String(e);
  }
}
const openMap = (w: World) => router.push({ name: "seedmap", query: { inst: id.value, world: w.name } });
const afterDup = (nid: string) => { setOpen.value = false; router.push(`/instances/${nid}`); };
const afterDel = () => { setOpen.value = false; router.replace("/instances"); };
const disabled = (n: string) => n.endsWith(".disabled");

// Multi-select like the Modrinth App: checkboxes, Shift+click selects a range, bulk enable / disable / remove.
// Keyed by the file name without ".disabled" so toggling a file keeps it selected.
const base = (n: string) => n.replace(/\.disabled$/, "");
const selected = ref(new Set<string>());
let anchor = -1;
const selRows = computed(() => rows.value.filter((r) => selected.value.has(base(r.file))));
const allSel = computed(() => rows.value.length > 0 && selRows.value.length === rows.value.length);
function pick(i: number, e: MouseEvent) {
  const next = new Set(selected.value);
  const on = !next.has(base(rows.value[i].file));
  const [a, b] = e.shiftKey && anchor >= 0 ? [Math.min(anchor, i), Math.max(anchor, i)] : [i, i];
  for (let k = a; k <= b; k++) {
    const key = base(rows.value[k].file);
    if (on) next.add(key);
    else next.delete(key);
  }
  anchor = i;
  selected.value = next;
}
function pickAll() {
  selected.value = allSel.value ? new Set() : new Set(rows.value.map((r) => base(r.file)));
  anchor = -1;
}
const clearSel = () => { selected.value = new Set(); anchor = -1; };
watch([tab, sub, id], clearSel);
// drop selections whose file is gone (removed outside the app)
watch(rows, (rs) => {
  const live = new Set(rs.map((r) => base(r.file)));
  if ([...selected.value].some((k) => !live.has(k))) selected.value = new Set([...selected.value].filter((k) => live.has(k)));
});
/** Sequential: every call renames or deletes a file in the same folder. */
const bulk = (want: "enable" | "disable" | "remove") => run(async () => {
  for (const r of selRows.value) {
    if (want === "remove") await contentDelete(id.value, folder.value, r.file);
    else if ((want === "enable") === disabled(r.file)) await contentToggle(id.value, folder.value, r.file);
  }
  if (want === "remove") clearSel();
});
// Updates (same check as the Modrinth App: SHA-1 of every file -> newest compatible version).
const upd = ref<Record<string, UpdateItem>>({});
const checking = ref(false);
const updating = ref(false);
const updList = computed(() => rows.value.map((r) => upd.value[r.file]).filter((u): u is UpdateItem => !!u));
let checkSeq = 0;
async function checkAll() {
  const my = ++checkSeq;
  checking.value = true;
  try {
    const list = await checkUpdates(id.value, folder.value);
    if (my === checkSeq) upd.value = Object.fromEntries(list.map((u) => [u.file, u]));
  } catch (e) {
    if (my === checkSeq) error.value = String(e);
  } finally {
    if (my === checkSeq) checking.value = false;
  }
}
const ptypeOf = () => KINDS[sub.value][2];
async function applyUpdate(r: ContentMeta, u: UpdateItem) {
  await installContentVersion(id.value, u.project, u.version, r.name || u.name, ptypeOf(), r.file);
}
async function updateOne(r: ContentMeta) {
  const u = upd.value[r.file];
  if (!u) return;
  await run(() => applyUpdate(r, u));
  const { [r.file]: _gone, ...rest } = upd.value;
  upd.value = rest;
}
async function updateAll() {
  updating.value = true;
  await run(async () => {
    for (const r of rows.value) {
      const u = upd.value[r.file];
      if (u) await applyUpdate(r, u);
    }
  });
  upd.value = {};
  updating.value = false;
}
// re-check when the folder / instance changes and after installs finished (progress events refresh `rows`)
watch([tab, sub, id], () => { upd.value = {}; if (tab.value === "content") void checkAll(); }, { immediate: true });
const rowKey = computed(() => rows.value.map((r) => r.file).join("|"));
watch(rowKey, (k, o) => { if (o !== undefined && tab.value === "content" && !updating.value) void checkAll(); });

const pos = (p: [number, number, number]) => p.map((v) => Math.round(v)).join(", ");
const worldSub = (w: World) => [w.seed ? `Seed ${w.seed}` : "", w.version ?? "", w.player ? `Last at ${pos(w.player[0])}` : ""].filter(Boolean).join("  •  ");
</script>

<template>
  <div v-if="inst" class="stack">
    <div class="row head">
      <button class="tile" title="Change icon" aria-label="Change icon" @click="iconOpen = true"><InstanceIcon :inst="inst" :size="60" :radius="12" /><span class="pen"><Icon n="edit" :size="12" /></span></button>
      <div class="grow">
        <h2>{{ inst.name }}</h2>
        <div class="muted">{{ kindLabel(inst.kind) }} {{ inst.version }}  •  {{ info?.jar_ready ? "jar ready" : "jar not downloaded" }}  •  {{ inst.max_ram }} MB</div>
        <div v-if="inst.loader !== 'vanilla'" class="muted">{{ loaderLabel(inst.loader) }} {{ inst.loader_version }}  •  {{ info?.loader_installed ? "installed" : "not installed" }}</div>
      </div>
      <button class="btn big sq" title="Instance settings" @click="setOpen = true"><Icon n="gear" :size="20" /></button>
      <button v-if="state === undefined" class="btn accent big" @click="run(() => play(id))"><Icon n="play" :size="17" />Play</button>
      <button v-else class="btn danger big" :disabled="state === false" @click="run(() => stop(id))"><Icon v-if="state" n="stop" :size="17" />{{ state ? "Stop" : "Preparing…" }}</button>
    </div>
    <p v-if="error" class="err">{{ error }}</p>
    <hr />
    <div class="tabs-row"><button v-for="t in TABS" :key="t[0]" class="chip" :class="{ on: tab === t[0] }" @click="tab = t[0]">{{ t[1] }}</button></div>

    <template v-if="tab === 'content'">
      <div class="tabs-row"><button v-for="(k, i) in KINDS" :key="k[0]" class="chip" :class="{ on: sub === i }" @click="sub = i">{{ k[1] }}</button></div>
      <div class="row bar">
        <button class="btn accent" @click="addFiles"><Icon n="plus" :size="16" />Add file</button>
        <button class="btn" @click="browse">Browse content</button>
        <button v-if="inst.modpack_id" class="btn" :disabled="state !== undefined" @click="packOpen = true">Update modpack</button>
        <button v-if="updList.length" class="btn accent" :disabled="updating || state !== undefined" :title="state !== undefined ? 'Stop the game first' : ''" @click="updateAll"><Icon n="download" :size="16" />Update all ({{ updList.length }})</button>
        <button v-else class="btn" :disabled="checking" @click="checkAll"><i v-if="checking" class="spin" />{{ checking ? "Checking…" : "Check updates" }}</button>
        <span class="muted">{{ rows.length }} items</span>
      </div>
      <div v-if="rows.length" class="row selbar" :class="{ active: selRows.length }">
        <label class="row chk"><input type="checkbox" :checked="allSel" :indeterminate="selRows.length > 0 && !allSel" @change="pickAll" />
          <span class="muted">{{ selRows.length ? `${selRows.length} selected` : "Select all" }}</span></label>
        <template v-if="selRows.length">
          <span class="grow" />
          <button class="btn sm" @click="bulk('enable')">Enable</button>
          <button class="btn sm" @click="bulk('disable')">Disable</button>
          <button class="btn sm dsoft" @click="bulk('remove')"><Icon n="close" :size="13" />Remove</button>
          <button class="btn sm" @click="clearSel">Clear</button>
        </template>
      </div>
      <div v-if="!rows.length" class="card muted">Nothing installed here. Add files or browse content.</div>
      <div v-for="(r, i) in rows" :key="r.file" class="card crow" :class="{ sel: selected.has(base(r.file)) }">
        <input type="checkbox" class="rchk" :checked="selected.has(base(r.file))" :title="'Select (Shift+click for a range)'" @click="pick(i, $event)" />
        <div class="ic"><img v-if="r.icon" :src="r.icon" alt="" /><span v-else>{{ (r.name[0] ?? "?").toUpperCase() }}</span></div>
        <div class="txt" :class="{ off: disabled(r.file) }">
          <div class="t" title="View details" @click="details(r)">{{ r.name }}<span v-if="upd[r.file]" class="upd" :title="`New: ${upd[r.file].name}`">Update available</span></div>
          <div class="muted s">{{ r.desc || r.file }}</div>
        </div>
        <button class="sw" role="switch" :aria-checked="!disabled(r.file)" :class="{ on: !disabled(r.file) }" :title="disabled(r.file) ? 'Enable' : 'Disable'" @click="run(() => contentToggle(id, folder, r.file))"><i /></button>
        <button v-if="upd[r.file]" class="btn accent" style="width: 86px" :disabled="updating || state !== undefined" :title="`Update to ${upd[r.file].name}`" @click="updateOne(r)"><Icon n="download" :size="14" />Update</button>
        <button class="btn" style="width: 78px" @click="details(r)">Details</button>
        <button class="btn dsoft" style="width: 34px; padding: 0" title="Remove" @click="run(() => contentDelete(id, folder, r.file))"><Icon n="close" :size="15" /></button>
      </div>
    </template>

    <div v-else-if="tab === 'files'" class="card stack">
      <code class="muted">{{ info?.dir }}</code>
      <div>Client jar {{ inst.version }}: {{ info?.jar_size != null ? fmtBytes(info.jar_size) : "missing" }}</div>
      <button class="btn" style="justify-self: start" @click="openInstanceFolder(id)"><Icon n="folder" :size="16" />Open instance folder</button>
    </div>

    <template v-else-if="tab === 'worlds'">
      <div v-if="!worlds.length" class="card muted">No worlds yet.</div>
      <div v-for="w in worlds" :key="w.name" class="card row">
        <div class="grow"><div>{{ w.name }}</div><div class="muted s">{{ worldSub(w) }}</div></div>
        <button v-if="w.seed" class="btn" @click="openMap(w)"><Icon n="map" :size="16" />Open in Seed Map</button>
      </div>
    </template>

    <div v-else class="card"><pre class="logs">{{ logs.join("\n") || "No logs yet." }}</pre></div>

    <Modal v-if="detail" :title="detail.title" @close="detail = null"><p class="muted">{{ detail.desc }}</p></Modal>
    <IconPicker v-if="iconOpen" :inst="inst" @close="iconOpen = false" @changed="(i) => (inst = i)" />
    <InstanceSettings v-if="setOpen" :inst="inst" :running="state !== undefined" @close="setOpen = false; refresh()" @duplicated="afterDup" @deleted="afterDel" />
    <PackPick v-if="packOpen" :project="inst.modpack_id" :update="id" @close="packOpen = false" />
  </div>
  <p v-else class="muted">Instance not found.</p>
</template>

<style scoped>
.head { gap: 14px; }
h2 { margin: 0; }
.tile { padding: 0; border: 0; background: none; border-radius: 12px; cursor: pointer; flex: none; transition: transform .12s, box-shadow .12s; }
.tile { position: relative; }
.tile:hover { transform: scale(1.05); box-shadow: 0 0 0 2px var(--accent-dim); }
.pen { position: absolute; right: -5px; bottom: -5px; width: 22px; height: 22px; border-radius: 50%; display: grid; place-items: center; background: var(--accent); color: var(--on-accent); border: 2px solid var(--bg); box-shadow: 0 2px 6px rgba(0, 0, 0, .35); pointer-events: none; }
.big { height: 46px; min-width: 140px; font-size: 18px; border-radius: 14px; }
.big.sq { min-width: 46px; width: 46px; padding: 0; }
hr { width: 100%; border: 0; border-top: 1px solid var(--card-hover); margin: 4px 0; }
.bar { gap: 8px; }
.crow { display: flex; align-items: center; gap: 12px; padding: 12px; }
.ic { width: 44px; height: 44px; border-radius: 10px; background: var(--card-hover); display: grid; place-items: center; overflow: hidden; flex: none; }
.ic img { width: 100%; height: 100%; object-fit: cover; image-rendering: pixelated; }
.txt { flex: 1; min-width: 0; display: grid; gap: 2px; }
.t { font-size: 15px; cursor: pointer; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
.s { font-size: 12.5px; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
.off { opacity: .5; }
.upd { margin-left: 8px; padding: 1px 8px; border-radius: 999px; font-size: 11px; color: var(--on-accent); background: var(--accent); vertical-align: 1px; }
.crow.sel { box-shadow: inset 0 0 0 1px color-mix(in srgb, var(--accent) 70%, transparent); background: color-mix(in srgb, var(--accent) 8%, var(--card)); }
.rchk { width: 16px; height: 16px; flex: none; margin: 0; cursor: pointer; }
.selbar { gap: 8px; min-height: 34px; padding: 0 12px; border-radius: 10px; }
.selbar.active { background: color-mix(in srgb, var(--accent) 12%, var(--card)); }
.chk { gap: 10px; cursor: pointer; }
.chk input { width: 16px; height: 16px; margin: 0; cursor: pointer; }
/* accent toggle switch */
.sw { position: relative; flex: none; width: 40px; height: 22px; padding: 0; border: 0; border-radius: 11px; cursor: pointer; background: var(--card-hover); transition: background .18s, box-shadow .18s; }
.sw i { position: absolute; top: 3px; left: 3px; width: 16px; height: 16px; border-radius: 50%; background: var(--muted); transition: transform .18s cubic-bezier(.2,.8,.2,1), background .18s; }
.sw.on { background: var(--accent); box-shadow: 0 0 10px color-mix(in srgb, var(--accent) 40%, transparent); }
.sw.on i { transform: translateX(18px); background: var(--on-accent); }
.sw:hover { filter: brightness(1.1); }
.sw:focus-visible { outline: 2px solid var(--accent); outline-offset: 2px; }
.logs { max-height: 360px; overflow: auto; margin: 0; font: 12px/1.4 ui-monospace, Consolas, monospace; white-space: pre-wrap; color: var(--muted); }
</style>
