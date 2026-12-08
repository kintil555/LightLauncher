<script setup lang="ts">
// Port of `skinview::draw_head` + `hero_head`: orthographic 3D head with a real hat layer that follows the pointer.
// Never put `filter`, `opacity` or `overflow` on `.cube` / `.layer`: they force `transform-style: flat` and squash the head.
import { onMounted, onUnmounted, ref, watch } from "vue";
import { isIdle, onIdle } from "../lib/activity";
let offIdle: (() => void) | undefined;
import Icon from "./Icon.vue";

const props = defineProps<{ src: string | null; size: number }>();
const emit = defineEmits<{ (e: "click"): void }>();

// u/v on the base layer (the hat is 32px to the right); light = egui shading of that face
const FACES = [
  { key: "front", uv: [8, 8], css: "translateZ(var(--h))", light: 0.91 },
  { key: "back", uv: [24, 8], css: "rotateY(180deg) translateZ(var(--h))", light: 0.62 },
  { key: "left", uv: [0, 8], css: "rotateY(-90deg) translateZ(var(--h))", light: 0.68 },
  { key: "right", uv: [16, 8], css: "rotateY(90deg) translateZ(var(--h))", light: 0.75 },
  { key: "top", uv: [8, 0], css: "rotateX(90deg) translateZ(var(--h))", light: 0.83 },
  { key: "bottom", uv: [16, 0], css: "rotateX(-90deg) translateZ(var(--h))", light: 0.62 },
] as const;
const LAYERS = [0, 1] as const;
const canvases: Record<string, HTMLCanvasElement | null> = {};
const cube = ref<HTMLElement>();
const root = ref<HTMLElement>();
let yaw = 0, pitch = 0, raf = 0, last = 0;
let mouse: [number, number] | null = null;

function draw() {
  if (!props.src) return;
  const img = new Image();
  img.onload = () => {
    for (const layer of LAYERS) {
      for (const f of FACES) {
        const g = canvases[`${layer}-${f.key}`]?.getContext("2d");
        if (!g) continue;
        g.clearRect(0, 0, 8, 8);
        g.imageSmoothingEnabled = false;
        // Minecraft maps the bottom face with v=8 against the front (ModelBox quad 3); rotateX(-90deg) puts
        // canvas v=8 at the back, so that face is drawn mirrored vertically.
        g.save();
        if (f.key === "bottom") {
          g.translate(0, 8);
          g.scale(1, -1);
        }
        g.drawImage(img, f.uv[0] + layer * 32, f.uv[1], 8, 8, 0, 0, 8, 8);
        g.restore();
      }
    }
  };
  img.src = props.src;
}

const clamp = (v: number) => Math.max(-1, Math.min(1, v));
function onMove(e: MouseEvent) { mouse = [e.clientX, e.clientY]; }
function onLeave() { mouse = null; }
function tick(t: number) {
  const dt = Math.min((t - last) / 1000 || 0.016, 0.1);
  last = t;
  let ty = 0, tp = 0;
  const el = root.value;
  if (el && mouse) {
    const r = el.getBoundingClientRect();
    ty = clamp((mouse[0] - (r.left + r.width / 2)) / 400) * 0.9;
    tp = clamp((mouse[1] - (r.top + r.height / 2)) / 300) * 0.55;
  }
  const k = 1 - Math.exp(-14 * dt);
  yaw += (ty - yaw) * k;
  pitch += (tp - pitch) * k;
  if (cube.value) cube.value.style.transform = `rotateX(${-pitch}rad) rotateY(${yaw}rad)`;
  raf = isIdle() ? 0 : requestAnimationFrame(tick);
}
onMounted(() => {
  draw();
  window.addEventListener("mousemove", onMove);
  document.addEventListener("mouseleave", onLeave);
  raf = requestAnimationFrame(tick);
  offIdle = onIdle((i) => { if (!i && !raf) { last = 0; raf = requestAnimationFrame(tick); } });
});
onUnmounted(() => {
  offIdle?.();
  window.removeEventListener("mousemove", onMove);
  document.removeEventListener("mouseleave", onLeave);
  cancelAnimationFrame(raf);
});
watch(() => props.src, draw, { flush: "post" });
</script>

<template>
  <div ref="root" class="hero" :style="{ width: size + 'px', height: size + 'px', '--s': size * 0.64 + 'px' }" @click="emit('click')">
    <div v-if="src" ref="cube" class="cube">
      <div v-for="layer in LAYERS" :key="layer" class="layer" :class="{ hat: layer === 1 }">
        <canvas v-for="f in FACES" :key="f.key" :ref="(el) => (canvases[`${layer}-${f.key}`] = el as HTMLCanvasElement | null)"
          width="8" height="8" class="face" :style="{ transform: f.css, '--light': f.light }" />
      </div>
    </div>
    <div v-else class="empty" :style="{ fontSize: size * 0.27 + 'px' }">?</div>
    <span class="tee"><Icon n="shirt" :size="size * 0.3" /></span>
  </div>
</template>

<style scoped>
.hero { position: relative; display: grid; place-items: center; cursor: pointer; transition: transform .15s; }
.hero:hover { transform: scale(1.06); }
.cube { position: relative; width: var(--s); height: var(--s); transform-style: preserve-3d; }
.layer { position: absolute; inset: 0; transform-style: preserve-3d; --w: var(--s); --h: calc(var(--s) / 2); }
.layer.hat { --w: calc(var(--s) * 1.125); --h: calc(var(--s) * 0.5625); }
.face { position: absolute; width: var(--w); height: var(--w); left: calc((var(--s) - var(--w)) / 2); top: calc((var(--s) - var(--w)) / 2); image-rendering: pixelated; backface-visibility: hidden; filter: brightness(var(--light)); transition: filter .15s; }
/* the hat layer is two-sided in Minecraft (inside of hoods/brims shows through the gaps) */
.layer.hat .face { backface-visibility: visible; }
.hero:hover .face { filter: brightness(calc(var(--light) * .3)); }
.empty { width: 72%; height: 72%; display: grid; place-items: center; border-radius: 22px; background: var(--card); color: var(--muted); }
.tee { position: absolute; inset: 0; display: grid; place-items: center; pointer-events: none; color: #fff; opacity: 0; transform: translateZ(var(--s)); transition: opacity .15s; }
.hero:hover .tee { opacity: 1; }
</style>
