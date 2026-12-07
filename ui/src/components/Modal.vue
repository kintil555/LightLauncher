<script setup lang="ts">
import { onMounted, onUnmounted } from "vue";
import Icon from "./Icon.vue";
defineProps<{ title: string; width?: number }>();
const emit = defineEmits<{ close: [] }>();
// Esc closes, like the egui modal (an open dropdown consumes Esc first).
const esc = (e: KeyboardEvent) => { if (e.key === "Escape") emit("close"); };
onMounted(() => window.addEventListener("keydown", esc));
onUnmounted(() => window.removeEventListener("keydown", esc));
</script>

<template>
  <Teleport to="body">
    <div class="veil" @mousedown.self="emit('close')">
      <section class="modal" :style="{ width: (width ?? 460) + 'px' }">
        <header class="row"><h3>{{ title }}</h3><span style="flex: 1" /><button class="btn" @click="emit('close')"><Icon n="close" :size="16" /></button></header>
        <slot />
      </section>
    </div>
  </Teleport>
</template>

<style scoped>
.veil { position: fixed; inset: 0; z-index: 50; background: rgba(0, 0, 0, .63); display: grid; place-items: center; }
.modal { max-width: 94vw; max-height: 86vh; overflow: auto; background: var(--modal); border: 1px solid var(--card-hover); border-radius: 16px; padding: 16px; display: grid; gap: 12px; }
h3 { margin: 0; font-size: 18px; color: var(--accent); }
</style>
