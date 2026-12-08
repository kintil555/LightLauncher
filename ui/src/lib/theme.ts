// Look preferences (accent, liquid glass, dock layout), ported from src/theme.rs of the egui app.
import { invoke } from "@tauri-apps/api/core";
import { setLiquidGlassEffect } from "tauri-plugin-liquid-glass-api";
import type { Settings } from "../api";
import { isIdle, onIdle } from "./activity";

export const DEFAULT_ACCENT: [number, number, number] = [59, 217, 162]; // #3BD9A2
export const ACCENT_PRESETS: [string, [number, number, number]][] = [
  ["Mint", DEFAULT_ACCENT], ["Green", [27, 217, 106]], ["Blue", [74, 144, 255]], ["Purple", [168, 110, 255]], ["Pink", [255, 105, 180]],
  ["Red", [255, 82, 82]], ["Orange", [255, 152, 56]], ["Yellow", [250, 204, 21]], ["Cyan", [34, 211, 238]],
];

const mixBlack = (c: [number, number, number], t: number) => c.map((v) => Math.round(v * (1 - t)));

// Liquid glass is only painted while the window is active; idle (minimized / unfocused) falls back to the flat default.
let wantGlass = false;
const paintGlass = () => document.documentElement.classList.toggle("glass", wantGlass && !isIdle());
onIdle(paintGlass);

/** Applies the saved preferences to the document (CSS variables + `glass` class + dock variant). */
export function applyTheme(s: Settings) {
  const a = s.accent ?? DEFAULT_ACCENT;
  const root = document.documentElement;
  const lum = 0.2126 * a[0] + 0.7152 * a[1] + 0.0722 * a[2];
  root.style.setProperty("--accent", `rgb(${a.join(" ")})`);
  root.style.setProperty("--accent-dim", `rgb(${mixBlack(a, 0.2).join(" ")})`);
  root.style.setProperty("--accent-rgb", a.join(", "));
  root.style.setProperty("--on-accent", lum > 120 ? `rgb(${mixBlack(a, 0.9).join(" ")})` : "#fff");
  wantGlass = s.glass;
  paintGlass();
  root.dataset.dock = String(s.dock);
  void applyNativeGlass(s.glass);
}

// Native glass behind the transparent window: macOS → Liquid Glass (tauri-plugin-liquid-glass, macOS 26, vibrancy
// fallback); Windows → CSS wallpaper (see below).
const UA = navigator.platform || navigator.userAgent;
const IS_MAC = /Mac/i.test(UA);
const IS_WIN = /Win/i.test(UA);
let nativeOn: boolean | null = null;
async function applyNativeGlass(on: boolean) {
  if ((!IS_MAC && !IS_WIN) || nativeOn === on) return;
  nativeOn = on;
  let shown = false;
  try {
    if (IS_MAC) {
      await setLiquidGlassEffect(on ? { cornerRadius: 12, tintColor: "#10122440" } : { enabled: false });
      shown = on;
    } else {
      // Windows: no Mica / Acrylic. Liquid glass refracts what is BEHIND the panels inside the page, so the page must
      // paint its own wallpaper; a native material would leave nothing to bend. This also clears an earlier Mica.
      await invoke<boolean>("set_win_glass", { on: false });
    }
  } catch {
    nativeOn = null;
  }
  document.documentElement.classList.toggle("native-glass", shown);
}

export const rgbToHex = (c: [number, number, number]) => "#" + c.map((v) => v.toString(16).padStart(2, "0")).join("");
export const hexToRgb = (h: string): [number, number, number] => {
  const n = parseInt(h.slice(1), 16);
  return [(n >> 16) & 255, (n >> 8) & 255, n & 255];
};
