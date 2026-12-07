<script setup lang="ts">
import { ref, watch } from "vue";
import { useRouter } from "vue-router";
import { lastWorld, play, skinsList, skinTexture, stop, type Instance } from "../api";
import { app, refreshApp } from "../app";
import SkinHead from "../components/SkinHead.vue";
import { ellipsize, loaderIcon, loaderLabel, tileColor } from "../lib/format";

const router = useRouter();
const error = ref("");
const head = ref<string | null>(null);
const worlds = ref<Record<string, { name: string; icon: string | null } | null>>({});

watch(() => app.instances.map((i) => i.id).join(), async () => {
  for (const i of app.instances) {
    if (!(i.id in worlds.value)) worlds.value[i.id] = await lastWorld(i.id).catch(() => null);
  }
}, { immediate: true });

void (async () => {
  try {
    const s = await skinsList();
    if (s.selected) head.value = await skinTexture(s.selected);
  } catch {
    head.value = null;
  }
})();

async function toggle(i: Instance) {
  error.value = "";
  try {
    if (i.id in app.busy) await stop(i.id);
    else await play(i.id);
    await refreshApp();
  } catch (e) {
    error.value = String(e);
  }
}
const kindLabel = (k: string) => ({ release: "Release", snapshot: "Snapshot", old_beta: "Beta", old_alpha: "Alpha" } as Record<string, string>)[k] ?? k;
const sub = (i: Instance) => (i.loader === "vanilla" ? `${kindLabel(i.kind)} ${ellipsize(i.version, 12)}` : `${loaderLabel(i.loader)} ${ellipsize(i.version, 12)}`);
</script>

<template>
  <div class="stack">
    <section class="row hero" @click="router.push('/skins')">
      <SkinHead :src="head" :size="72" />
      <div>
        <h2>Welcome, {{ app.acc.account?.name ?? "Guest" }}</h2>
        <div class="muted">Click the head to customize your skin</div>
      </div>
    </section>
    <div class="row"><h3 class="grow">Instances</h3><button class="btn accent" @click="app.newOpen = true">+ New instance</button></div>
    <p v-if="error" class="err">{{ error }}</p>
    <p v-if="!app.instances.length" class="muted">No instances yet. Create one to download any Minecraft version.</p>
    <div class="grid">
      <article v-for="i in app.instances" :key="i.id" class="card inst" @click="router.push(`/instances/${i.id}`)">
        <div class="thumb" :style="{ background: tileColor(i.name) + '33' }">
          <img v-if="worlds[i.id]?.icon" :src="worlds[i.id]!.icon!" width="64" height="64" alt="" />
          <span v-else class="muted">{{ worlds[i.id] ? worlds[i.id]!.name : "🗺  No world played yet" }}</span>
        </div>
        <div class="row"><img :src="loaderIcon(i.loader)" width="26" height="26" alt="" /><div class="grow"><strong>{{ ellipsize(i.name, 22) }}</strong><div class="muted">{{ sub(i) }}</div></div></div>
        <button class="btn" :class="{ accent: !(i.id in app.busy), danger: i.id in app.busy }" @click.stop="toggle(i)">{{ i.id in app.busy ? (app.busy[i.id] ? "⏹ Stop" : "Preparing…") : "▶ Play" }}</button>
      </article>
    </div>
  </div>
</template>

<style scoped>
.hero { cursor: pointer; gap: 16px; }
.hero h2 { margin: 0; }
.grid { display: grid; grid-template-columns: repeat(auto-fill, minmax(240px, 1fr)); gap: 12px; }
.inst { display: grid; gap: 10px; cursor: pointer; }
.inst:hover { background: var(--card-hover); }
.thumb { height: 96px; border-radius: 10px; display: grid; place-items: center; font-size: 12.5px; }
.thumb img { border-radius: 8px; image-rendering: pixelated; }
h3 { margin: 0; }
</style>
