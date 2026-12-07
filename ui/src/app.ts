// Shared app state (instances, running map, account, settings, update) refreshed on the backend `progress` event.
import { reactive } from "vue";
import {
  accountState, getSettings, listInstances, runningInstances, updateState, type AccountState, type Instance, type Settings, type UpdateState,
} from "./api";
import { applyTheme } from "./lib/theme";

export const app = reactive({
  instances: [] as Instance[],
  busy: {} as Record<string, boolean>,
  acc: { account: null, auth: { state: "idle" }, client_id: "" } as AccountState,
  settings: { java_path: "", accent: null, glass: false, dock: 0 } as Settings,
  update: { state: "idle" } as UpdateState,
  dockId: localStorage.getItem("dockInstance") ?? "",
  accountOpen: false,
  settingsOpen: false,
  newOpen: false,
  /** open popups that must stay above native child webviews (seed map hides while any is open) */
  overlays: {} as Record<string, boolean>,
});

export const setOverlay = (key: string, on: boolean) => {
  app.overlays[key] = on;
};

export function setDockInstance(id: string) {
  app.dockId = id;
  try {
    localStorage.setItem("dockInstance", id);
  } catch {
    /* storage can be unavailable */
  }
}

/** The instance shown in the dock: the remembered one, else the first. */
export const dockInstance = () => app.instances.find((i) => i.id === app.dockId) ?? app.instances[0];

export async function refreshApp() {
  const [inst, busy, acc, upd] = await Promise.all([listInstances(), runningInstances(), accountState(), updateState()]);
  app.instances = inst;
  app.busy = busy;
  app.acc = acc;
  app.update = upd;
}

export async function loadSettings() {
  app.settings = await getSettings();
  applyTheme(app.settings);
}
