<script setup lang="ts" generic="T extends string | number">
// Dropdown with the egui ComboBox look. Replaces <select>: WebView2 draws the native list white with our light text.
import { computed, nextTick, onUnmounted, ref, useId } from "vue";
import { setOverlay } from "../app";
import Icon from "./Icon.vue";

const props = defineProps<{ options: { value: T; label: string }[]; placeholder?: string; disabled?: boolean; label?: string }>();
const model = defineModel<T>();
const open = ref(false);
const btn = ref<HTMLButtonElement>();
const list = ref<HTMLDivElement>();
const pos = ref<Record<string, string>>({});
const hi = ref(0);
const key = `select-${useId()}`;
const current = computed(() => props.options.find((o) => o.value === model.value)?.label ?? props.placeholder ?? "");

function outside(e: Event) {
  const t = e.target as Node;
  if (!btn.value?.contains(t) && !list.value?.contains(t)) close();
}
function close() {
  if (!open.value) return;
  open.value = false;
  setOverlay(key, false);
  window.removeEventListener("pointerdown", outside, true);
  window.removeEventListener("resize", close);
  window.removeEventListener("wheel", outside, true);
}
async function show() {
  const r = btn.value!.getBoundingClientRect();
  const below = window.innerHeight - r.bottom - 10;
  const up = below < 220 && r.top > below;
  pos.value = {
    left: `${r.left}px`,
    minWidth: `${r.width}px`,
    maxHeight: `${Math.min(280, (up ? r.top : window.innerHeight - r.bottom) - 10)}px`,
    ...(up ? { bottom: `${window.innerHeight - r.top + 4}px` } : { top: `${r.bottom + 4}px` }),
  };
  hi.value = Math.max(0, props.options.findIndex((o) => o.value === model.value));
  open.value = true;
  setOverlay(key, true);
  window.addEventListener("pointerdown", outside, true);
  window.addEventListener("resize", close);
  window.addEventListener("wheel", outside, true);
  await nextTick();
  list.value?.querySelector(".hi")?.scrollIntoView({ block: "nearest" });
}
function pick(v: T) {
  model.value = v;
  close();
  btn.value?.focus();
}
async function onKey(e: KeyboardEvent) {
  if (!open.value) {
    if (e.key === "ArrowDown" || e.key === "ArrowUp") {
      e.preventDefault();
      await show();
    }
    return;
  }
  if (e.key === "Escape" || e.key === "Tab") {
    if (e.key === "Escape") e.stopPropagation();
    close();
  } else if (e.key === "ArrowDown" || e.key === "ArrowUp") {
    e.preventDefault();
    hi.value = Math.max(0, Math.min(props.options.length - 1, hi.value + (e.key === "ArrowDown" ? 1 : -1)));
    await nextTick();
    list.value?.querySelector(".hi")?.scrollIntoView({ block: "nearest" });
  } else if (e.key === "Enter") {
    e.preventDefault();
    const o = props.options[hi.value];
    if (o) pick(o.value);
  }
}
onUnmounted(close);
</script>

<template>
  <span class="combo">
    <button ref="btn" type="button" class="btn cb" :disabled="disabled" :aria-expanded="open" @click="open ? close() : show()" @keydown="onKey">
      <span class="txt">{{ current }}</span><Icon n="chev" :size="14" />
    </button>
    <span v-if="label">{{ label }}</span>
    <Teleport to="body">
      <div v-if="open" ref="list" class="pop" :style="pos" role="listbox">
        <div v-for="(o, i) in options" :key="o.value" class="opt" :class="{ on: o.value === model, hi: i === hi }" role="option" @pointerenter="hi = i" @click="pick(o.value)">{{ o.label }}</div>
        <div v-if="!options.length" class="opt muted">Nothing to choose</div>
      </div>
    </Teleport>
  </span>
</template>

<style scoped>
.combo { display: inline-flex; align-items: center; gap: 10px; min-width: 0; }
.cb { min-width: 150px; max-width: 340px; justify-content: space-between; }
.txt { overflow: hidden; text-overflow: ellipsis; }
.pop { position: fixed; z-index: 100; overflow: auto; max-width: 460px; padding: 6px; background: var(--popup); border: 1px solid var(--card-hover); border-radius: 12px; box-shadow: 0 10px 28px rgba(0, 0, 0, .45); }
.opt { padding: 5px 10px; border-radius: 8px; cursor: pointer; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
.opt.hi { background: var(--card-hover); }
.opt.on { background: var(--accent-dim); color: #fff; }
</style>
