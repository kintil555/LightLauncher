// Custom instance icons (data URLs) cached per instance; `iconRev` bumps when one changes so every view reloads it.
import { ref } from "vue";
import { instanceIcon } from "../api";

const cache = new Map<string, Promise<string | null>>();
export const iconRev = ref(0);

export function customIcon(id: string): Promise<string | null> {
  let p = cache.get(id);
  if (!p) {
    p = instanceIcon(id).catch(() => null);
    cache.set(id, p);
  }
  return p;
}

export function forgetIcon(id: string) {
  cache.delete(id);
  iconRev.value++;
}

export const builtinUrl = (icon: string) => `/instance-icons/${icon.slice("builtin:".length)}.png`;
