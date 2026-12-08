import { invoke } from "@tauri-apps/api/core";
import { createApp } from "vue";
import App from "./App.vue";
import { hideContextMenu } from "./lib/contextMenu";
import { installActivity } from "./lib/activity";
import { installLiquidGlass } from "./lib/liquidGlass";
import { installReveal } from "./lib/reveal";
import { router } from "./router";
import "./styles/tokens.css";
import "./styles/liquid-glass.css";

hideContextMenu();
installActivity();
installReveal();
installLiquidGlass();
createApp(App).use(router).mount("#app");
// the window starts hidden (tauri.conf.json) and is shown once the UI is mounted, as the Modrinth App does
void invoke("show_window").catch(() => undefined);
