<script setup lang="ts">
import { useRouter } from "vue-router";
import { app } from "../app";
import InstanceThumb from "../components/InstanceThumb.vue";
import { ellipsize, loaderLabel, tileColor } from "../lib/format";

const router = useRouter();
const kindLabel = (k: string) => ({ release: "Release", snapshot: "Snapshot", old_beta: "Beta", old_alpha: "Alpha" } as Record<string, string>)[k] ?? k;
const sub = (i: { loader: string; kind: string; version: string }) => `${i.loader === "vanilla" ? kindLabel(i.kind) : loaderLabel(i.loader)} ${ellipsize(i.version, 12)}`;
</script>

<template>
  <div class="stack">
    <div class="row"><h2 class="grow">Instances</h2><button class="btn accent" @click="app.newOpen = true">+ New instance</button></div>
    <p v-if="!app.instances.length" class="card muted">No instances yet. Create one to download any Minecraft version.</p>
    <div class="grid">
      <article v-for="i in app.instances" :key="i.id" class="tile" :style="{ '--t': tileColor(i.name) }" @click="router.push(`/instances/${i.id}`)">
        <InstanceThumb :id="i.id" />
        <div class="row info">
          <div class="lt" :style="{ background: `linear-gradient(135deg, ${tileColor(i.name)}, color-mix(in srgb, ${tileColor(i.name)} 72%, #000))` }">{{ (i.name[0] ?? "?").toUpperCase() }}</div>
          <div class="grow"><div class="nm">{{ ellipsize(i.name, 13) }}</div><div class="muted">{{ sub(i) }}</div></div>
          <span v-if="i.id in app.busy" class="ok">{{ app.busy[i.id] ? "Running" : "Preparing…" }}</span>
        </div>
      </article>
    </div>
  </div>
</template>

<style scoped>
.grid { display: grid; grid-template-columns: repeat(auto-fill, minmax(270px, 1fr)); gap: 14px; }
.tile { border-radius: 14px; overflow: hidden; cursor: pointer; border: 1px solid var(--card-hover); background: color-mix(in srgb, var(--card) 83%, var(--t)); transition: background .12s, border-color .12s; }
.tile:hover { border-color: var(--accent-dim); background: color-mix(in srgb, var(--card) 70%, var(--t)); }
.info { padding: 20px; gap: 16px; height: 104px; }
.lt { width: 64px; height: 64px; border-radius: 13px; display: grid; place-items: center; color: var(--on-accent); font-size: 32px; flex: none; }
.nm { font-size: 18px; }
</style>
