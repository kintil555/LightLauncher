<script setup lang="ts">
import { onMounted, onUnmounted, ref } from "vue";
import { useRouter } from "vue-router";
import { skinsList, skinTexture } from "../api";
import { app } from "../app";
import HeroHead from "../components/HeroHead.vue";

const router = useRouter();
const head = ref<string | null>(null);
const size = ref(300);
const fit = () => (size.value = Math.max(200, Math.min(360, window.innerHeight - 60 - 66 - 130)));
onMounted(() => { fit(); window.addEventListener("resize", fit); });
onUnmounted(() => window.removeEventListener("resize", fit));

void (async () => {
  try {
    const s = await skinsList();
    if (s.selected) head.value = await skinTexture(s.selected);
  } catch {
    head.value = null;
  }
})();
</script>

<template>
  <div class="home">
    <div class="tag">{{ app.acc.account?.name ?? "Guest" }}</div>
    <HeroHead :src="head" :size="size" @click="router.push('/skins')" />
    <div class="muted hint">Click the head to customize your skin</div>
  </div>
</template>

<style scoped>
.home { display: flex; flex-direction: column; align-items: center; justify-content: center; gap: 8px; min-height: calc(100vh - 60px - 140px); }
.tag { background: rgba(0, 0, 0, .75); border-radius: 8px; padding: 7px 16px; font-size: 22px; }
.hint { font-size: 13px; }
</style>
