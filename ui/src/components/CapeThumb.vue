<script setup lang="ts">
// Outer face of a 64x32 cape texture.
import { onMounted, ref, watch } from "vue";
const props = defineProps<{ src: string }>();
const canvas = ref<HTMLCanvasElement>();
function draw() {
  const img = new Image();
  img.onload = () => {
    const g = canvas.value?.getContext("2d");
    if (!g) return;
    const k = img.width / 64;
    g.imageSmoothingEnabled = false;
    g.clearRect(0, 0, 10, 16);
    g.drawImage(img, k, k, 10 * k, 16 * k, 0, 0, 10, 16);
  };
  img.src = props.src;
}
onMounted(draw);
watch(() => props.src, draw);
</script>

<template><canvas ref="canvas" width="10" height="16" style="width: 46px; height: 70px; image-rendering: pixelated" /></template>
