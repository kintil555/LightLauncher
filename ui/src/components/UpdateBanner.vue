<script setup lang="ts">
import { ref } from "vue";
import { installUpdate, restartApp } from "../api";
import { app } from "../app";

const dismissed = ref(false);
</script>

<template>
  <div v-if="app.update.state !== 'idle' && !dismissed" class="banner row">
    <template v-if="app.update.state === 'available'">
      <span class="grow">Update available: <b>v{{ app.update.data.version }}</b></span>
      <button class="btn accent" @click="installUpdate()">Install</button>
      <button class="btn" @click="dismissed = true">Later</button>
    </template>
    <template v-else-if="app.update.state === 'downloading'"><span class="grow">Downloading update…</span></template>
    <template v-else-if="app.update.state === 'ready'">
      <span class="grow">Update installed.</span>
      <button class="btn accent" @click="restartApp()">Restart now</button>
    </template>
    <template v-else-if="app.update.state === 'error'">
      <span class="grow err">Update failed: {{ app.update.data }}</span>
      <button class="btn" @click="dismissed = true">Close</button>
    </template>
  </div>
</template>

<style scoped>
.banner { padding: 8px 18px; background: color-mix(in srgb, var(--accent) 18%, var(--panel)); }
</style>
