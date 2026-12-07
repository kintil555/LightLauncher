<script setup lang="ts">
import { computed } from "vue";
import { useRoute, useRouter } from "vue-router";
import Downloads from "./components/Downloads.vue";

const route = useRoute();
const router = useRouter();
const dock = [
  { to: "/", label: "Home", icon: "⌂" },
  { to: "/discover", label: "Discover", icon: "✦" },
  { to: "/instances", label: "Instances", icon: "▣" },
  { to: "/seedmap", label: "Seed Map", icon: "🗺" },
  { to: "/settings", label: "Settings", icon: "⚙" },
];
const title = computed(() => String(route.meta.title ?? ""));
</script>

<template>
  <div class="shell">
    <header class="top">
      <button class="btn" :disabled="route.path === '/'" @click="router.back()">‹ Back</button>
      <span class="crumb">{{ title }}</span>
    </header>
    <Downloads />
    <main class="page"><router-view /></main>
    <nav class="dock">
      <router-link v-for="d in dock" :key="d.to" :to="d.to" class="dock-btn" :class="{ on: d.to === '/' ? route.path === '/' : route.path.startsWith(d.to) }" :title="d.label">
        <span>{{ d.icon }}</span>
      </router-link>
    </nav>
  </div>
</template>

<style scoped>
.shell { display: grid; grid-template-rows: auto 1fr; height: 100%; }
.top { display: flex; gap: 12px; align-items: center; padding: 10px 16px; }
.crumb { font-weight: 600; }
.page { overflow: auto; padding: 0 16px 90px; }
.dock { position: fixed; left: 50%; bottom: 14px; transform: translateX(-50%); display: flex; gap: 8px; padding: 8px 12px; background: var(--panel); border-radius: 18px; }
.dock-btn { width: 44px; height: 44px; display: grid; place-items: center; border-radius: 12px; text-decoration: none; color: var(--text); font-size: 20px; transition: transform .12s, box-shadow .12s, background .12s; }
.dock-btn:hover { transform: scale(1.1); box-shadow: 0 0 14px color-mix(in srgb, var(--accent) 45%, transparent); }
.dock-btn.on { background: var(--card-hover); color: var(--accent); }
</style>
