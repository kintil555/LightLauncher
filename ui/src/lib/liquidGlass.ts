// Liquid glass theme (html.glass). Marks elements with a data-lg attribute (never a class: Vue rewrites `class` on every
// :class change, which used to wipe the marker and make the rim vanish on press / when a menu opened). WebView2/Chromium only does real refraction; other engines keep
// the plain blur through the CSS fallback in styles/liquid-glass.css.
//
// Per element: a displacement map (canvas) for its exact size + corner radius is fed to an SVG filter used as
// `backdrop-filter: url(#id)`. The edge band bends what is behind the glass (squircle profile), and each RGB channel
// is displaced by a slightly different amount (chromatic aberration at the rim). The specular rim is pure CSS and its
// bright arc follows the cursor (--lg-a).

const THICK = ".veil > .modal, .veil > .win, .pop, .notice, .menu"; // refract + rim + tint
const FLOAT = ".dock .dbtn, .dock .lbl, .dock .sel > .fx, .btn:not(.accent):not(.danger), .chip, .hbtn, .pill, .account, input.inp"; // refraction + inset rim, no rim pseudo (reveal.ts owns ::before/::after)
const BAR = "header.top"; // full-bleed bars: sheen + hairlines only, nothing to refract at the window edge
const SEL = `${THICK}, ${FLOAT}, ${BAR}`;

const NS = "http://www.w3.org/2000/svg";
interface Entry { el: HTMLElement; filter?: SVGFilterElement; ro?: ResizeObserver; t?: number; rim: boolean }

const entries = new Map<HTMLElement, Entry>();
let host: SVGSVGElement | null = null;
let mo: MutationObserver | null = null;
let on = false, uid = 0, scanRaf = 0, moveRaf = 0, px = 0, py = 0;
const supported = () => typeof CSS !== "undefined" && CSS.supports("backdrop-filter", 'url("#a")') && !/Mac|iPhone|iPad/i.test(navigator.platform);

/** RGBA data URL: R/G = inward displacement vector, 128 = none. Only the bezel band of the rounded rect is non-neutral. */
const lensCache = new Map<string, string>(); // keyed by geometry; capped so it cannot grow without bound
function lensMap(w: number, h: number, r: number, bezel: number): string {
  const key = `${w}x${h}r${r.toFixed(1)}b${bezel.toFixed(1)}`;
  const hit = lensCache.get(key);
  if (hit) return hit;
  const url = lensMapRaw(w, h, r, bezel);
  if (lensCache.size >= 40) lensCache.delete(lensCache.keys().next().value as string);
  lensCache.set(key, url);
  return url;
}
function lensMapRaw(w: number, h: number, r: number, bezel: number): string {
  const c = document.createElement("canvas");
  c.width = w; c.height = h;
  const g = c.getContext("2d")!;
  const img = g.createImageData(w, h), d = img.data;
  const hx = w / 2, hy = h / 2, ix = hx - r, iy = hy - r;
  for (let y = 0; y < h; y++) {
    for (let x = 0; x < w; x++) {
      const i = (y * w + x) * 4;
      const px = x + 0.5 - hx, py = y + 0.5 - hy;
      const qx = Math.abs(px) - ix, qy = Math.abs(py) - iy;
      const out = Math.hypot(Math.max(qx, 0), Math.max(qy, 0)) + Math.min(Math.max(qx, qy), 0) - r; // <0 inside
      const depth = -out;
      let vx = 0, vy = 0;
      if (depth >= 0 && depth < bezel) {
        const t = depth / bezel;
        const mag = Math.pow(1 - t, 1.5); // convex lens: strong at the rim, easing smoothly to zero (no hard step inside)
        let nx: number, ny: number;
        if (qx > 0 && qy > 0) { const l = Math.hypot(qx, qy) || 1; nx = (qx / l) * Math.sign(px); ny = (qy / l) * Math.sign(py); }
        else if (qx > qy) { nx = Math.sign(px); ny = 0; }
        else { nx = 0; ny = Math.sign(py); }
        vx = -nx * mag; vy = -ny * mag; // sample from further inside
      }
      d[i] = 128 + vx * 127; d[i + 1] = 128 + vy * 127; d[i + 2] = 128; d[i + 3] = 255;
    }
  }
  g.putImageData(img, 0, 0);
  return c.toDataURL("image/png");
}

function ensureHost() {
  if (host) return host;
  host = document.createElementNS(NS, "svg");
  host.setAttribute("width", "0"); host.setAttribute("height", "0");
  host.setAttribute("aria-hidden", "true");
  host.style.cssText = "position:absolute;width:0;height:0;pointer-events:none"; // never display:none, the filters would not render
  document.body.appendChild(host);
  return host;
}

function build(e: Entry) {
  const { el } = e;
  const w = Math.round(el.offsetWidth), h = Math.round(el.offsetHeight);
  if (w < 24 || h < 24 || w * h > 1_400_000) return;
  const cs = getComputedStyle(el);
  const r = Math.min(parseFloat(cs.borderTopLeftRadius) || 0, w / 2, h / 2);
  const bezel = Math.max(6, Math.min(el.matches(THICK) ? 90 : 34, Math.min(w, h) * 0.36));
  const scale = Math.min(bezel * 3, Math.min(w, h) * 0.9); // max sample offset = scale / 2 px
  const id = e.filter?.id ?? `lg${++uid}`;
  const f = e.filter ?? document.createElementNS(NS, "filter");
  f.id = id;
  f.setAttribute("filterUnits", "userSpaceOnUse");
  f.setAttribute("primitiveUnits", "userSpaceOnUse");
  f.setAttribute("color-interpolation-filters", "sRGB");
  f.setAttribute("x", "0"); f.setAttribute("y", "0"); f.setAttribute("width", String(w)); f.setAttribute("height", String(h));
  const ch = (k: number, m: string) => `<feDisplacementMap in="SourceGraphic" in2="map" scale="${(scale * k).toFixed(1)}" xChannelSelector="R" yChannelSelector="G" result="d${m}"/>` +
    `<feColorMatrix in="d${m}" type="matrix" values="${m === "r" ? "1 0 0 0 0  0 0 0 0 0  0 0 0 0 0" : m === "g" ? "0 0 0 0 0  0 1 0 0 0  0 0 0 0 0" : "0 0 0 0 0  0 0 0 0 0  0 0 1 0 0"}  0 0 0 1 0" result="c${m}"/>`;
  f.innerHTML = `<feImage href="${lensMap(w, h, r, bezel)}" x="0" y="0" width="${w}" height="${h}" preserveAspectRatio="none" result="map"/>` +
    ch(1, "r") + ch(0.93, "g") + ch(0.86, "b") +
    `<feBlend in="cr" in2="cg" mode="screen" result="rg"/><feBlend in="rg" in2="cb" mode="screen"/>`;
  if (!e.filter) { ensureHost().appendChild(f); e.filter = f; }
  el.style.setProperty("--lg-bf", `blur(${el.matches(THICK) ? .08 : .03}px) url(#${id}) saturate(1.35) brightness(1.05)`);
}

const kind = (el: HTMLElement) => (el.matches(THICK) ? "thick" : el.matches(BAR) ? "bar" : "float");

function attach(el: HTMLElement) {
  if (entries.size > 160) return; // keep long lists cheap: the CSS fallback still applies
  const e: Entry = { el, rim: el.matches(THICK) };
  entries.set(el, e);
  el.dataset.lg = kind(el);
  if (getComputedStyle(el).position === "static") el.style.position = "relative";
  if (el.matches(BAR)) return; // no refraction for full-bleed bars
  e.ro = new ResizeObserver(() => { clearTimeout(e.t); e.t = window.setTimeout(() => build(e), 60); });
  e.ro.observe(el);
}

function detach(e: Entry) {
  e.ro?.disconnect(); clearTimeout(e.t);
  e.filter?.remove();
  delete e.el.dataset.lg;
  e.el.style.removeProperty("--lg-bf"); e.el.style.removeProperty("--lg-a");
  entries.delete(e.el);
}

function scan() {
  scanRaf = 0;
  for (const e of [...entries.values()]) {
    if (!e.el.isConnected) detach(e);
    else if (!e.el.dataset.lg) e.el.dataset.lg = kind(e.el); // something rewrote the attributes: put the marker back
  }
  // controls inside a refractive surface would be backdrop-filter children of a backdrop root: nothing to bend, skip
  for (const el of document.querySelectorAll<HTMLElement>(SEL)) if (!entries.has(el) && !(el.matches(FLOAT) && el.parentElement?.closest(THICK))) attach(el);
}
const queueScan = () => { if (!scanRaf) scanRaf = requestAnimationFrame(scan); };

/** Light direction: the rim's bright arc turns toward the cursor. */
function aim() {
  moveRaf = 0;
  for (const { el, rim } of entries.values()) {
    if (!rim) continue;
    const r = el.getBoundingClientRect();
    const a = Math.atan2(px - (r.left + r.width / 2), -(py - (r.top + r.height / 2))) * 180 / Math.PI;
    el.style.setProperty("--lg-a", `${a.toFixed(0)}deg`);
  }
}

function enable() {
  if (on) return;
  on = true;
  document.documentElement.classList.toggle("lg-refract", supported());
  scan();
  mo = new MutationObserver(queueScan);
  mo.observe(document.body, { childList: true, subtree: true });
}
function disable() {
  if (!on) return;
  on = false;
  mo?.disconnect(); mo = null;
  for (const e of [...entries.values()]) detach(e);
  document.documentElement.classList.remove("lg-refract");
  lensCache.clear();
}

export function installLiquidGlass() {
  const root = document.documentElement;
  const sync = () => (root.classList.contains("glass") ? enable() : disable());
  new MutationObserver(sync).observe(root, { attributes: true, attributeFilter: ["class"] });
  window.addEventListener("pointermove", (e) => { px = e.clientX; py = e.clientY; if (on && !moveRaf) moveRaf = requestAnimationFrame(aim); }, { passive: true });
  sync();
}
