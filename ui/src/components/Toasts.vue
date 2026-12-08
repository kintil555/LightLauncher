<script setup lang="ts">
// Download notifications in the corner, like the Modrinth App: a card per download with live progress, a green
// "complete" card that fades after a few seconds, and a red card with the error that stays until dismissed.
import { computed, onUnmounted, reactive, ref, watch } from "vue";
import { app, setOverlay } from "../app";
import { fmtBytes } from "../lib/format";
import { dl, dlFailed, dlPct } from "../lib/downloadState";
import type { Download } from "../api";
import Icon from "./Icon.vue";

const DONE_MS = 5000;
const MAX = 4;
const known = new Set<number>(); // downloads already announced (or present at startup)
const shown = reactive<Record<number, number>>({}); // id -> time it finished (0 while running / failed)
const hidden = ref<Set<number>>(new Set());
const timers = new Map<number, ReturnType<typeof setTimeout>>();
let primed = false;

function hide(id: number) {
  hidden.value = new Set(hidden.value).add(id);
  const t = timers.get(id);
  if (t) clearTimeout(t);
  timers.delete(id);
}

watch(() => dl.list, (list) => {
  for (const d of list) {
    if (!known.has(d.id)) {
      known.add(d.id);
      if (primed && d.status === "running") shown[d.id] = 0;
      else if (primed) shown[d.id] = Date.now(); // finished before the first poll saw it
    }
    if (d.id in shown && d.status === "done" && !timers.has(d.id)) {
      shown[d.id] = Date.now();
      timers.set(d.id, setTimeout(() => hide(d.id), DONE_MS));
    }
  }
  // "Clear finished" in the downloads popup removes entries: drop their toasts too
  const alive = new Set(list.map((d) => d.id));
  for (const id of Object.keys(shown).map(Number)) if (!alive.has(id)) { delete shown[id]; hide(id); }
  primed = true;
}, { deep: true, immediate: true });

const cards = computed<Download[]>(() =>
  dl.list.filter((d) => d.id in shown && !hidden.value.has(d.id)).slice(-MAX).reverse());
watch(() => cards.value.length > 0, (v) => setOverlay("toasts", v), { immediate: true });
onUnmounted(() => { setOverlay("toasts", false); timers.forEach(clearTimeout); });

const lifted = computed(() => app.update.state !== "idle");
const sub = (d: Download) => d.count ? `${d.done} / ${d.total} files` : `${fmtBytes(d.done)} / ${fmtBytes(d.total)}`;
</script>

<template>
  <Teleport to="body">
    <TransitionGroup v-if="cards.length" name="toast" tag="div" class="stack" :class="{ lifted }" role="status" aria-live="polite">
      <article v-for="d in cards" :key="d.id" class="toast" :class="dlFailed(d) ? 'bad' : d.status === 'done' ? 'good' : 'busy'">
        <div class="head">
          <i v-if="d.status === 'running'" class="spin" />
          <Icon v-else :n="dlFailed(d) ? 'close' : 'download'" :size="16" />
          <strong>{{ dlFailed(d) ? "Download failed" : d.status === "done" ? "Download complete" : "Downloading" }}</strong>
          <button v-if="d.status !== 'running'" class="x" title="Dismiss" aria-label="Dismiss" @click="hide(d.id)"><Icon n="close" :size="14" /></button>
        </div>
        <div class="label" :title="d.label">{{ d.label }}</div>
        <template v-if="d.status === 'running'">
          <div class="progress"><i :style="{ width: dlPct(d) + '%' }" /></div>
          <span class="muted s">{{ sub(d) }}</span>
        </template>
        <span v-else-if="dlFailed(d)" class="err s">{{ dlFailed(d) }}</span>
      </article>
    </TransitionGroup>
  </Teleport>
</template>

<style scoped>
.stack { position: fixed; right: 18px; bottom: 24px; z-index: 39; width: 320px; display: grid; gap: 10px; pointer-events: none; }
.stack.lifted { bottom: 236px; }
.toast { pointer-events: auto; display: grid; gap: 6px; padding: 12px 14px; background: var(--popup); border: 1px solid var(--card-hover); border-left: 3px solid var(--accent); border-radius: 14px; box-shadow: 0 12px 32px rgba(0, 0, 0, .45); }
.toast.good { border-left-color: #1bd96a; }
.toast.bad { border-left-color: var(--danger); }
.head { display: flex; align-items: center; gap: 8px; }
.head strong { flex: 1; font-size: 14px; }
.toast.good .head { color: #1bd96a; }
.toast.bad .head { color: var(--danger); }
.x { display: grid; place-items: center; width: 22px; height: 22px; padding: 0; border: 0; border-radius: 6px; background: transparent; color: var(--muted); }
.x:hover { background: var(--card-hover); color: var(--text); }
.label { font-size: 13px; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
.s { font-size: 12px; overflow-wrap: anywhere; }
.toast-enter-active, .toast-leave-active { transition: transform .22s cubic-bezier(.2, .8, .2, 1), opacity .22s; }
.toast-enter-from, .toast-leave-to { opacity: 0; transform: translateX(30px); }
.toast-move { transition: transform .22s; }
</style>
