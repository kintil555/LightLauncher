<script setup lang="ts">
import { ref } from "vue";
import { searchProjects, type Hit } from "../api";

const q = ref("");
const hits = ref<Hit[]>([]);
const busy = ref(false);
const error = ref("");

async function run() {
  busy.value = true;
  error.value = "";
  try {
    hits.value = await searchProjects(q.value, "mod", null, []);
  } catch (e) {
    error.value = String(e);
  } finally {
    busy.value = false;
  }
}
</script>

<template>
  <div>
    <form class="row" @submit.prevent="run">
      <input v-model="q" class="inp" placeholder="Search Modrinth…" />
      <button class="btn" type="submit" :disabled="busy">Search</button>
    </form>
    <p v-if="error" style="color: var(--danger)">{{ error }}</p>
    <div class="list">
      <article v-for="h in hits" :key="h.id" class="card hit">
        <img v-if="h.icon" :src="h.icon" width="56" height="56" loading="lazy" />
        <div>
          <strong>{{ h.title }}</strong> <span class="muted">by {{ h.author }}</span>
          <div class="muted">{{ h.desc }}</div>
        </div>
      </article>
    </div>
    <!-- TODO(migration): tabs (mod / modpack / resource pack / shader), instance version+loader filter, project page, install -->
  </div>
</template>

<style scoped>
.row { display: flex; gap: 8px; margin-bottom: 12px; }
.inp { flex: 1; background: var(--card); color: var(--text); border: 0; border-radius: 10px; padding: 8px 12px; }
.list { display: grid; gap: 8px; }
.hit { display: flex; gap: 12px; align-items: center; }
.hit img { border-radius: 10px; object-fit: cover; }
</style>
