<script setup lang="ts">
import { computed, onMounted, onUnmounted, ref, watch } from "vue";
import Icon from "./Icon.vue";

/** Full-size gallery viewer: arrows / ← → / Esc, filmstrip, wheel-free zoom toggle by click. */
const props = defineProps<{ items: { url: string; title: string; desc: string }[]; start: number }>();
const emit = defineEmits<{ close: [] }>();
const i = ref(props.start);
const zoom = ref(false);
const loaded = ref(false);
const n = computed(() => props.items.length);
const cur = computed(() => props.items[i.value]);
const go = (d: number) => { i.value = (i.value + d + n.value) % n.value; };
const key = (e: KeyboardEvent) => {
  if (e.key === "Escape") emit("close");
  else if (e.key === "ArrowRight") go(1);
  else if (e.key === "ArrowLeft") go(-1);
};
watch(i, () => { zoom.value = false; loaded.value = false; });
onMounted(() => { window.addEventListener("keydown", key); document.body.style.overflow = "hidden"; });
onUnmounted(() => { window.removeEventListener("keydown", key); document.body.style.overflow = ""; });
</script>

<template>
  <Teleport to="body">
    <div class="lb" @mousedown.self="emit('close')">
      <button class="x" title="Close (Esc)" @click="emit('close')"><Icon n="close" :size="18" /></button>
      <button v-if="n > 1" class="nav l" title="Previous (←)" @click="go(-1)"><Icon n="back" :size="22" /></button>
      <button v-if="n > 1" class="nav r" title="Next (→)" @click="go(1)"><Icon n="fwd" :size="22" /></button>
      <figure class="stage" @mousedown.self="emit('close')">
        <div class="frame" :class="{ zoom }">
          <i v-if="!loaded" class="spin" />
          <img :key="cur.url" :src="cur.url" alt="" :class="{ ready: loaded }" @load="loaded = true" @click="zoom = !zoom" />
        </div>
        <figcaption v-if="cur.title || cur.desc" class="cap">
          <strong v-if="cur.title">{{ cur.title }}</strong>
          <span v-if="cur.desc" class="muted">{{ cur.desc }}</span>
        </figcaption>
      </figure>
      <div v-if="n > 1" class="strip">
        <button v-for="(g, k) in items" :key="g.url" :class="{ on: k === i }" @click="i = k"><img :src="g.url" alt="" loading="lazy" /></button>
        <span class="count">{{ i + 1 }} / {{ n }}</span>
      </div>
    </div>
  </Teleport>
</template>

<style scoped>
.lb { position: fixed; inset: 0; z-index: 80; display: grid; grid-template-rows: minmax(0, 1fr) auto; padding: 18px 70px 14px; background: rgba(6, 8, 18, .8); backdrop-filter: blur(14px) saturate(1.2); animation: in .16s ease-out; }
@keyframes in { from { opacity: 0; } }
.x { position: absolute; top: 14px; right: 16px; z-index: 2; width: 38px; height: 38px; padding: 0; display: grid; place-items: center; border-radius: 50%; border: 1px solid rgba(255, 255, 255, .22); background: rgba(255, 255, 255, .1); color: #fff; cursor: pointer; }
.nav { position: absolute; top: 50%; z-index: 2; width: 46px; height: 46px; margin-top: -23px; padding: 0; display: grid; place-items: center; border-radius: 50%; border: 1px solid rgba(255, 255, 255, .22); background: rgba(255, 255, 255, .1); color: #fff; cursor: pointer; transition: background .12s, transform .12s; }
.nav.l { left: 12px; } .nav.r { right: 12px; }
.x:hover, .nav:hover { background: rgba(255, 255, 255, .24); transform: scale(1.06); }
.stage { margin: 0; min-height: 0; display: grid; grid-template-rows: minmax(0, 1fr) auto; gap: 10px; justify-items: center; }
.frame { position: relative; min-height: 0; max-width: 100%; display: grid; place-items: center; overflow: auto; border-radius: 14px; box-shadow: 0 24px 70px rgba(0, 0, 0, .55), 0 0 0 1px rgba(255, 255, 255, .16); }
.frame img { display: block; max-width: 100%; max-height: calc(100vh - 210px); object-fit: contain; border-radius: 14px; opacity: 0; transition: opacity .18s; cursor: zoom-in; }
.frame img.ready { opacity: 1; }
.frame.zoom { max-height: calc(100vh - 210px); }
.frame.zoom img { max-width: none; max-height: none; cursor: zoom-out; }
.frame .spin { position: absolute; }
.cap { max-width: min(760px, 100%); display: grid; gap: 2px; text-align: center; padding: 8px 16px; border-radius: 12px; background: rgba(255, 255, 255, .08); border: 1px solid rgba(255, 255, 255, .14); }
.cap span { font-size: 12.5px; }
.strip { display: flex; gap: 8px; align-items: center; justify-content: center; padding-top: 12px; overflow-x: auto; }
.strip button { flex: none; width: 76px; height: 46px; padding: 0; border: 2px solid transparent; border-radius: 8px; overflow: hidden; opacity: .55; cursor: pointer; background: none; transition: opacity .12s, border-color .12s; }
.strip button:hover { opacity: .9; }
.strip button.on { opacity: 1; border-color: var(--accent); }
.strip img { width: 100%; height: 100%; object-fit: cover; display: block; }
.count { flex: none; margin-left: 10px; font-size: 12px; color: rgba(255, 255, 255, .7); }
</style>
