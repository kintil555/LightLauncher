<script setup lang="ts">
import { onMounted, ref, watch } from "vue";

const props = defineProps<{ src: string | null; size?: number }>();
const canvas = ref<HTMLCanvasElement>();

function draw() {
  const c = canvas.value;
  if (!c) return;
  const g = c.getContext("2d");
  if (!g) return;
  g.clearRect(0, 0, c.width, c.height);
  if (!props.src) return;
  const img = new Image();
  img.onload = () => {
    g.imageSmoothingEnabled = false;
    g.drawImage(img, 8, 8, 8, 8, 0, 0, c.width, c.height); // face
    g.drawImage(img, 40, 8, 8, 8, 0, 0, c.width, c.height); // hat layer
  };
  img.src = props.src;
}
onMounted(draw);
watch(() => props.src, draw);
</script>

<template><canvas ref="canvas" :width="size ?? 64" :height="size ?? 64" style="image-rendering: pixelated; border-radius: 10px" /></template>
