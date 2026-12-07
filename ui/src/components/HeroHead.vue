<script setup lang="ts">
import Icon from "./Icon.vue";
import { onMounted, onUnmounted, ref, watch } from "vue";

const props = defineProps<{ src: string | null; size: number }>();
const emit = defineEmits<{ (e: "click"): void }>();

type Face = { key: string; base: [number, number]; hat: [number, number]; css: string };
const FACES: Face[] = [
  { key: "front", base: [8, 8], hat: [40, 8], css: "translateZ(var(--h))" },
  { key: "back", base: [24, 8], hat: [56, 8], css: "rotateY(180deg) translateZ(var(--h))" },
  { key: "l", base: [0, 8], hat: [32, 8], css: "rotateY(-90deg) translateZ(var(--h))" },
  { key: "r", base: [16, 8], hat: [48, 8], css: "rotateY(90deg) translateZ(var(--h))" },
  { key: "top", base: [8, 0], hat: [40, 0], css: "rotateX(90deg) translateZ(var(--h))" },
  { key: "bottom", base: [16, 0], hat: [48, 0], css: "rotateX(-90deg) translateZ(var(--h))" },
];
const canvases = ref<Record<string, HTMLCanvasElement | null>>({});
const cube = ref<HTMLElement>();
const hover = ref(false);
let yaw = 0.45, pitch = 0.12, ty = 0.45, tp = 0.12, raf = 0, last = 0;
let mx = NaN, my = NaN;

function draw() {
  if (!props.src) return;
  const img = new Image();
  img.onload = () => {
    for (const f of FACES) {
      const c = canvases.value[f.key];
      const g = c?.getContext("2d");
      if (!c || !g) continue;
      g.clearRect(0, 0, 8, 8);
      g.imageSmoothingEnabled = false;
      g.drawImage(img, f.base[0], f.base[1], 8, 8, 0, 0, 8, 8);
      g.drawImage(img, f.hat[0], f.hat[1], 8, 8, 0, 0, 8, 8);
    }
  };
  img.src = props.src;
}

function onMove(e: MouseEvent) { mx = e.clientX; my = e.clientY; }
function tick(t: number) {
  const dt = Math.min((t - last) / 1000 || 0.016, 0.1);
  last = t;
  const el = cube.value?.parentElement;
  if (el && !Number.isNaN(mx)) {
    const r = el.getBoundingClientRect();
    const dx = mx - (r.left + r.width / 2), dy = my - (r.top + r.height / 2);
    ty = 0.45 + Math.max(-1, Math.min(1, dx / 400)) * 0.9; // look at the pointer, like the egui hero head
    tp = 0.12 + Math.max(-1, Math.min(1, dy / 300)) * 0.55;
  }
  const k = 1 - Math.exp(-14 * dt);
  yaw += (ty - yaw) * k;
  pitch += (tp - pitch) * k;
  if (cube.value) cube.value.style.transform = `rotateX(${-pitch}rad) rotateY(${yaw}rad)`;
  raf = requestAnimationFrame(tick);
}
onMounted(() => { draw(); window.addEventListener("mousemove", onMove); raf = requestAnimationFrame(tick); });
onUnmounted(() => { window.removeEventListener("mousemove", onMove); cancelAnimationFrame(raf); });
watch(() => props.src, draw);
</script>

<template>
  <div class="hero" :class="{ hov: hover }" :style="{ width: size + 'px', height: size + 'px', '--h': size * 0.3 + 'px', '--s': size * 0.6 + 'px' }"
    @mouseenter="hover = true" @mouseleave="hover = false" @click="emit('click')">
    <div v-if="src" ref="cube" class="cube">
      <canvas v-for="f in FACES" :key="f.key" :ref="(el) => (canvases[f.key] = el as HTMLCanvasElement)" width="8" height="8" class="face" :style="{ transform: f.css }" />
    </div>
    <div v-else class="empty" :style="{ fontSize: size * 0.27 + 'px' }">?</div>
    <span v-if="hover" class="tee"><Icon n="shirt" :size="size * 0.3" /></span>
  </div>
</template>

<style scoped>
.hero { position: relative; display: grid; place-items: center; perspective: 900px; cursor: pointer; transition: transform .15s; }
.hero.hov { transform: scale(1.06); }
.cube { width: var(--s); height: var(--s); position: relative; transform-style: preserve-3d; transition: filter .15s; }
.hov .cube { filter: brightness(.5); }
.face { position: absolute; inset: 0; width: 100%; height: 100%; image-rendering: pixelated; backface-visibility: hidden; }
.empty { width: 72%; height: 72%; display: grid; place-items: center; border-radius: 22px; background: var(--card); color: var(--muted); }
.tee { position: absolute; inset: 0; display: grid; place-items: center; pointer-events: none; }
</style>
