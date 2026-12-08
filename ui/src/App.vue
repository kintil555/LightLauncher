<script setup lang="ts">
import { getCurrentWindow } from "@tauri-apps/api/window";
import { computed, nextTick, onMounted, onUnmounted, reactive, ref, watch } from "vue";
import { useRoute, useRouter } from "vue-router";
import { mapHide, play, stop, onProgress } from "./api";
import { app, dockInstance, loadSettings, refreshApp, setDockInstance, setOverlay } from "./app";
import Icon from "./components/Icon.vue";
import InstanceIcon from "./components/InstanceIcon.vue";
import Toasts from "./components/Toasts.vue";
import AccountModal from "./components/AccountModal.vue";
import MiniHead from "./components/MiniHead.vue";
import Downloads from "./components/Downloads.vue";
import NewInstance from "./components/NewInstance.vue";
import SettingsModal from "./components/SettingsModal.vue";
import UpdateBanner from "./components/UpdateBanner.vue";
import { ellipsize, loaderIcon, loaderLabel } from "./lib/format";
import { loadSkins, skins, syncAccount } from "./lib/skins";
import { labelOf, setupNav, trail } from "./nav";

const route = useRoute();
const router = useRouter();
const nav = setupNav(router);
// safety net: the seed map's native webview never outlives its page
router.afterEach((to) => { if (to.name !== "seedmap") void mapHide().catch(() => undefined); });
const win = getCurrentWindow();
const menu = ref(false);
const maximized = ref(false);
let unResize: (() => void) | undefined;
const syncMaximized = async () => (maximized.value = await win.isMaximized().catch(() => false));
onMounted(async () => {
  await syncMaximized();
  unResize = await win.onResized(() => void syncMaximized()).catch(() => undefined);
});
onUnmounted(() => unResize?.());
const error = ref("");
watch(menu, (v) => setOverlay("dockmenu", v));
// like egui `SkinsUi::poll`: the account's skin is fetched as soon as someone is signed in, on any page
watch(() => app.acc.account?.uuid, () => void syncAccount(), { immediate: true });

onProgress(() => void refreshApp().catch((e) => (error.value = String(e))));
onMounted(() => {
  void loadSettings();
  // the first navigation happened before the trail was installed
  trail.list = [{ path: route.fullPath, name: String(route.name), label: labelOf(String(route.name), route.params, route.query, String(route.meta.title ?? "")) }];
});

const sel = computed(() => dockInstance());
const selBusy = computed(() => !!sel.value && sel.value.id in app.busy);
const selRunning = computed(() => !!sel.value && app.busy[sel.value.id] === true);
const runningCount = computed(() => Object.values(app.busy).filter(Boolean).length);
const crumbs = computed(() => trail.list.map((c) => (c.name === "instance" ? labelOf(c.name, { id: c.path.split("/").pop() }, {}, c.label) : c.label)));
const accountLabel = computed(() => app.acc.account?.name ?? "Sign in");
// the account's live skin, else the selected preset (what the Home hero head shows)
const headSrc = computed(() => skins.profile?.skin ?? (skins.saved.selected ? skins.textures[skins.saved.selected] || null : null));
onMounted(() => void loadSkins().catch(() => undefined));
const sub = (i: { loader: string; version: string }) => `${loaderLabel(i.loader)} ${i.version}`;

const ITEMS = {
  discover: { to: "/discover", name: "discover", label: "Discover", icon: "search" },
  home: { to: "/", name: "home", label: "Home", icon: "home" },
  instances: { to: "/instances", name: "instances", label: "Instance", icon: "cube" },
  seedmap: { to: "/seedmap", name: "seedmap", label: "Seed Map", icon: "map" },
};
const isBar = computed(() => app.settings.dock === 1);
// egui order: floating = Home, Discover, Instance, Seed Map after the picker; bar = Home, Discover | Instance, Seed Map
const items = [ITEMS.home, ITEMS.discover, ITEMS.instances, ITEMS.seedmap];
const fade = computed(() => !isBar.value && !["home", "skins"].includes(String(route.name)));
const active = (n: string) => (n === "instances" ? ["instances", "instance"].includes(String(route.name)) : n === "discover" ? ["discover", "project"].includes(String(route.name)) : route.name === n);

// Sliding highlight behind the active dock button (egui dock_indicator): the edge it travels toward leads, the other trails.
const dockEl = ref<HTMLElement>();
const pill = reactive({ l: 0, r: 0, t: 0, h: 0, on: false, tl: "0s", tr: "0s" });
function place() {
  const wrap = dockEl.value;
  const el = wrap?.querySelector<HTMLElement>(".dbtn.on");
  if (!wrap || !el) {
    pill.on = false;
    return;
  }
  const l = el.offsetLeft, r = wrap.clientWidth - (el.offsetLeft + el.offsetWidth);
  if (pill.on && l !== pill.l) {
    const right = l > pill.l;
    pill.tl = right ? ".34s" : ".1s";
    pill.tr = right ? ".1s" : ".34s";
  } else if (!pill.on) pill.tl = pill.tr = "0s";
  pill.l = l;
  pill.r = r;
  pill.t = el.offsetTop;
  pill.h = el.offsetHeight;
  pill.on = true;
}
const pillStyle = computed(() => ({
  left: `${pill.l}px`, right: `${pill.r}px`, top: `${pill.t}px`, height: `${pill.h}px`, opacity: pill.on ? 1 : 0,
  transition: `left ${pill.tl} cubic-bezier(.2,.8,.2,1), right ${pill.tr} cubic-bezier(.2,.8,.2,1), top .12s, height .12s, opacity .18s`,
}));
let ro: ResizeObserver | undefined;
function outsideMenu(e: PointerEvent) {
  if (menu.value && !(e.target as HTMLElement).closest(".sel")) menu.value = false;
}
onMounted(() => {
  ro = new ResizeObserver(() => place());
  if (dockEl.value) ro.observe(dockEl.value);
  window.addEventListener("pointerdown", outsideMenu, true);
  window.addEventListener("resize", place);
  void nextTick(place);
  void document.fonts?.ready.then(place);
});
onUnmounted(() => {
  ro?.disconnect();
  window.removeEventListener("pointerdown", outsideMenu, true);
  window.removeEventListener("resize", place);
});
watch(() => [route.name, app.settings.dock], () => void nextTick(place));
watch(() => app.settingsOpen, (v) => { if (v) menu.value = false; });

async function toggle() {
  const i = sel.value;
  if (!i) return;
  error.value = "";
  try {
    if (selBusy.value) await stop(i.id);
    else await play(i.id);
    await refreshApp();
  } catch (e) {
    error.value = String(e);
  }
}
</script>

<template>
  <div class="shell">
    <header class="top glassy" data-tauri-drag-region>
      <img src="/logo.png" width="28" height="28" alt="" data-tauri-drag-region />
      <strong class="name" data-tauri-drag-region>EmeraldLauncher</strong>
      <button class="hbtn" title="Back" :disabled="trail.list.length < 2" @click="nav.back()"><Icon n="back" :size="17" /></button>
      <button class="hbtn" title="Forward" :disabled="!trail.fwd.length" @click="nav.forward()"><Icon n="fwd" :size="17" /></button>
      <nav class="crumbs" data-tauri-drag-region>
        <template v-for="(c, i) in crumbs" :key="i">
          <Icon v-if="i" n="fwd" :size="13" class="muted sepc" />
          <span :class="i + 1 === crumbs.length ? 'cur' : 'muted link'" @click="i + 1 < crumbs.length && nav.jump(i)">{{ ellipsize(c, 24) }}</span>
        </template>
      </nav>
      <span class="grow" data-tauri-drag-region />
      <span class="pill" :class="{ on: runningCount > 0 }"><i />{{ runningCount ? `${runningCount} running` : "No instances running" }}</span>
      <Downloads />
      <button class="hbtn account" :class="{ signed: !!app.acc.account }" :title="app.acc.account ? `Playing as ${app.acc.account.name}` : 'Microsoft account'" @click="app.accountOpen = true"><MiniHead v-if="app.acc.account" :src="headSrc" :size="22" /><Icon v-else n="user" :size="16" />{{ accountLabel }}</button>
      <button class="hbtn" title="App settings" @click="app.settingsOpen = true"><Icon n="gear" :size="17" /></button>
      <span class="divider" />
      <div class="wins">
        <button class="win" title="Minimize" aria-label="Minimize" @click="win.minimize()"><Icon n="min" :size="16" :sw="1.5" /></button>
        <button class="win" :title="maximized ? 'Restore' : 'Maximize'" :aria-label="maximized ? 'Restore' : 'Maximize'" @click="win.toggleMaximize()"><Icon :n="maximized ? 'restore' : 'max'" :size="15" :sw="1.5" /></button>
        <button class="win close" title="Close" aria-label="Close" @click="win.close()"><Icon n="close" :size="17" :sw="1.5" /></button>
      </div>
    </header>
    <main class="page" :class="{ withbar: isBar, mapmode: route.name === 'seedmap' }">
      <p v-if="error" class="err">{{ error }}</p>
      <router-view />
    </main>

    <div v-if="fade" class="fade" />
    <nav ref="dockEl" class="dock" :class="isBar ? 'wide glassy' : 'floating'">
      <i class="hl" :style="pillStyle" />
      <span v-if="isBar" class="lbl">Instance:</span>
      <div class="sel" @click="menu = !menu">
        <i class="fx" />
        <InstanceIcon v-if="sel" :inst="sel" :size="isBar ? 28 : 30" />
        <img v-else :src="loaderIcon('vanilla')" :width="isBar ? 28 : 30" :height="isBar ? 28 : 30" alt="" />
        <div class="grow info">
          <div class="s muted">{{ sel ? sub(sel) : "INSTANCE" }}</div>
          <div class="t">{{ sel ? ellipsize(sel.name, 20) : "No instance" }}</div>
        </div>
        <Icon n="chev" :size="16" class="chevron" />
        <div v-if="menu" class="menu" @click.stop>
          <div v-if="!app.instances.length" class="muted">No instances yet</div>
          <div v-for="i in app.instances" :key="i.id" class="opt" :class="{ on: sel?.id === i.id }" @click="setDockInstance(i.id); menu = false">
            <InstanceIcon :inst="i" :size="26" />
            <div><div>{{ ellipsize(i.name, 20) }}</div><div class="muted s">{{ sub(i) }}</div></div>
          </div>
        </div>
      </div>
      <button class="go" :class="{ stop: selBusy }" :disabled="!sel || (selBusy && !selRunning)" :title="selBusy ? 'Stop' : 'Start'" @click="toggle">
        <Icon :n="selBusy ? 'stop' : 'play'" :size="isBar ? 18 : 28" /><template v-if="isBar">{{ selBusy ? "Stop" : "Play" }}</template>
      </button>
      <span v-if="isBar" class="sep" />
      <template v-for="d in items" :key="d.name">
        <span v-if="isBar && d.name === 'instances'" class="sep inner" />
        <router-link :to="d.to" class="dbtn" :class="[d.name, { on: active(d.name) }]">
          <Icon :n="d.icon" :size="isBar ? 22 : d.name === 'home' ? 32 : 24" /><b>{{ d.label }}</b>
        </router-link>
      </template>
    </nav>

    <UpdateBanner />
    <Toasts />
    <AccountModal v-if="app.accountOpen" @close="app.accountOpen = false" />
    <SettingsModal v-if="app.settingsOpen" @close="app.settingsOpen = false" />
    <NewInstance v-if="app.newOpen" @close="app.newOpen = false" />
  </div>
</template>

<style scoped>
.shell { display: grid; grid-template-rows: auto minmax(0, 1fr); height: 100%; }
.top { display: flex; gap: 6px; align-items: center; height: 52px; padding: 0 0 0 16px; background: var(--panel); border-bottom: 1px solid var(--card); position: relative; z-index: 5; user-select: none; }
.name { font-size: 17px; margin-right: 10px; }
.crumbs { display: flex; align-items: center; gap: 6px; margin-left: 6px; font-size: 14px; white-space: nowrap; }
.cur { color: var(--text); }
.link { cursor: pointer; }
.link:hover { color: var(--text); }
.pill { display: flex; align-items: center; gap: 8px; background: var(--card); border-radius: 16px; padding: 4px 12px; margin-right: 4px; font-size: 13px; color: var(--muted); }
.pill i { width: 8px; height: 8px; border-radius: 50%; background: var(--muted); }
.pill.on { color: var(--accent); }
.pill.on i { background: var(--accent); }
.account { color: var(--text); padding: 0 12px; background: var(--card); gap: 8px; }
.account.signed { padding-left: 6px; }
.divider { width: 1px; height: 20px; margin: 0 6px; background: var(--card-hover); }
.wins { display: flex; align-self: stretch; }
.win { width: 46px; display: grid; place-items: center; padding: 0; border: 0; background: transparent; color: var(--muted); transition: background .12s, color .12s; }
.win:hover { background: var(--card-hover); color: var(--text); }
.win.close:hover { background: rgb(232 17 35); color: #fff; }
.page { box-sizing: border-box; overflow: auto; padding: 26px 32px 110px; min-height: 0; }
.page.withbar { padding-bottom: 92px; }
/* seed map fills the whole page; the native map webview stops above the dock */
.page.mapmode { overflow: hidden; padding: 12px 16px 112px; }
.page.mapmode.withbar { padding-bottom: 76px; }
.fade { position: fixed; left: 0; right: 0; bottom: 0; height: 120px; pointer-events: none; z-index: 5; background: linear-gradient(transparent, color-mix(in srgb, var(--bg) 92%, transparent)); }
html.glass .fade { display: none; }

.dock { position: fixed; display: flex; align-items: center; z-index: 6; }
/* default: separate floating buttons, no panel behind them (centre line 62px above the bottom) */
.dock.floating { left: 50%; bottom: 18px; height: 88px; transform: translateX(-50%); white-space: nowrap; }
.dock.wide { left: 0; right: 0; bottom: 0; height: 66px; padding: 0 28px; background: var(--panel); border-top: 1.5px solid var(--accent); }
.dock.wide::before { content: ""; position: absolute; left: 0; right: 0; top: 0; height: 16px; pointer-events: none; background: linear-gradient(color-mix(in srgb, var(--accent) 22%, transparent), transparent); }

.lbl { width: 108px; height: 34px; margin-right: 8px; display: grid; place-items: center; flex: none; font-size: 13px; border: 1px solid var(--card-hover); border-radius: 12px; background: linear-gradient(135deg, color-mix(in srgb, var(--card) 60%, var(--card-hover)), color-mix(in srgb, var(--card) 70%, var(--bg))); }
.sel { position: relative; display: flex; align-items: center; gap: 10px; flex: none; cursor: pointer; background: linear-gradient(135deg, color-mix(in srgb, var(--card) 60%, var(--card-hover)), color-mix(in srgb, var(--card) 70%, var(--bg))); border: 1px solid transparent; transition: border-color .12s; }
.floating .sel { width: 230px; height: 58px; margin-right: 8px; padding: 0 14px; border-radius: 16px; }
.wide .sel { width: 214px; height: 46px; margin-right: 24px; padding: 0 12px; border-radius: 12px; border-color: var(--card-hover); }
.sel:hover { border-color: color-mix(in srgb, var(--accent) 70%, var(--card-hover)); }
.info { display: flex; flex-direction: column; overflow: hidden; white-space: nowrap; }
.wide .info { flex-direction: column-reverse; }
.t { font-size: 14px; line-height: 1.35; }
.s { font-size: 11px; line-height: 1.35; }
.floating .chevron { transform: rotate(180deg); color: var(--muted); }
.menu { position: absolute; left: 0; bottom: calc(100% + 8px); width: 100%; min-width: 216px; max-height: 256px; overflow: auto; display: grid; gap: 4px; padding: 8px; z-index: 9; cursor: default; background: var(--popup); border: 1px solid var(--card-hover); border-radius: 12px; box-shadow: 0 10px 28px rgba(0,0,0,.45); }
.opt { display: flex; gap: 10px; align-items: center; min-height: 42px; padding: 2px 8px; border-radius: 10px; cursor: pointer; }
.opt:hover { background: rgba(255,255,255,.09); }
.opt.on { background: color-mix(in srgb, var(--accent) 24%, transparent); }

.go { display: inline-flex; align-items: center; justify-content: center; gap: 8px; flex: none; white-space: nowrap; color: var(--on-accent); font-size: 19px; border: 1px solid rgba(0,0,0,.27); background: linear-gradient(135deg, color-mix(in srgb, var(--accent) 78%, #000), color-mix(in srgb, var(--accent) 58%, #fff)); box-shadow: 0 0 14px color-mix(in srgb, var(--accent) 45%, transparent), inset 0 0 0 1px rgba(255,255,255,.27), inset 0 0 0 2px rgba(255,255,255,.08), inset 0 1.5px 0 rgba(255,255,255,.22); transition: transform .12s, filter .12s; }
.floating .go { width: 76px; height: 58px; margin-right: 18px; border-radius: 16px; }
.wide .go { width: 132px; height: 50px; margin-right: 34px; border-radius: 12px; }
.go:hover:not(:disabled) { filter: brightness(1.12); }
.floating .go:hover:not(:disabled) { transform: scale(1.1); }
.go.stop { background: linear-gradient(135deg, color-mix(in srgb, var(--danger) 78%, #000), color-mix(in srgb, var(--danger) 58%, #fff)); color: #fff; }
.go:disabled { background: linear-gradient(135deg, var(--card-hover), var(--card)); color: var(--muted); box-shadow: none; cursor: default; }
.sep { width: 1px; height: 44px; flex: none; background: var(--card-hover); margin-right: 34px; }
.sep.inner { margin: 0 12px 0 11px; }

.hl { position: absolute; pointer-events: none; border-radius: 16px; border: 1px solid rgba(0,0,0,.27); background: linear-gradient(135deg, color-mix(in srgb, var(--accent) 78%, #000), color-mix(in srgb, var(--accent) 58%, #fff)); box-shadow: 0 0 14px color-mix(in srgb, var(--accent) 45%, transparent), inset 0 0 0 1px rgba(255,255,255,.27), inset 0 0 0 2px rgba(255,255,255,.08), inset 0 1.5px 0 rgba(255,255,255,.22); }
.wide .hl { border-radius: 14px; }
.dbtn { position: relative; z-index: 1; display: flex; flex-direction: column; align-items: center; justify-content: center; gap: 3px; flex: none; text-decoration: none; color: var(--text); border: 1px solid transparent; transition: transform .12s, color .22s, border-color .12s, background .12s, box-shadow .12s; }
.dbtn b { font-size: 11px; font-weight: 500; }
.floating .dbtn { width: 108px; height: 58px; margin: 0 18px 0 0; border-radius: 16px; background: linear-gradient(135deg, color-mix(in srgb, var(--card) 60%, var(--card-hover)), color-mix(in srgb, var(--card) 70%, var(--bg))); gap: 1px; }
.floating .dbtn.home { width: 118px; height: 80px; margin-right: 24px; }
.floating .dbtn.home b { font-size: 13px; }
.floating .dbtn.seedmap { margin-right: 0; }
.floating .dbtn:hover:not(.on) { transform: scale(1.12); border-color: color-mix(in srgb, var(--accent) 60%, transparent); box-shadow: 0 0 16px color-mix(in srgb, var(--accent) 35%, transparent); }
html.glass .floating .dbtn, html.glass .floating .sel { background: rgba(255,255,255,.08); backdrop-filter: blur(14px) saturate(1.15); }
.wide .dbtn { height: 50px; border-radius: 14px; }
.wide .dbtn b { font-size: 12px; }
.wide .dbtn.home { width: 84px; margin-right: 6px; }
.wide .dbtn.discover { width: 120px; }
.wide .dbtn.instances { width: 100px; margin-right: 6px; }
.wide .dbtn.seedmap { width: 110px; }
.wide .dbtn:hover:not(.on) { background: rgba(255,255,255,.1); }
.dbtn.on, .floating .dbtn.on { color: var(--on-accent); background: transparent; backdrop-filter: none; }
@media (max-width: 980px) {
  .lbl { display: none; }
  .dock.wide { padding: 0 14px; }
  .wide .go { margin-right: 20px; }
  .sep { margin-right: 20px; }
}
@media (max-width: 1000px) { .name { display: none; } }
</style>
