<script setup lang="ts">
import { getCurrentWindow } from "@tauri-apps/api/window";
import { computed, onMounted, ref, watch } from "vue";
import { useRoute, useRouter } from "vue-router";
import { play, stop, onProgress } from "./api";
import { app, dockInstance, loadSettings, refreshApp, setDockInstance, setOverlay } from "./app";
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
  { to: "/discover", name: "discover", label: "Discover", icon: "🔍" },
  { to: "/", name: "home", label: "Home", icon: "🏠" },
  { to: "/instances", name: "instances", label: "Instance", icon: "📦" },
  { to: "/seedmap", name: "seedmap", label: "Seed Map", icon: "🗺" },
];
const active = (n: string) => (n === "instances" ? ["instances", "instance"].includes(String(route.name)) : n === "discover" ? ["discover", "project"].includes(String(route.name)) : route.name === n);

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
      <button class="circ" :disabled="trail.list.length < 2" @click="nav.back()">‹</button>
      <button class="circ" :disabled="!trail.fwd.length" @click="nav.forward()">›</button>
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
      <button class="btn" title="App settings" @click="app.settingsOpen = true">⚙</button>
      <button class="win" @click="win.minimize()">–</button>
      <button class="win" @click="win.toggleMaximize()">▢</button>
      <button class="win close" @click="win.close()">✕</button>
    </header>
    <UpdateBanner />
    <p v-if="error" class="err pad">{{ error }}</p>
    <main class="page"><router-view /></main>

    <nav class="dock glassy" :class="{ bar: app.settings.dock === 1 }">
      <span v-if="app.settings.dock === 1" class="lbl">Instance:</span>
      <div class="sel" @click="menu = !menu">
        <img v-if="sel" :src="loaderIcon(sel.loader)" width="28" height="28" alt="" />
        <div class="grow"><div class="t">{{ sel ? ellipsize(sel.name, 20) : "No instance" }}</div><div class="muted s">{{ sel ? sub(sel) : "" }}</div></div>
        <span>▾</span>
        <div v-if="menu" class="menu card" @mouseleave="menu = false">
          <div v-if="!app.instances.length" class="muted">No instances yet</div>
          <div v-for="i in app.instances" :key="i.id" class="opt" @click.stop="setDockInstance(i.id); menu = false">
            <img :src="loaderIcon(i.loader)" width="26" height="26" alt="" />
            <div><div>{{ ellipsize(i.name, 20) }}</div><div class="muted s">{{ sub(i) }}</div></div>
          </div>
        </div>
      </div>
      <button class="go" :class="{ stop: selBusy }" :disabled="!sel || (selBusy && !selRunning)" :title="selBusy ? 'Stop' : 'Start'" @click="toggle">{{ selBusy ? "⏹" : "▶" }}<template v-if="app.settings.dock === 1"> {{ selBusy ? "Stop" : "Play" }}</template></button>
      <span class="sep" />
      <router-link v-for="d in items" :key="d.name" :to="d.to" class="dbtn" :class="{ on: active(d.name) }"><span>{{ d.icon }}</span><b>{{ d.label }}</b></router-link>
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
.circ { width: 34px; height: 34px; border-radius: 50%; border: 0; background: var(--card-hover); font-size: 20px; line-height: 1; }
.circ:disabled { opacity: .35; cursor: default; }
.crumbs { display: flex; gap: 8px; font-size: 16px; white-space: nowrap; }
.cur { color: var(--text); }
.link { cursor: pointer; }
.link:hover { color: var(--text); }
.pill { display: flex; align-items: center; gap: 8px; background: var(--card); border-radius: 18px; padding: 6px 14px; color: var(--muted); }
.pill i { width: 8px; height: 8px; border-radius: 50%; background: var(--muted); }
.pill.on { color: var(--accent); }
.pill.on i { background: var(--accent); }
.win { width: 40px; height: 34px; border: 0; background: transparent; border-radius: 8px; }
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
.go { min-width: 54px; padding: 0 14px; white-space: nowrap; height: 46px; border: 0; border-radius: 14px; background: var(--accent); color: var(--on-accent); font-size: 20px; }
.go.stop { background: var(--danger); color: #fff; }
.go:disabled { opacity: .45; }
.sep { width: 1px; height: 28px; background: rgba(255, 255, 255, .2); }
.dbtn { display: flex; flex-direction: column; align-items: center; gap: 1px; min-width: 76px; padding: 6px 12px; border-radius: 12px; text-decoration: none; color: var(--text); font-size: 18px; transition: transform .12s, box-shadow .12s; }
.dbtn b { font-size: 11px; font-weight: 500; }
.dbtn:hover { transform: scale(1.06); box-shadow: 0 0 14px color-mix(in srgb, var(--accent) 45%, transparent); }
.dbtn.on { background: var(--accent); color: var(--on-accent); }
@media (max-width: 1000px) { .name { display: none; } }
</style>
