// Look preferences (accent, frosted glass, dock layout), ported from src/theme.rs of the egui app.
import { setLiquidGlassEffect } from "tauri-plugin-liquid-glass-api";
import type { Settings } from "../api";

export const DEFAULT_ACCENT: [number, number, number] = [27, 217, 106];
export const ACCENT_PRESETS: [string, [number, number, number]][] = [
  ["Green", DEFAULT_ACCENT], ["Blue", [74, 144, 255]], ["Purple", [168, 110, 255]], ["Pink", [255, 105, 180]],
  ["Red", [255, 82, 82]], ["Orange", [255, 152, 56]], ["Yellow", [250, 204, 21]], ["Cyan", [34, 211, 238]],
];

const mixBlack = (c: [number, number, number], t: number) => c.map((v) => Math.round(v * (1 - t)));

/** Applies the saved preferences to the document (CSS variables + `glass` class + dock variant). */
export function applyTheme(s: Settings) {
  const a = s.accent ?? DEFAULT_ACCENT;
  const root = document.documentElement;
  const lum = 0.2126 * a[0] + 0.7152 * a[1] + 0.0722 * a[2];
  root.style.setProperty("--accent", `rgb(${a.join(" ")})`);
  root.style.setProperty("--accent-dim", `rgb(${mixBlack(a, 0.2).join(" ")})`);
  root.style.setProperty("--accent-rgb", a.join(", "));
  root.style.setProperty("--on-accent", lum > 120 ? `rgb(${mixBlack(a, 0.9).join(" ")})` : "#fff");
  root.classList.toggle("glass", s.glass);
  root.dataset.dock = String(s.dock);
  void applyNativeGlass(s.glass);
}

// macOS only (tauri-plugin-liquid-glass): the transparent window gets real Liquid Glass (macOS 26) or vibrancy
// behind the web content; the CSS wallpaper is dropped so it shows. Other platforms keep the CSS frosted glass.
const IS_MAC = /Mac/i.test(navigator.platform || navigator.userAgent);
let nativeOn: boolean | null = null;
async function applyNativeGlass(on: boolean) {
  if (!IS_MAC || nativeOn === on) return;
  nativeOn = on;
  try {
    await setLiquidGlassEffect(on ? { cornerRadius: 12, tintColor: "#10122440" } : { enabled: false });
    document.documentElement.classList.toggle("native-glass", on);
  } catch {
    nativeOn = null;
    document.documentElement.classList.remove("native-glass");
  }
}

export const rgbToHex = (c: [number, number, number]) => "#" + c.map((v) => v.toString(16).padStart(2, "0")).join("");
export const hexToRgb = (h: string): [number, number, number] => {
  const n = parseInt(h.slice(1), 16);
  return [(n >> 16) & 255, (n >> 8) & 255, n & 255];
};
