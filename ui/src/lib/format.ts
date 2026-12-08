export function fmtBytes(b: number): string {
  const gb = b / 1_073_741_824;
  if (gb >= 1) return `${gb.toFixed(2)} GB`;
  const mb = b / 1_048_576;
  return mb >= 1 ? `${mb.toFixed(1)} MB` : `${Math.round(b / 1024)} KB`;
}
export function fmtNum(n: number): string {
  if (n >= 1_000_000) return `${(n / 1_000_000).toFixed(1)}M`;
  if (n >= 1_000) return `${(n / 1_000).toFixed(1)}K`;
  return String(n);
}
export const ellipsize = (s: string, max: number) => (s.length > max ? s.slice(0, max - 1) + "…" : s);
const TILE = ["#78beff", "#96dcc8", "#beaaff", "#ffbe96", "#ffaabe", "#c8e18c"];
export function tileColor(name: string): string {
  // same hash as egui `tile_color`, so every instance keeps its colour
  let h = 7n;
  for (const b of new TextEncoder().encode(name)) h = BigInt.asUintN(64, h * 31n + BigInt(b));
  return TILE[Number(h % BigInt(TILE.length))];
}
const LOADER_ICONS: Record<string, string> = {
  vanilla: "/loaders/vanilla.png", fabric: "/loaders/fabric.png", quilt: "/loaders/quilt.svg", forge: "/loaders/forge.svg", neoforge: "/loaders/neoforge.svg",
};
export const loaderIcon = (l: string) => LOADER_ICONS[l] ?? LOADER_ICONS.vanilla;
export const loaderLabel = (l: string) => ({ vanilla: "Vanilla", fabric: "Fabric", quilt: "Quilt", forge: "Forge", neoforge: "NeoForge" } as Record<string, string>)[l] ?? "Vanilla";
