<script setup lang="ts">
import { ref } from "vue";
import { loginCancel, loginStart, loginWebview, onProgress, openUrl, signOut } from "../api";
import { app, refreshApp } from "../app";
import Modal from "./Modal.vue";

const emit = defineEmits<{ close: [] }>();
const clientId = ref(app.acc.client_id);
const error = ref("");

onProgress(() => void refreshApp());

async function login() {
  error.value = "";
  try {
    await loginStart(clientId.value);
    await refreshApp();
  } catch (e) {
    error.value = String(e);
  }
}
async function loginMs() {
  error.value = "";
  try {
    await loginWebview();
    await refreshApp();
  } catch (e) {
    error.value = String(e);
  }
}
async function cancel() {
  await loginCancel();
  await refreshApp();
}
const copy = (code: string) => navigator.clipboard.writeText(code).catch((e) => (error.value = String(e)));
async function out() {
  await signOut();
  await refreshApp();
}
</script>

<template>
  <!-- while a sign-in is running only the buttons close it, so returning from the browser keeps the code -->
  <Modal title="Account" :width="380" @close="app.acc.auth.state === 'code' || app.acc.auth.state === 'working' ? undefined : emit('close')">
    <template v-if="app.acc.account">
      <div class="ok big">Playing as {{ app.acc.account.name }}</div>
      <div class="muted">{{ app.acc.account.uuid }}</div>
      <div class="row"><button class="btn" @click="out">Sign out</button></div>
    </template>
    <template v-else-if="app.acc.auth.state === 'code'">
      <div>Open <a :href="app.acc.auth.uri" @click.prevent>{{ app.acc.auth.uri }}</a> and enter this code:</div>
      <div class="ok code">{{ app.acc.auth.code }}</div>
      <div class="muted">This window updates when you finish.</div>
      <div v-if="error" class="err">{{ error }}</div>
      <div class="row">
        <button class="btn" @click="copy(app.acc.auth.code)">Copy code</button>
        <button class="btn" @click="openUrl(app.acc.auth.uri)">Open page</button>
        <button class="btn" @click="cancel">Cancel</button>
      </div>
    </template>
    <template v-else-if="app.acc.auth.state === 'working'">
      <div class="muted">{{ app.acc.auth.message }}</div>
      <div class="row"><button class="btn" @click="cancel">Cancel</button></div>
    </template>
    <template v-else>
      <div class="muted">Sign in with a Microsoft account that owns Minecraft: Java Edition to play online.</div>
      <div v-if="app.acc.auth.state === 'error'" class="err">{{ app.acc.auth.message }}</div>
      <div v-if="error" class="err">{{ error }}</div>
      <div class="row"><button class="btn accent wide" @click="loginMs">Sign in with Microsoft</button></div>
      <details class="adv">
        <summary class="muted">Use device code (own Azure client ID)</summary>
        <label>Azure application (client) ID</label>
        <input v-model="clientId" class="inp" placeholder="00000000-0000-0000-0000-000000000000" />
        <div class="row"><button class="btn" @click="login">Sign in with code</button></div>
      </details>
    </template>
  </Modal>
</template>

<style scoped>
.big { font-size: 20px; }
.code { font-size: 34px; letter-spacing: 3px; }
.wide { flex: 1; justify-content: center; }
.adv { margin-top: 6px; }
.adv summary { cursor: pointer; font-size: 13px; }
</style>
