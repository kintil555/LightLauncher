<script setup lang="ts">
import { useRouter } from "vue-router";
import { app } from "../app";
import { ellipsize, loaderIcon, loaderLabel } from "../lib/format";

const router = useRouter();
</script>

<template>
  <div class="stack">
    <div class="row"><h2 class="grow">Instances</h2><button class="btn accent" @click="app.newOpen = true">+ New instance</button></div>
    <p v-if="!app.instances.length" class="muted">Nothing here yet. Create one to download any Minecraft version.</p>
    <article v-for="i in app.instances" :key="i.id" class="card row item" @click="router.push(`/instances/${i.id}`)">
      <img :src="loaderIcon(i.loader)" width="32" height="32" alt="" />
      <div class="grow"><strong>{{ ellipsize(i.name, 40) }}</strong><div class="muted">{{ loaderLabel(i.loader) }} {{ i.version }}{{ i.modpack_id ? " · modpack" : "" }}</div></div>
      <span v-if="i.id in app.busy" class="ok">{{ app.busy[i.id] ? "Running" : "Preparing…" }}</span>
    </article>
  </div>
</template>

<style scoped>
h2 { margin: 0; }
.item { cursor: pointer; gap: 12px; }
.item:hover { background: var(--card-hover); }
</style>
