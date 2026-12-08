<script setup lang="ts">
// Instance icon picker: built-in icons, an image from disk, or back to the letter tile.
import { onMounted, ref } from "vue";
import { instanceIcons, pickFile, setInstanceIcon, type Instance } from "../api";
import { refreshApp } from "../app";
import { builtinUrl, forgetIcon } from "../lib/instanceIcon";
import InstanceIcon from "./InstanceIcon.vue";
import Modal from "./Modal.vue";

const props = defineProps<{ inst: Instance }>();
const emit = defineEmits<{ close: []; changed: [Instance] }>();
const icons = ref<string[]>([]);
const error = ref("");
const busy = ref(false);
onMounted(async () => { icons.value = (await instanceIcons()).map((n) => `builtin:${n}`); });

async function apply(icon: string, path?: string) {
  busy.value = true;
  error.value = "";
  try {
    const inst = await setInstanceIcon(props.inst.id, icon, path);
    forgetIcon(inst.id);
    await refreshApp();
    emit("changed", inst);
    emit("close");
  } catch (e) {
    error.value = String(e);
  }
  busy.value = false;
}
async function upload() {
  const p = await pickFile("Images", ["png", "jpg", "jpeg", "webp", "gif"]);
  if (p) await apply("custom", p);
}
</script>

<template>
  <Modal title="Instance icon" :width="460" @close="emit('close')">
    <div class="row cur"><InstanceIcon :inst="inst" :size="56" /><span class="muted">Pick an icon or use your own image.</span></div>
    <div class="grid">
      <button v-for="i in icons" :key="i" class="pick" :class="{ on: inst.icon === i }" :disabled="busy" :title="i.slice(8)" @click="apply(i)"><img :src="builtinUrl(i)" alt="" /></button>
    </div>
    <div class="row acts">
      <button class="btn accent" :disabled="busy" @click="upload">Upload image…</button>
      <button class="btn" :disabled="busy || !inst.icon" @click="apply('')">Use letter</button>
    </div>
    <p v-if="error" class="err">{{ error }}</p>
  </Modal>
</template>

<style scoped>
.cur { gap: 12px; }
.grid { display: grid; grid-template-columns: repeat(6, 1fr); gap: 8px; }
.pick { aspect-ratio: 1; border-radius: 10px; border: 2px solid transparent; background: var(--card); padding: 6px; cursor: pointer; display: grid; place-items: center; }
.pick:hover { background: var(--card-hover); }
.pick.on { border-color: var(--accent); }
.pick img { width: 100%; height: 100%; image-rendering: pixelated; }
.acts { gap: 8px; }
.err { color: var(--danger, #e66); margin: 0; }
</style>
