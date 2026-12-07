<script setup lang="ts">
import { useId } from "vue";
// Miniature window with the chosen dock layout (port of `mini_dock` / `pref_card` from the egui settings).
defineProps<{ variant: 0 | 1; glass?: boolean }>();
const uid = useId();

const W = 300, H = 110;
const IDLE = "#34363c", GREY = "#c8c8c8";

interface Blk { x: number; y: number; w: number; h: number; fill: string; kind?: "sel" | "play" | "nav" }

// floating capsule (variant 0): selector, play, then nav buttons, centred, 15px above the bottom
const floating = (() => {
  const items: [number, number, "sel" | "play" | "nav" | "idle"][] = [[54, 14, "sel"], [14, 14, "play"], [24, 19, "nav"], [20, 15, "idle"], [20, 15, "idle"]];
  const total = items.reduce((a, i) => a + i[0], 0) + 4 * 4;
  let x = W / 2 - total / 2;
  const cy = H - 15;
  return items.map(([w, h, k]) => {
    const b = { x, y: cy - h / 2, w, h, k };
    x += w + 4;
    return b;
  });
})();

// full-width bar (variant 1)
const bar = { y: H - 24, h: 24 };
const cy = bar.y + bar.h / 2;
const barBlocks = (() => {
  const out: { x: number; w: number; h: number; k: string }[] = [];
  let x = 10;
  out.push({ x, w: 22, h: 10, k: "label" });
  x += 25;
  out.push({ x, w: 52, h: 11, k: "sel" });
  x += 57;
  out.push({ x, w: 30, h: 13, k: "play" });
  x += 38 + 8;
  out.push({ x, w: 22, h: 16, k: "idle" });
  x += 25;
  out.push({ x, w: 32, h: 16, k: "nav" });
  x += 35 + 6;
  out.push({ x, w: 22, h: 16, k: "idle" });
  return out;
})();
const sepAt = [10 + 25 + 57 + 38, 10 + 25 + 57 + 38 + 8 + 25 + 35 + 1];

</script>

<template>
  <svg :viewBox="`0 0 ${W} ${H}`" class="mini" aria-hidden="true">
    <defs>
      <linearGradient :id="uid" x1="0" y1="0" x2="1" y2="1"><stop offset="0" stop-color="#1c1846" /><stop offset="1" stop-color="#081834" /></linearGradient>
    </defs>
    <rect :width="W" :height="H" :fill="glass ? `url(#${uid})` : '#16181c'" />
    <g v-if="glass" opacity=".35">
      <circle cx="54" cy="28" r="60" fill="var(--accent)" /><circle cx="246" cy="16" r="52" fill="#965aff" /><circle cx="180" cy="100" r="64" fill="#2896ff" />
    </g>
    <!-- title bar -->
    <rect :width="W" height="13" :fill="glass ? 'rgba(255,255,255,.1)' : '#1d1f23'" />
    <rect x="5" y="3" width="7" height="7" rx="2" fill="var(--accent)" />
    <rect x="15" y="5" width="34" height="3" rx="1" fill="#c8c8c8" />
    <rect :x="W - 44" y="3.5" width="38" height="6" rx="3" fill="#34363c" />
    <!-- content rows -->
    <g v-for="i in 2" :key="i">
      <rect x="10" :y="20 + (i - 1) * 26" :width="W - 20" height="21" rx="5" :fill="glass ? 'rgba(255,255,255,.12)' : '#27292e'" />
      <rect x="15" :y="25 + (i - 1) * 26" width="11" height="11" rx="3" fill="#8a8a8a" />
      <rect x="31" :y="25 + (i - 1) * 26" width="40" height="3" rx="1" fill="var(--accent)" />
      <rect x="31" :y="31 + (i - 1) * 26" width="70" height="2.5" rx="1" fill="#969696" />
    </g>

    <template v-if="variant === 0">
      <g v-for="(b, i) in floating" :key="i">
        <rect :x="b.x" :y="b.y" :width="b.w" :height="b.h" rx="4" :fill="b.k === 'play' || b.k === 'nav' ? 'var(--accent)' : IDLE" />
        <template v-if="b.k === 'sel'">
          <rect :x="b.x + 4" :y="b.y + 4" width="18" height="1.5" fill="#bebebe" opacity=".5" />
          <rect :x="b.x + 4" :y="b.y + 8" width="30" height="2" fill="#bebebe" />
        </template>
        <polygon v-else-if="b.k === 'play'" :points="`${b.x + b.w / 2 - 2.5},${b.y + b.h / 2 - 3.5} ${b.x + b.w / 2 - 2.5},${b.y + b.h / 2 + 3.5} ${b.x + b.w / 2 + 3.5},${b.y + b.h / 2}`" fill="var(--on-accent)" />
        <template v-else>
          <circle :cx="b.x + b.w / 2" :cy="b.y + b.h / 2 - 2.5" r="3" :fill="b.k === 'nav' ? 'var(--on-accent)' : '#bebebe'" />
          <rect :x="b.x + b.w / 2 - b.w * 0.275" :y="b.y + b.h / 2 + 4.2" :width="b.w * 0.55" height="1.6" :fill="b.k === 'nav' ? 'var(--on-accent)' : '#bebebe'" opacity=".8" />
        </template>
      </g>
    </template>

    <template v-else>
      <rect x="0" :y="bar.y" :width="W" :height="bar.h" fill="#1d1f23" />
      <line x1="0" :y1="bar.y + 0.5" :x2="W" :y2="bar.y + 0.5" stroke="var(--accent)" stroke-width="1.5" />
      <g v-for="(b, i) in barBlocks" :key="i">
        <rect :x="b.x" :y="cy - b.h / 2" :width="b.w" :height="b.h" :rx="b.k === 'play' ? 3.5 : 3.5" :fill="b.k === 'play' || b.k === 'nav' ? 'var(--accent)' : b.k === 'idle' ? 'transparent' : IDLE" />
        <rect v-if="b.k === 'sel'" :x="b.x + 4" :y="cy - 1" width="26" height="2" :fill="GREY" />
        <rect v-else-if="b.k === 'play'" :x="b.x + b.w / 2 - 7" :y="cy - 1" width="14" height="2" fill="var(--on-accent)" />
        <template v-else-if="b.k === 'idle' || b.k === 'nav'">
          <circle :cx="b.x + b.w / 2" :cy="cy - 2.5" r="2.6" :fill="b.k === 'nav' ? 'var(--on-accent)' : GREY" />
          <rect :x="b.x + b.w * 0.2" :y="cy + 3.7" :width="b.w * 0.6" height="1.5" :fill="b.k === 'nav' ? 'var(--on-accent)' : GREY" />
        </template>
      </g>
      <line v-for="x in sepAt" :key="x" :x1="x" :y1="cy - 7" :x2="x" :y2="cy + 7" stroke="rgba(255,255,255,.2)" />
    </template>
  </svg>
</template>

<style scoped>
.mini { width: 100%; border-radius: 8px; display: block; }
</style>
