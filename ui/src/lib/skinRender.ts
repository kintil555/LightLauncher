// Still 3D renders for the skin cards, all drawn by one hidden viewer (browsers cap live WebGL contexts).
import { SkinViewer } from "skinview3d";

let viewer: SkinViewer | null = null;
let queue: Promise<unknown> = Promise.resolve();
const cache = new Map<string, string>();

export function renderSkin(skin: string, slim: boolean, cape: string | null): Promise<string> {
  const key = `${slim}|${skin}|${cape ?? ""}`;
  const job = queue.then(async () => {
    const hit = cache.get(key);
    if (hit) return hit;
    viewer ??= new SkinViewer({ width: 220, height: 300, preserveDrawingBuffer: true, renderPaused: true, zoom: 0.92 });
    await viewer.loadSkin(skin, { model: slim ? "slim" : "default" });
    if (cape) await viewer.loadCape(cape);
    else viewer.resetCape();
    viewer.playerWrapper.rotation.set(0.12, 0.45, 0);
    viewer.render();
    const url = viewer.canvas.toDataURL();
    cache.set(key, url);
    return url;
  });
  queue = job.catch(() => undefined);
  return job;
}
