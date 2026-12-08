// Windows 10 "Reveal" light: a soft glow follows the cursor inside the hovered card/button, and the borders of
// anything within reach light up near the cursor. One rAF pass per pointer move: all rects are read first, then
// all styles written (no layout thrash).
const SEL = ".card, .btn:not(:disabled), .hbtn:not(:disabled), .chip, .dbtn, .sel, .opt, .go:not(:disabled)";
const REACH = 110;

let x = -1e4, y = -1e4, raf = 0;
let lit = new Set<HTMLElement>();

function frame() {
  raf = 0;
  const hits: [HTMLElement, number, number][] = [];
  for (const el of document.querySelectorAll<HTMLElement>(SEL)) {
    const r = el.getBoundingClientRect();
    if (!r.width || !r.height) continue;
    const dx = Math.max(r.left - x, 0, x - r.right), dy = Math.max(r.top - y, 0, y - r.bottom);
    if (dx * dx + dy * dy <= REACH * REACH) hits.push([el, x - r.left, y - r.top]);
  }
  const fresh = hits.filter(([el]) => !el.classList.contains("rv"));
  const statics = fresh.map(([el]) => getComputedStyle(el).position === "static");
  fresh.forEach(([el], i) => {
    if (statics[i]) el.style.position = "relative"; // anchor the light layers; positioned elements stay as they are
    el.classList.add("rv");
  });
  const next = new Set<HTMLElement>();
  for (const [el, rx, ry] of hits) {
    el.style.setProperty("--rx", `${rx}px`);
    el.style.setProperty("--ry", `${ry}px`);
    el.classList.add("rv-on");
    next.add(el);
  }
  for (const el of lit) if (!next.has(el)) el.classList.remove("rv-on");
  lit = next;
}

const queue = () => { if (!raf) raf = requestAnimationFrame(frame); };

export function installReveal() {
  if (matchMedia("(pointer: coarse)").matches) return;
  window.addEventListener("pointermove", (e) => { x = e.clientX; y = e.clientY; queue(); }, { passive: true });
  // scrolling moves cards under a still cursor
  window.addEventListener("scroll", queue, { passive: true, capture: true });
  document.documentElement.addEventListener("pointerleave", () => { x = y = -1e4; queue(); });
}
