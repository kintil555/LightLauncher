<script setup lang="ts">
import { computed, onMounted, onUnmounted, ref } from "vue";
import { useRouter } from "vue-router";
import { app } from "../app";
import HeroHead from "../components/HeroHead.vue";
import Icon from "../components/Icon.vue";
import { loadSkins, skins } from "../lib/skins";

const router = useRouter();
const head = computed(() => (skins.saved.selected ? skins.textures[skins.saved.selected] || null : null));
const size = ref(300);
const fit = () => (size.value = Math.max(180, Math.min(360, window.innerHeight - 60 - 66 - 170)));
onMounted(() => { fit(); window.addEventListener("resize", fit); });
onUnmounted(() => window.removeEventListener("resize", fit));

void loadSkins().catch((e) => (skins.error = String(e)));
</script>

<template>
  <div class="home">
    <div class="tag">{{ app.acc.account?.name ?? "Guest" }}</div>
    <HeroHead :src="head" :size="size" @click="router.push('/skins')" />
    <div class="muted hint">Click the head to customize your skin</div>
    <button class="btn" @click="router.push('/skins')"><Icon n="shirt" :size="16" />Skins</button>
    <div v-if="skins.error" class="err hint">{{ skins.error }}</div>
  </div>
</template>

<style scoped>
.home { display: flex; flex-direction: column; align-items: center; justify-content: center; gap: 8px; min-height: calc(100vh - 60px - 140px); }
.tag { background: rgba(0, 0, 0, .75); border-radius: 8px; padding: 7px 16px; font-size: 22px; }
.hint { font-size: 13px; }
</style>
