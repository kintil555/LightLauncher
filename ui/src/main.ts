import { createApp } from "vue";
import App from "./App.vue";
import { hideContextMenu } from "./lib/contextMenu";
import { router } from "./router";
import "./styles/tokens.css";

hideContextMenu();
createApp(App).use(router).mount("#app");
