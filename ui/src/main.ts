import { invoke } from "@tauri-apps/api/core";
import { createApp } from "vue";
import App from "./App.vue";
import { hideContextMenu } from "./lib/contextMenu";
import { installReveal } from "./lib/reveal";
import { router } from "./router";
import "./styles/tokens.css";

hideContextMenu();
installReveal();
createApp(App).use(router).mount("#app");
// the window starts hidden (tauri.conf.json) and is shown once the UI is mounted, as the Modrinth App does
void invoke("show_window").catch(() => undefined);
