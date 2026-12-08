// Idle = window minimized, unfocused or hidden. While idle the UI drops liquid glass (back to the flat default theme)
// and every animation loop (rAF, polling) pauses, so a background launcher costs ~0 CPU/GPU.
import { getCurrentWindow } from "@tauri-apps/api/window";

type Fn = (idle: boolean) => void;
const subs = new Set<Fn>();
let idle = false, focused = true, minimized = false, wasHidden = false;

export const isIdle = () => idle;
/** Minimized or hidden (not just unfocused): nothing of the UI can be seen. */
export const isHidden = () => minimized || document.hidden;
/** Subscribe to idle changes. Returns an unsubscribe function. */
export function onIdle(fn: Fn): () => void {
  subs.add(fn);
  return () => void subs.delete(fn);
}

function update() {
  const next = !focused || minimized || document.hidden;
  const hid = isHidden();
  // also notify on minimize/restore while unfocused (idle stays true, but hidden-gated work must resume)
  if (next === idle && hid === wasHidden) return;
  idle = next;
  wasHidden = hid;
  document.documentElement.classList.toggle("idle", idle);
  for (const f of [...subs]) f(idle);
}

export function installActivity() {
  document.addEventListener("visibilitychange", update);
  let w: ReturnType<typeof getCurrentWindow>;
  try {
    w = getCurrentWindow();
  } catch {
    // plain browser (vite dev): fall back to page focus
    focused = document.hasFocus();
    window.addEventListener("focus", () => { focused = true; update(); });
    window.addEventListener("blur", () => { focused = false; update(); });
    update();
    return;
  }
  const check = async () => {
    minimized = await w.isMinimized().catch(() => false);
    update();
  };
  void w.isFocused().then((f) => { focused = f; void check(); }).catch(() => undefined);
  void w.onFocusChanged(({ payload }) => { focused = payload; void check(); }).catch(() => undefined);
  void w.onResized(() => void check()).catch(() => undefined); // minimize/restore fires a resize
}
