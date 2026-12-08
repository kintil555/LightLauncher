<script setup lang="ts">
// Update notification, bottom right like `updater::window` in the egui app.
import { computed, onMounted, ref, watch } from "vue";
import { appVersion, installUpdate, restartApp } from "../api";
import { app, setOverlay } from "../app";

const dismissed = ref(false);
const current = ref("");
const visible = computed(() => app.update.state !== "idle" && !(app.update.state === "available" && dismissed.value) && !(app.update.state === "error" && dismissed.value));
watch(visible, (v) => setOverlay("update", v), { immediate: true });
watch(() => app.update.state, (s) => { if (s === "downloading") dismissed.value = false; });
onMounted(async () => (current.value = await appVersion().catch(() => "")));
</script>

<template>
  <Teleport to="body">
    <aside v-if="visible" class="notice" role="status">
      <h3>Update available</h3>
      <template v-if="app.update.state === 'available'">
        <strong>EmeraldLauncher {{ app.update.data.version }} is out<template v-if="current"> (you have {{ current }})</template></strong>
        <p v-if="app.update.data.notes.trim()" class="muted notes">{{ app.update.data.notes.trim().slice(0, 240) }}</p>
        <div class="row"><button class="btn accent" @click="installUpdate()">Update now</button><button class="btn" @click="dismissed = true">Later</button></div>
      </template>
      <div v-else-if="app.update.state === 'downloading'" class="row"><i class="spin" />Downloading update…</div>
      <template v-else-if="app.update.state === 'ready'">
        <span>Update installed. Restart to finish.</span>
        <div class="row"><button class="btn accent" @click="restartApp()">Restart now</button></div>
      </template>
      <template v-else-if="app.update.state === 'error'">
        <span class="err">{{ app.update.data }}</span>
        <div class="row"><button class="btn" @click="dismissed = true">Close</button></div>
      </template>
    </aside>
  </Teleport>
</template>

<style scoped>
.notice { position: fixed; right: 18px; bottom: 18px; z-index: 40; width: 336px; display: grid; gap: 10px; padding: 16px 18px; background: var(--popup); border: 1px solid var(--card-hover); border-radius: 16px; box-shadow: 0 12px 32px rgba(0, 0, 0, .45); }
h3 { margin: 0; font-size: 18px; color: var(--accent); }
.notes { margin: 0; font-size: 12px; white-space: pre-wrap; max-height: 100px; overflow: auto; }
</style>
