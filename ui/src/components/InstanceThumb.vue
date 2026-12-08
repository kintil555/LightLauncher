<script setup lang="ts">
// Card thumbnail: cubiomes biome map of the last played world, player marker and coordinates (egui `Thumbs`).
import { nextTick, onMounted, onUnmounted, ref } from "vue";
import { instanceThumb, type Thumb } from "../api";
import Icon from "./Icon.vue";
import { isIdle, onIdle } from "../lib/activity";
let offIdle: (() => void) | undefined;

const props = defineProps<{ id: string }>();
const canvas = ref<HTMLCanvasElement>();
const thumb = ref<Thumb | null>(null);
const loading = ref(true);
let timer: number | undefined;
let alive = true;
let stamp: number | null = null;

function draw(t: Thumb) {
  const g = canvas.value?.getContext("2d");
  if (!g) return;
  const raw = atob(t.rgb);
  const img = g.createImageData(t.width, t.height);
  for (let i = 0, j = 0; i < raw.length; i += 3, j += 4) {
    img.data[j] = raw.charCodeAt(i);
    img.data[j + 1] = raw.charCodeAt(i + 1);
    img.data[j + 2] = raw.charCodeAt(i + 2);
    img.data[j + 3] = 255;
  }
  g.putImageData(img, 0, 0);
}

async function load() {
  if (!alive) return;
  if (isIdle()) { window.clearTimeout(timer); timer = window.setTimeout(load, 20_000); return; }
  try {
    const t = await instanceThumb(props.id);
    if (!alive) return;
    if (!t || t.stamp !== stamp) {
      stamp = t?.stamp ?? null;
      thumb.value = t;
      await nextTick();
      if (t?.rgb) draw(t);
    }
  } catch {
    thumb.value = null;
  }
  loading.value = false;
  if (alive) timer = window.setTimeout(load, 20_000);
}
onMounted(() => { void load(); offIdle = onIdle((i) => { if (!i && alive) { window.clearTimeout(timer); void load(); } }); });
onUnmounted(() => {
  offIdle?.();
  alive = false;
  window.clearTimeout(timer);
});
</script>

<template>
  <div class="thumb">
    <template v-if="thumb?.rgb">
      <canvas ref="canvas" :width="thumb.width" :height="thumb.height" />
      <div class="shade" />
      <i class="marker" />
      <span class="label">{{ thumb.label }}</span>
    </template>
    <span v-else class="muted none"><Icon n="map" :size="15" />{{ thumb ? thumb.label : loading ? "Loading map…" : "No world played yet" }}</span>
  </div>
</template>

<style scoped>
.thumb { position: relative; height: 118px; display: grid; place-items: center; overflow: hidden; background: rgba(0, 0, 0, .16); border-bottom: 1px solid var(--card-hover); font-size: 12.5px; }
canvas { position: absolute; inset: 0; width: 100%; height: 100%; object-fit: cover; image-rendering: pixelated; }
.shade { position: absolute; left: 0; right: 0; bottom: 0; height: 26px; background: linear-gradient(transparent, color-mix(in srgb, var(--card) 90%, transparent)); }
.marker { position: absolute; left: 50%; top: 50%; width: 12px; height: 12px; margin: -6px 0 0 -6px; border-radius: 50%; background: var(--accent); border: 2px solid #fff; box-shadow: 0 0 0 1px rgba(0, 0, 0, .6); }
.label { position: absolute; left: 8px; top: 8px; max-width: calc(100% - 16px); padding: 1px 6px; border-radius: 6px; background: rgba(0, 0, 0, .63); color: #fff; font-size: 11px; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
.none { display: flex; gap: 6px; align-items: center; padding: 0 12px; text-align: center; }
</style>
