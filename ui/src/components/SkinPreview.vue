<script setup lang="ts">
// Large 3D player: spins slowly, drag to rotate (egui `draw_player` preview).
import { SkinViewer } from "skinview3d";
import { onMounted, onUnmounted, ref, watch } from "vue";
import { isIdle, onIdle } from "../lib/activity";
let offIdle: (() => void) | undefined;

const props = defineProps<{ skin: string | null; slim: boolean; cape: string | null; empty: string }>();
const box = ref<HTMLElement>();
const canvas = ref<HTMLCanvasElement>();
let viewer: SkinViewer | null = null;
let ro: ResizeObserver | undefined;
let raf = 0, last = 0, yaw = 0.6, dragX: number | null = null, version = 0;

async function show() {
  const mine = ++version;
  if (!viewer || !props.skin) return;
  await viewer.loadSkin(props.skin, { model: props.slim ? "slim" : "default" });
  if (mine !== version || viewer.disposed) return;
  if (props.cape) await viewer.loadCape(props.cape);
  else viewer.resetCape();
}
function tick(t: number) {
  const dt = Math.min((t - last) / 1000 || 0, 0.1);
  last = t;
  if (dragX === null) yaw += dt * 0.5;
  viewer?.playerWrapper.rotation.set(0.18, yaw, 0);
  raf = isIdle() ? 0 : requestAnimationFrame(tick);
}
const down = (e: PointerEvent) => {
  dragX = e.clientX;
  (e.target as HTMLElement).setPointerCapture(e.pointerId);
};
const move = (e: PointerEvent) => {
  if (dragX === null) return;
  yaw += (e.clientX - dragX) * 0.012;
  dragX = e.clientX;
};
const up = () => (dragX = null);

onMounted(() => {
  viewer = new SkinViewer({ canvas: canvas.value!, width: 10, height: 10, zoom: 0.85 });
  viewer.controls.enabled = false;
  ro = new ResizeObserver(() => {
    const r = box.value?.getBoundingClientRect();
    if (r && r.width > 0 && r.height > 0) viewer?.setSize(r.width, r.height);
  });
  ro.observe(box.value!);
  raf = requestAnimationFrame(tick);
  offIdle = onIdle((i) => { if (!i && !raf) { last = 0; raf = requestAnimationFrame(tick); } });
  void show();
});
onUnmounted(() => {
  offIdle?.();
  cancelAnimationFrame(raf);
  ro?.disconnect();
  viewer?.dispose();
});
watch(() => [props.skin, props.slim, props.cape], () => void show());
</script>

<template>
  <div ref="box" class="box" @pointerdown="down" @pointermove="move" @pointerup="up" @pointercancel="up">
    <canvas v-show="skin" ref="canvas" />
    <span v-if="!skin" class="muted">{{ empty }}</span>
  </div>
</template>

<style scoped>
.box { position: relative; display: grid; place-items: center; overflow: hidden; border-radius: 16px; border: 1px solid var(--card-hover); background: linear-gradient(135deg, rgb(34 48 66), rgb(15 20 27)); cursor: grab; touch-action: none; }
.box:active { cursor: grabbing; }
canvas { position: absolute; inset: 0; }
</style>
