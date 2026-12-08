<script setup lang="ts">
// Monochrome line icons (currentColor): replaces the emoji so every glyph follows the text colour like in egui.
defineProps<{ n: string; size?: number; sw?: number }>();
const P: Record<string, string> = {
  home: "M3 11l9-8 9 8M5 10v10h5v-6h4v6h5V10",
  search: "M11 18a7 7 0 100-14 7 7 0 000 14zM21 21l-4.3-4.3",
  cube: "M12 2l9 5v10l-9 5-9-5V7zM3 7l9 5 9-5M12 12v10",
  map: "M9 4L3 6v14l6-2 6 2 6-2V4l-6 2zM9 4v14M15 6v14",
  gear: "M12 15a3 3 0 100-6 3 3 0 000 6zM19.4 15a1.7 1.7 0 00.3 1.8l.1.1a2 2 0 11-2.8 2.8l-.1-.1a1.7 1.7 0 00-1.8-.3 1.7 1.7 0 00-1 1.5V21a2 2 0 11-4 0v-.1a1.7 1.7 0 00-1.1-1.5 1.7 1.7 0 00-1.8.3l-.1.1a2 2 0 11-2.8-2.8l.1-.1a1.7 1.7 0 00.3-1.8 1.7 1.7 0 00-1.5-1H3a2 2 0 110-4h.1a1.7 1.7 0 001.5-1.1 1.7 1.7 0 00-.3-1.8l-.1-.1a2 2 0 112.8-2.8l.1.1a1.7 1.7 0 001.8.3H9a1.7 1.7 0 001-1.5V3a2 2 0 114 0v.1a1.7 1.7 0 001 1.5 1.7 1.7 0 001.8-.3l.1-.1a2 2 0 112.8 2.8l-.1.1a1.7 1.7 0 00-.3 1.8V9a1.7 1.7 0 001.5 1H21a2 2 0 110 4h-.1a1.7 1.7 0 00-1.5 1z",
  download: "M4 15v5h16v-5M12 3v12M7 10l5 5 5-5",
  upload: "M4 15v5h16v-5M12 15V3M7 8l5-5 5 5",
  back: "M15 5l-7 7 7 7",
  fwd: "M9 5l7 7-7 7",
  user: "M12 12a4 4 0 100-8 4 4 0 000 8zM4 21a8 8 0 0116 0",
  min: "M5 12h14",
  max: "M6 5h12a1 1 0 011 1v12a1 1 0 01-1 1H6a1 1 0 01-1-1V6a1 1 0 011-1z",
  restore: "M6 8h9a1 1 0 011 1v9a1 1 0 01-1 1H6a1 1 0 01-1-1V9a1 1 0 011-1zM8 8V6a1 1 0 011-1h9a1 1 0 011 1v9a1 1 0 01-1 1h-2",
  close: "M6 6l12 12M18 6L6 18",
  check: "M5 12l5 5 9-10",
  trash: "M4 7h16M9 7V4h6v3M6 7l1 13h10l1-13M10 11v6M14 11v6",
  chev: "M6 9l6 6 6-6",
  shirt: "M8 3L3 6l2 4 3-1v12h8V9l3 1 2-4-5-3a4 4 0 01-8 0z",
  folder: "M3 6h6l2 2h10v11H3z",
  plus: "M12 5v14M5 12h14",
  copy: "M9 9h11v11H9zM5 15V5h10",
  edit: "M4 20h4L19 9l-4-4L4 16zM13.5 6.5l4 4",
  palette: "M12 3a9 9 0 100 18c1.2 0 2-.8 2-1.9 0-1.3-1-1.5-1-2.6 0-.8.7-1.5 1.6-1.5H17a4 4 0 004-4c0-4.4-4-8-9-8zM7.5 12h.01M10 7.5h.01M15 7.5h.01",
  coffee: "M4 9h13v6a5 5 0 01-5 5H9a5 5 0 01-5-5zM17 10h1a3 3 0 010 6h-1.5M8 3v3M12 3v3",
  chart: "M4 20h16M7 16v-5M12 16V5M17 16V9",
};
const FILL = new Set(["play", "stop"]);
</script>

<template>
  <svg class="ico" :width="size ?? 18" :height="size ?? 18" viewBox="0 0 24 24" aria-hidden="true"
    :fill="FILL.has(n) ? 'currentColor' : 'none'" stroke="currentColor" :stroke-width="sw ?? 2" stroke-linecap="round" stroke-linejoin="round">
    <path v-if="n === 'play'" d="M7 4.5v15l13-7.5z" />
    <rect v-else-if="n === 'stop'" x="6" y="6" width="12" height="12" rx="2" />
    <path v-else :d="P[n]" />
  </svg>
</template>

<style>
.ico { flex: none; display: inline-block; vertical-align: -3px; }
</style>
