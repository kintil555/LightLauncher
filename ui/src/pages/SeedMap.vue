<script setup lang="ts">
import { ref } from "vue";

// A plain <iframe> replaces the whole child-WebView machinery of the egui app (src/player.rs).
// NOTE: cross-origin, so the page cannot fill WKD's seed form from here. wkd.gg's `s=` token format is not
// reverse-engineered yet (see MIGRATION.md); until then the user types the seed inside the embedded page.
const src = ref("https://wkd.gg/minecraft/world-explorer/?latest=release");
</script>

<template>
  <iframe class="map" :src="src" allow="fullscreen" referrerpolicy="strict-origin-when-cross-origin" />
</template>

<style scoped>
.map { width: 100%; height: calc(100vh - 150px); border: 0; border-radius: var(--radius); background: #000; }
</style>
