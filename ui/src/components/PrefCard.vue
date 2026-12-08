<script setup lang="ts">
// Selectable card with a mini launcher preview (egui `pref_card`).
import DockPreview from "./DockPreview.vue";
import Icon from "./Icon.vue";
defineProps<{ title: string; sub: string; selected: boolean; glass: boolean; dock: 0 | 1 }>();
</script>

<template>
  <button type="button" class="pref" :class="{ sel: selected }" :aria-pressed="selected">
    <DockPreview :variant="dock" :glass="glass" />
    <span class="name">{{ title }}<i v-if="selected"><Icon n="check" :size="16" /></i></span>
    <span class="muted sub">{{ sub }}</span>
  </button>
</template>

<style scoped>
.pref { display: grid; gap: 2px; padding: 10px; text-align: left; border-radius: 14px; border: 2px solid var(--card-hover); background: linear-gradient(135deg, color-mix(in srgb, var(--card) 95%, #fff), color-mix(in srgb, var(--card) 70%, var(--bg))); min-width: 0; }
.pref:hover { border-color: var(--accent-dim); }
.pref.sel { border-color: var(--accent); background: linear-gradient(135deg, color-mix(in srgb, var(--card) 78%, var(--accent)), color-mix(in srgb, var(--card) 94%, var(--accent))); }
.name { display: flex; justify-content: space-between; margin-top: 8px; font-size: 15px; }
.name i { font-style: normal; color: var(--accent); }
.sub { font-size: 11px; }
</style>
