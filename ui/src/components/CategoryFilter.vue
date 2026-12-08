<script setup lang="ts">
// Modrinth's filter rules (include / exclude / environment / license / sort) in a fold-out tile panel.
import { computed, onMounted, ref } from "vue";
import { searchCategories, type Category, type Filters } from "../api";
import { noFilters } from "../lib/filters";
import Icon from "./Icon.vue";
import Select from "./Select.vue";

const props = defineProps<{ ptype: string; modelValue: Filters }>();
const emit = defineEmits<{ "update:modelValue": [f: Filters] }>();

const SORTS = [
  { value: "relevance", label: "Relevance" },
  { value: "downloads", label: "Downloads" },
  { value: "follows", label: "Followers" },
  { value: "newest", label: "Date published" },
  { value: "updated", label: "Date updated" },
];
const all = ref<Category[]>([]);
const open = ref(false);
const error = ref("");

async function load() {
  error.value = "";
  try {
    all.value = await searchCategories();
  } catch (e) {
    error.value = String(e);
  }
}
onMounted(load);

const title = (s: string) => s.replace(/-/g, " ").replace(/^./, (c) => c.toUpperCase());
/** SVG used as a mask, so it takes the text colour and is never inserted as markup. */
const mask = (svg: string) => {
  // a standalone SVG image needs its namespace, which inline icon markup may omit
  const doc = svg.includes("xmlns=") ? svg : svg.replace("<svg", '<svg xmlns="http://www.w3.org/2000/svg"');
  return { maskImage: `url("data:image/svg+xml,${encodeURIComponent(doc.replace(/currentColor/g, "#000"))}")` };
};

const groups = computed(() => {
  const out = new Map<string, Category[]>();
  for (const c of all.value.filter((c) => c.project_type === props.ptype)) out.set(c.header, [...(out.get(c.header) ?? []), c]);
  return [...out.entries()];
});
const hasEnv = computed(() => props.ptype === "mod" || props.ptype === "modpack");

type State = "off" | "in" | "out";
const stateOf = (name: string): State => (props.modelValue.exclude.includes(name) ? "out" : props.modelValue.include.includes(name) || props.modelValue.any.includes(name) ? "in" : "off");
const put = (patch: Partial<Filters>) => emit("update:modelValue", { ...props.modelValue, ...patch });
const without = (name: string) => ({
  include: props.modelValue.include.filter((n) => n !== name),
  exclude: props.modelValue.exclude.filter((n) => n !== name),
  any: props.modelValue.any.filter((n) => n !== name),
});

/** off -> include -> exclude -> off. Resolutions are "any of these". */
function cycle(c: Category) {
  const state = stateOf(c.name);
  const next = without(c.name);
  if (state === "off") (c.header === "resolutions" ? next.any : next.include).push(c.name);
  else if (state === "in") next.exclude.push(c.name);
  put(next);
}

const active = computed(() => {
  const f = props.modelValue;
  const list = [...f.include, ...f.any].map((n) => ({ key: n, label: title(n), out: false, remove: () => put(without(n)) }));
  list.push(...f.exclude.map((n) => ({ key: n, label: title(n), out: true, remove: () => put(without(n)) })));
  if (f.client) list.push({ key: "env:client", label: "Client", out: false, remove: () => put({ client: false }) });
  if (f.server) list.push({ key: "env:server", label: "Server", out: false, remove: () => put({ server: false }) });
  if (f.openSource) list.push({ key: "license:open", label: "Open source", out: false, remove: () => put({ openSource: false }) });
  return list;
});
const clear = () => emit("update:modelValue", { ...noFilters(), sort: props.modelValue.sort });
</script>

<template>
  <div class="filters">
    <div class="row top">
      <button type="button" class="btn" :class="{ accent: open }" :aria-expanded="open" @click="open = !open">
        <Icon n="wrench" :size="15" />Categories<b v-if="active.length" class="count">{{ active.length }}</b>
      </button>
      <button v-for="a in active" :key="a.key" type="button" class="tag" :class="{ out: a.out }" :title="a.out ? 'Excluded. Click to remove' : 'Click to remove'" @click="a.remove">
        {{ a.out ? "Not " : "" }}{{ a.label }}<Icon n="close" :size="11" />
      </button>
      <button v-if="active.length" type="button" class="clear" @click="clear">Clear all</button>
      <span class="grow" />
      <span class="muted s">Sort by</span>
      <Select :model-value="modelValue.sort" :options="SORTS" @update:model-value="(v?: string) => put({ sort: v ?? 'relevance' })" />
    </div>

    <div v-if="open" class="card panel">
      <p v-if="error" class="err">{{ error }} <button type="button" class="btn" @click="load">Retry</button></p>
      <p class="muted s">Click once to include, twice to exclude, three times to reset. Filtering shows Modrinth results only.</p>
      <section v-for="[header, items] in groups" :key="header">
        <h4>{{ title(header) }}</h4>
        <div class="tiles">
          <button v-for="c in items" :key="c.name" type="button" class="tile" :class="stateOf(c.name)" :aria-pressed="stateOf(c.name) !== 'off'" @click="cycle(c)">
            <i class="glyph" :style="mask(c.icon)" />
            <span>{{ title(c.name) }}</span>
            <em v-if="stateOf(c.name) !== 'off'">{{ stateOf(c.name) === "in" ? "✓" : "✕" }}</em>
          </button>
        </div>
      </section>
      <section>
        <h4>{{ hasEnv ? "Environment and license" : "License" }}</h4>
        <div class="tiles">
          <template v-if="hasEnv">
            <button type="button" class="tile" :class="{ in: modelValue.client }" :aria-pressed="modelValue.client" @click="put({ client: !modelValue.client })"><span>Client</span></button>
            <button type="button" class="tile" :class="{ in: modelValue.server }" :aria-pressed="modelValue.server" @click="put({ server: !modelValue.server })"><span>Server</span></button>
          </template>
          <button type="button" class="tile" :class="{ in: modelValue.openSource }" :aria-pressed="modelValue.openSource" @click="put({ openSource: !modelValue.openSource })"><span>Open source</span></button>
        </div>
      </section>
    </div>
  </div>
</template>

<style scoped>
.filters { margin-bottom: 12px; display: grid; gap: 8px; }
.top { flex-wrap: wrap; gap: 8px; }
.s { font-size: 12.5px; margin: 0; }
.count { min-width: 18px; border-radius: 999px; background: var(--accent); color: var(--on-accent); font-size: 11px; line-height: 18px; }
.btn.accent .count { background: var(--on-accent); color: var(--accent); }
.tag { display: inline-flex; align-items: center; gap: 6px; padding: 3px 10px; border: 1px solid var(--accent); border-radius: 8px; background: color-mix(in srgb, var(--accent) 18%, transparent); color: var(--text); font-size: 12.5px; }
.tag.out { border-color: #e5484d; background: color-mix(in srgb, #e5484d 18%, transparent); }
.clear { border: 0; background: none; color: var(--muted); font-size: 12.5px; text-decoration: underline; }
.panel { display: grid; gap: 10px; max-height: 320px; overflow: auto; }
h4 { margin: 0 0 6px; font-size: 13px; color: var(--accent); }
.tiles { display: grid; grid-template-columns: repeat(auto-fill, minmax(142px, 1fr)); gap: 6px; }
.tile { display: flex; align-items: center; gap: 8px; height: 36px; padding: 0 10px; border: 1px solid var(--card-hover); border-radius: 10px; background: transparent; color: var(--muted); font-size: 12.5px; text-align: left; transition: background .12s, color .12s, border-color .12s; }
.tile:hover { background: var(--card-hover); color: var(--text); }
.tile span { flex: 1; overflow: hidden; white-space: nowrap; text-overflow: ellipsis; }
.tile em { font-style: normal; font-weight: 700; }
.tile.in { border-color: var(--accent); background: color-mix(in srgb, var(--accent) 20%, transparent); color: var(--text); }
.tile.out { border-color: #e5484d; background: color-mix(in srgb, #e5484d 18%, transparent); color: var(--text); }
.glyph { flex: none; width: 16px; height: 16px; background: currentColor; mask-size: contain; mask-repeat: no-repeat; mask-position: center; }
</style>
