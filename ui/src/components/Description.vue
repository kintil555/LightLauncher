<script setup lang="ts">
import { computed } from "vue";
import { openUrl } from "../api";
import { renderDescription } from "../lib/markdown";

const props = defineProps<{ source: string }>();

// Recomputed only when the text changes, so v-html never rewrites the DOM (and never reloads a playing iframe).
const html = computed(() => renderDescription(props.source));

function onClick(e: MouseEvent) {
  const a = (e.target as HTMLElement).closest("a");
  if (!a) return;
  e.preventDefault();
  const href = a.getAttribute("href") ?? "";
  if (/^https?:\/\//i.test(href)) void openUrl(href);
}
</script>

<template>
  <!-- eslint-disable-next-line vue/no-v-html -->
  <div class="md" v-html="html" @click="onClick" />
</template>

<style>
.md { line-height: 1.6; overflow-wrap: anywhere; }
.md h1, .md h2, .md h3 { margin: 1.1em 0 .4em; }
.md img { max-width: 100%; border-radius: 8px; }
.md pre { background: var(--panel); padding: 10px; border-radius: 8px; overflow: auto; }
.md code { background: var(--panel); padding: 1px 5px; border-radius: 5px; }
.md pre code { padding: 0; background: none; }
.md table { border-collapse: collapse; }
.md td, .md th { border: 1px solid var(--card-hover); padding: 4px 8px; }
.md blockquote { margin: 8px 0; padding-left: 12px; border-left: 3px solid var(--accent); color: var(--muted); }
/* Fixed 16:9 box reserved before the video loads; no transform/filter/transition on this element or its
   ancestors (those force a new compositing layer and make WebView2 flash black while scrolling). */
.md iframe.video { display: block; width: 100%; max-width: 720px; aspect-ratio: 16 / 9; border: 0; border-radius: 10px; background: #000; margin: 10px 0; }
</style>
