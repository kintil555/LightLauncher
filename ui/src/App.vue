<script setup lang="ts">
import { getCurrentWindow } from "@tauri-apps/api/window";
import { computed, nextTick, onMounted, onUnmounted, reactive, ref, watch } from "vue";
import { useRoute, useRouter } from "vue-router";
import { play, stop, onProgress } from "./api";
import { app, dockInstance, loadSettings, refreshApp, setDockInstance, setOverlay } from "./app";
import Icon from "./components/Icon.vue";
import AccountModal from "./components/AccountModal.vue";
import Downloads from "./components/Downloads.vue";
import NewInstance from "./components/NewInstance.vue";
import SettingsModal from "./components/SettingsModal.vue";
import UpdateBanner from "./components/UpdateBanner.vue";
import { ellipsize, loaderIcon, loaderLabel } from "./lib/format";
import { labelOf, setupNav, trail } from "./nav";

const route = useRoute();
const router = useRouter();
const nav = setupNav(router);
const win = getCurrentWindow();
const menu = ref(false);
const error = ref("");
watch(menu, (v) => setOverlay("dockmenu", v));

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
const accountLabel = computed(() => (app.acc.account ? `Playing as ${app.acc.account.name}` : "Sign in"));
const sub = (i: { loader: string; version: string }) => `${loaderLabel(i.loader)} ${i.version}`;

const items = [
  { to: "/discover", name: "discover", label: "Discover", icon: "search" },
  { to: "/", name: "home", label: "Home", icon: "home" },
  { to: "/instances", name: "instances", label: "Instance", icon: "cube" },
  { to: "/seedmap", name: "seedmap", label: "Seed Map", icon: "map" },
];
const active = (n: string) => (n === "instances" ? ["instances", "instance"].includes(String(route.name)) : n === "discover" ? ["discover", "project"].includes(String(route.name)) : route.name === n);

// Sliding highlight behind the active dock button (egui dock_indicator): the edge it travels toward leads, the other trails.
const itemsEl = ref<HTMLElement>();
const pill = reactive({ l: 0, r: 0, on: false, tl: "0s", tr: "0s" });
function place() {
  const wrap = itemsEl.value;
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
  pill.on = true;
}
let ro: ResizeObserver | undefined;
onMounted(() => {
  ro = new ResizeObserver(() => place());
  if (itemsEl.value) ro.observe(itemsEl.value);
  void nextTick(place);
  void document.fonts?.ready.then(place);
});
onUnmounted(() => ro?.disconnect());
watch(() => [route.name, app.settings.dock], () => void nextTick(place));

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
      <img src="/logo.png" width="34" height="34" alt="" data-tauri-drag-region />
      <strong class="name" data-tauri-drag-region>LightLauncher</strong>
      <button class="circ" :disabled="trail.list.length < 2" @click="nav.back()"><Icon n="back" :size="18" /></button>
      <button class="circ" :disabled="!trail.fwd.length" @click="nav.forward()"><Icon n="fwd" :size="18" /></button>
      <nav class="crumbs" data-tauri-drag-region>
        <template v-for="(c, i) in crumbs" :key="i">
          <span v-if="i" class="muted">›</span>
          <span :class="i + 1 === crumbs.length ? 'cur' : 'muted link'" @click="i + 1 < crumbs.length && nav.jump(i)">{{ ellipsize(c, 24) }}</span>
        </template>
      </nav>
      <span class="grow" data-tauri-drag-region />
      <span class="pill" :class="{ on: runningCount > 0 }"><i />{{ runningCount ? `${runningCount} running` : "No instances running" }}</span>
      <Downloads />
      <button class="btn" title="Microsoft account" @click="app.accountOpen = true">{{ accountLabel }}</button>
      <button class="btn" style="width: 34px; padding: 0" title="App settings" @click="app.settingsOpen = true"><Icon n="gear" :size="17" /></button>
      <button class="win" @click="win.minimize()"><Icon n="min" :size="16" /></button>
      <button class="win" @click="win.toggleMaximize()"><Icon n="max" :size="14" /></button>
      <button class="win close" @click="win.close()"><Icon n="close" :size="16" /></button>
    </header>
    <UpdateBanner />
    <p v-if="error" class="err pad">{{ error }}</p>
    <main class="page"><router-view /></main>

    <div class="fade" />
    <nav class="dock glassy" :class="{ bar: app.settings.dock === 1 }">
      <span v-if="app.settings.dock === 1" class="lbl">Instance:</span>
      <div class="sel" @click="menu = !menu">
        <img v-if="sel" :src="loaderIcon(sel.loader)" width="28" height="28" alt="" />
        <div class="grow"><div class="t">{{ sel ? ellipsize(sel.name, 20) : "No instance" }}</div><div class="muted s">{{ sel ? sub(sel) : "" }}</div></div>
        <Icon n="chev" :size="16" />
        <div v-if="menu" class="menu card" @mouseleave="menu = false">
          <div v-if="!app.instances.length" class="muted">No instances yet</div>
          <div v-for="i in app.instances" :key="i.id" class="opt" @click.stop="setDockInstance(i.id); menu = false">
            <img :src="loaderIcon(i.loader)" width="26" height="26" alt="" />
            <div><div>{{ ellipsize(i.name, 20) }}</div><div class="muted s">{{ sub(i) }}</div></div>
          </div>
        </div>
      </div>
      <button class="go" :class="{ stop: selBusy }" :disabled="!sel || (selBusy && !selRunning)" :title="selBusy ? 'Stop' : 'Start'" @click="toggle"><Icon :n="selBusy ? 'stop' : 'play'" :size="18" /><template v-if="app.settings.dock === 1">{{ selBusy ? "Stop" : "Play" }}</template></button>
      <span class="sep" />
      <div ref="itemsEl" class="items">
        <i class="hl" :style="{ left: pill.l + 'px', right: pill.r + 'px', opacity: pill.on ? 1 : 0, transition: `left ${pill.tl} cubic-bezier(.2,.8,.2,1), right ${pill.tr} cubic-bezier(.2,.8,.2,1), opacity .18s` }" />
        <router-link v-for="d in items" :key="d.name" :to="d.to" class="dbtn" :class="{ on: active(d.name) }"><Icon :n="d.icon" :size="app.settings.dock === 1 ? 22 : 26" /><b>{{ d.label }}</b></router-link>
      </div>
    </nav>

    <AccountModal v-if="app.accountOpen" @close="app.accountOpen = false" />
    <SettingsModal v-if="app.settingsOpen" @close="app.settingsOpen = false" />
    <NewInstance v-if="app.newOpen" @close="app.newOpen = false" />
  </div>
</template>

<style scoped>
.shell { display: grid; grid-template-rows: auto auto 1fr; height: 100%; }
.top { display: flex; gap: 8px; align-items: center; height: 60px; padding: 0 12px 0 18px; background: var(--panel); position: relative; z-index: 5; }
.name { font-size: 20px; margin-right: 8px; }
.circ { width: 30px; height: 30px; border-radius: 50%; display: grid; place-items: center; border: 1px solid rgba(0,0,0,.27); background: linear-gradient(135deg, color-mix(in srgb, var(--card-hover) 85%, #000), color-mix(in srgb, var(--card-hover) 70%, var(--card))); box-shadow: inset 0 0 0 1px rgba(255,255,255,.18); transition: filter .12s; }
.circ:hover:not(:disabled) { filter: brightness(1.25); }
.circ:disabled { opacity: .35; cursor: default; }
.crumbs { display: flex; gap: 8px; font-size: 16px; white-space: nowrap; }
.cur { color: var(--text); }
.link { cursor: pointer; }
.link:hover { color: var(--text); }
.pill { display: flex; align-items: center; gap: 8px; background: var(--card); border-radius: 18px; padding: 6px 14px; color: var(--muted); }
.pill i { width: 8px; height: 8px; border-radius: 50%; background: var(--muted); }
.pill.on { color: var(--accent); }
.pill.on i { background: var(--accent); }
.win { width: 44px; height: 36px; display: grid; place-items: center; border: 0; background: transparent; border-radius: 8px; }
.win:hover { background: var(--card-hover); }
.win.close:hover { background: var(--danger); }
.pad { padding: 0 16px; margin: 4px 0; }
.page { overflow: auto; padding: 8px 18px 120px; }

.dock { position: fixed; left: 50%; bottom: 14px; transform: translateX(-50%); display: flex; align-items: center; gap: 10px; padding: 8px 14px; background: var(--panel); border: 1px solid var(--card-hover); border-radius: 22px; z-index: 6; }
.dock.bar { left: 0; right: 0; bottom: 0; transform: none; border-radius: 0; border: 0; border-top: 1.5px solid var(--accent); height: 66px; padding: 0 28px; background: var(--panel); }
.lbl { background: var(--card); border-radius: 12px; padding: 7px 18px; }
.sel { position: relative; display: flex; align-items: center; gap: 10px; min-width: 214px; height: 46px; padding: 0 14px; background: var(--card); border: 1px solid var(--card-hover); border-radius: 12px; cursor: pointer; }
.sel:hover { border-color: var(--accent); }
.t { font-size: 14px; } .s { font-size: 11px; }
.menu { position: absolute; left: 0; bottom: 54px; width: 260px; max-height: 320px; overflow: auto; display: grid; gap: 4px; z-index: 9; background: var(--modal); }
.opt { display: flex; gap: 10px; align-items: center; padding: 6px 8px; border-radius: 10px; }
.opt:hover { background: var(--card-hover); }
.go { display: inline-flex; align-items: center; justify-content: center; gap: 8px; min-width: 54px; padding: 0 16px; white-space: nowrap; height: 46px; border: 1px solid rgba(0,0,0,.27); border-radius: 14px; background: linear-gradient(135deg, color-mix(in srgb, var(--accent) 78%, #000), color-mix(in srgb, var(--accent) 58%, #fff)); box-shadow: inset 0 0 0 1px rgba(255,255,255,.27), inset 0 0 0 2px rgba(255,255,255,.08), inset 0 1.5px 0 rgba(255,255,255,.22); color: var(--on-accent); font-size: 16px; font-weight: 600; transition: transform .12s, filter .12s; }
.go:hover:not(:disabled) { transform: scale(1.05); filter: brightness(1.12); }
.go.stop { background: linear-gradient(135deg, color-mix(in srgb, var(--danger) 78%, #000), color-mix(in srgb, var(--danger) 58%, #fff)); color: #fff; }
.go:disabled { opacity: .45; }
.sep { width: 1px; height: 28px; background: rgba(255, 255, 255, .2); }
.fade { position: fixed; left: 0; right: 0; bottom: 0; height: 120px; pointer-events: none; z-index: 5; background: linear-gradient(transparent, color-mix(in srgb, var(--bg) 92%, transparent)); }
html.glass .fade { display: none; }
.items { position: relative; display: flex; gap: 6px; }
.hl { position: absolute; top: 4px; bottom: 4px; border-radius: 16px; pointer-events: none; border: 1px solid rgba(0,0,0,.27); background: linear-gradient(135deg, color-mix(in srgb, var(--accent) 78%, #000), color-mix(in srgb, var(--accent) 58%, #fff)); box-shadow: 0 0 14px color-mix(in srgb, var(--accent) 45%, transparent), inset 0 0 0 1px rgba(255,255,255,.27), inset 0 0 0 2px rgba(255,255,255,.08), inset 0 1.5px 0 rgba(255,255,255,.22); }
.dock.bar .hl { top: 1px; bottom: 1px; border-radius: 14px; }
.dbtn { position: relative; z-index: 1; display: flex; flex-direction: column; align-items: center; justify-content: center; gap: 3px; min-width: 100px; height: 66px; padding: 4px 14px; border-radius: 16px; text-decoration: none; color: var(--text); border: 1px solid transparent; transition: transform .12s, color .22s, border-color .12s, background .12s, box-shadow .12s; }
.dbtn b { font-size: 12px; font-weight: 500; }
.dock.bar .dbtn { min-width: 100px; height: 52px; border-radius: 14px; }
.dbtn:hover:not(.on) { transform: scale(1.1); background: linear-gradient(135deg, var(--card-hover), var(--card)); border-color: color-mix(in srgb, var(--accent) 60%, transparent); box-shadow: 0 0 16px color-mix(in srgb, var(--accent) 35%, transparent); }
.dock.bar .dbtn:hover:not(.on) { transform: none; background: rgba(255,255,255,.1); border-color: transparent; box-shadow: none; }
.dbtn.on { color: var(--on-accent); }
@media (max-width: 1000px) { .name { display: none; } }
</style>
