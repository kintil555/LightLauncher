<script setup lang="ts">
// Instance icon: built-in Ore UI icon, a custom image, or the coloured letter tile (old instances).
import { computed, ref, watch } from "vue";
import type { Instance } from "../api";
import { tileColor } from "../lib/format";
import { builtinUrl, customIcon, iconRev } from "../lib/instanceIcon";

const props = defineProps<{ inst: Pick<Instance, "id" | "name" | "icon">; size: number; radius?: number }>();
const custom = ref<string | null>(null);
watch([() => props.inst.id, () => props.inst.icon, iconRev], async ([id, icon]) => {
  custom.value = null;
  if (icon !== "custom") return;
  const url = await customIcon(id);
  if (props.inst.id === id && props.inst.icon === "custom") custom.value = url;
}, { immediate: true });
const src = computed(() => (props.inst.icon?.startsWith("builtin:") ? builtinUrl(props.inst.icon) : custom.value));
const bg = computed(() => `linear-gradient(135deg, ${tileColor(props.inst.name)}, color-mix(in srgb, ${tileColor(props.inst.name)} 72%, #000))`);
</script>

<template>
  <div class="ii" :class="{ img: !!src }" :style="{ width: size + 'px', height: size + 'px', borderRadius: (radius ?? Math.round(size / 5)) + 'px', fontSize: Math.round(size / 2) + 'px', background: src ? undefined : bg }">
    <img v-if="src" :src="src" alt="" draggable="false" />
    <template v-else>{{ (inst.name[0] ?? "?").toUpperCase() }}</template>
  </div>
</template>

<style scoped>
.ii { display: grid; place-items: center; color: var(--on-accent); flex: none; overflow: hidden; }
.ii.img { background: var(--card-hover); }
.ii img { width: 100%; height: 100%; object-fit: cover; image-rendering: pixelated; }
</style>
