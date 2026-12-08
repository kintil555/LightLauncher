<script setup lang="ts">
// Loader chips + game version + loader version (state lives in `useLoaderPick`).
import type { LoaderPick } from "../lib/loaderPick";
import { loaderIcon, loaderLabel } from "../lib/format";
import Select from "./Select.vue";

const props = defineProps<{ pick: LoaderPick; disabled?: boolean }>();
const p = props.pick;
const KIND_TAG: Record<string, string> = { snapshot: "Snapshot", old_beta: "Beta", old_alpha: "Alpha" };
</script>

<template>
  <div class="field">
    <b>Loader</b>
    <div class="chips">
      <button
        v-for="l in p.loaders.value" :key="l[0]" type="button" class="lchip" :class="{ on: p.loader.value === l[0], off: p.unsupported(l[0]) }"
        :disabled="disabled || p.unsupported(l[0])" :title="p.unsupported(l[0]) ? `${l[1]} is not available for Minecraft ${p.version.value}` : l[1]" @click="p.pickLoader(l[0])"
      >
        <img :src="loaderIcon(l[0])" width="20" height="20" alt="" />{{ l[1] }}
      </button>
    </div>
    <span v-if="p.supportLoading.value" class="muted s">Checking which loaders support each version…</span>
  </div>

  <div class="field">
    <b>Game version</b>
    <div class="row">
      <Select v-model="p.version.value" :disabled="disabled" :placeholder="p.versions.value.length ? 'Select a version' : 'Loading…'" :options="p.shown.value.map((v) => ({ value: v.id, label: KIND_TAG[v.kind] ? `${v.id}  (${KIND_TAG[v.kind]})` : v.id }))" />
      <label class="row s muted chk"><input v-model="p.showAll.value" type="checkbox" :disabled="disabled" />Show all versions</label>
    </div>
  </div>

  <div v-if="p.loader.value !== 'vanilla'" class="field">
    <b>{{ loaderLabel(p.loader.value) }} version</b>
    <p v-if="p.loadingLoader.value" class="muted s row"><i class="spin" />Loading loader versions…</p>
    <p v-else-if="!p.loaderVers.value.length" class="err s">Not available for this Minecraft version.</p>
    <template v-else>
      <div class="chips">
        <button type="button" class="chip" :class="{ on: p.verType.value === 'stable' }" :disabled="disabled || !p.stableVer.value" :title="p.stableVer.value || 'No stable build for this version'" @click="p.verType.value = 'stable'">Stable</button>
        <button type="button" class="chip" :class="{ on: p.verType.value === 'latest' }" :disabled="disabled" :title="p.loaderVers.value[0]" @click="p.verType.value = 'latest'">Latest</button>
        <button type="button" class="chip" :class="{ on: p.verType.value === 'other' }" :disabled="disabled" @click="p.verType.value = 'other'">Other</button>
      </div>
      <Select v-if="p.verType.value === 'other'" v-model="p.loaderVer.value" :disabled="disabled" :options="p.loaderVers.value.map((v) => ({ value: v, label: v }))" />
      <span v-else class="muted s">{{ p.loaderVer.value }}</span>
    </template>
  </div>
</template>

<style scoped>
.field { display: grid; gap: 8px; }
.field > b { font-weight: 600; }
.s { font-size: 12.5px; margin: 0; }
.chips { display: flex; flex-wrap: wrap; gap: 8px; }
.lchip { display: inline-flex; align-items: center; gap: 8px; height: 34px; padding: 0 14px 0 10px; border-radius: 999px; border: 1px solid transparent; background: var(--card); transition: background .12s, border-color .12s, opacity .12s; }
.lchip img { object-fit: contain; }
.lchip:hover:not(:disabled) { border-color: var(--accent-dim); }
.lchip.on { background: color-mix(in srgb, var(--accent) 24%, var(--card)); border-color: var(--accent); }
.lchip.off { opacity: .35; filter: grayscale(1); cursor: not-allowed; }
.lchip:disabled:not(.off) { opacity: .6; cursor: default; }
.chip:disabled { opacity: .4; cursor: not-allowed; }
.chk { gap: 6px; cursor: pointer; }
</style>
