<script setup lang="ts">
import { computed, ref, watch } from "vue";
import { useRoute } from "vue-router";
import Description from "../components/Description.vue";
import { openUrl, projectInfo, type ProjectInfo } from "../api";

const route = useRoute();
const id = computed(() => String(route.params.id));
const title = computed(() => String(route.query.title ?? ""));
const info = ref<ProjectInfo | null>(null);
const error = ref("");

watch(id, async () => {
  info.value = null;
  error.value = "";
  try {
    info.value = await projectInfo(id.value);
  } catch (e) {
    error.value = String(e);
  }
}, { immediate: true });
</script>

<template>
  <div>
    <h2 v-if="title">{{ title }}</h2>
    <p v-if="error" class="err">{{ error }}</p>
    <p v-else-if="!info" class="muted">Loading…</p>
    <template v-else>
      <p class="muted">{{ info.categories.join(" · ") }} — {{ info.game_versions.slice(-3).join(", ") }} — {{ info.followers }} followers</p>
      <div class="row links">
        <button v-for="l in info.links" :key="l[1]" class="btn" @click="openUrl(l[1])">{{ l[0] }}</button>
      </div>
      <div class="card"><Description :source="info.body" /></div>
    </template>
  </div>
</template>

<style scoped>
.links { flex-wrap: wrap; margin-bottom: 12px; }
</style>
