<script setup lang="ts">
import { onMounted, ref } from "vue";
import { getSettings, saveSettings, type Settings } from "../api";

const s = ref<Settings | null>(null);
const saved = ref(false);

onMounted(async () => (s.value = await getSettings()));

// Written once when the field loses focus, never per keystroke (rule from the egui app).
async function commit() {
  if (!s.value) return;
  await saveSettings(s.value);
  saved.value = true;
  setTimeout(() => (saved.value = false), 1200);
}
</script>

<template>
  <div v-if="s" class="card form">
    <label>Default Java executable <span class="muted">(empty = managed runtime per Minecraft version)</span></label>
    <input v-model="s.java_path" class="inp" placeholder="auto" @blur="commit" />
    <span v-if="saved" class="muted">Saved</span>
  </div>
</template>

<style scoped>
.form { display: flex; flex-direction: column; gap: 8px; max-width: 520px; }
</style>
