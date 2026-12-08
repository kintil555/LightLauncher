<script setup lang="ts">
// Flat 2D player face (base + hat layer) for small spots like the title bar.
import { onMounted, ref, watch } from "vue";

const props = defineProps<{ src: string | null; size: number }>();
const cv = ref<HTMLCanvasElement>();

function draw() {
  const g = cv.value?.getContext("2d");
  if (!g) return;
  g.clearRect(0, 0, 8, 8);
  if (!props.src) return;
  const img = new Image();
  img.onload = () => {
    g.imageSmoothingEnabled = false;
    g.clearRect(0, 0, 8, 8);
    g.drawImage(img, 8, 8, 8, 8, 0, 0, 8, 8);
    g.drawImage(img, 40, 8, 8, 8, 0, 0, 8, 8);
  };
  img.src = props.src;
}
onMounted(draw);
watch(() => props.src, draw);
</script>

<template>
  <canvas ref="cv" width="8" height="8" class="mini" :style="{ width: `${size}px`, height: `${size}px` }" />
</template>

<style scoped>
.mini { image-rendering: pixelated; border-radius: 4px; background: var(--card-hover); flex: none; }
</style>
