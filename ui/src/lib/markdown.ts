// Project description -> safe HTML, Modrinth style: markdown + sanitized HTML, and the only iframes that
// survive are YouTube / Vimeo embeds rebuilt from the video id (never the author's own attributes).
import DOMPurify from "dompurify";
import { marked } from "marked";

const YT_HOSTS = new Set(["youtube.com", "www.youtube.com", "m.youtube.com", "youtube-nocookie.com", "www.youtube-nocookie.com", "youtu.be"]);
const ID = /^[A-Za-z0-9_-]{6,20}$/;

/** Canonical embed URL for a YouTube / Vimeo link or embed URL, or null for anything else. */
export function embedUrl(raw: string): string | null {
  let u: URL;
  try {
    u = new URL(raw.trim(), "https://invalid.local");
  } catch {
    return null;
  }
  if (u.protocol !== "https:" && u.protocol !== "http:") return null;
  const host = u.hostname.toLowerCase();
  if (YT_HOSTS.has(host)) {
    const parts = u.pathname.split("/").filter(Boolean);
    let id = "";
    if (host === "youtu.be") id = parts[0] ?? "";
    else if (["embed", "shorts", "v", "live"].includes(parts[0] ?? "")) id = parts[1] ?? "";
    else if (parts[0] === "watch") id = u.searchParams.get("v") ?? "";
    return ID.test(id) ? `https://www.youtube-nocookie.com/embed/${id}?rel=0` : null;
  }
  if (host === "player.vimeo.com" || host === "vimeo.com" || host === "www.vimeo.com") {
    const id = u.pathname.split("/").filter(Boolean).find((p) => /^\d+$/.test(p));
    return id ? `https://player.vimeo.com/video/${id}` : null;
  }
  return null;
}

function makeFrame(src: string): HTMLIFrameElement {
  const f = document.createElement("iframe");
  // setAttribute (not properties) so every attribute survives serialisation to an HTML string
  f.setAttribute("src", src);
  f.setAttribute("loading", "lazy");
  f.setAttribute("referrerpolicy", "strict-origin-when-cross-origin"); // YouTube refuses embeds that send no Referer
  f.setAttribute("allow", "accelerometer; autoplay; clipboard-write; encrypted-media; gyroscope; picture-in-picture; fullscreen");
  f.setAttribute("allowfullscreen", "");
  f.setAttribute("title", "Video");
  f.className = "video";
  return f;
}

const esc = (t: string) => t.replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;");

// Parsed descriptions are kept (capped) so going back to a mod does not re-run marked + DOMPurify.
const rendered = new Map<string, string>();

/**
 * Markdown (+ the HTML Modrinth authors embed) -> safe HTML. Three steps, no sanitizer hooks (a throwing hook used
 * to make the whole project page render fail and leave the loading skeleton on screen):
 * 1. video links / iframes become inert `data-embed` placeholders, 2. DOMPurify sanitizes (no iframes survive),
 * 3. placeholders become YouTube/Vimeo frames rebuilt from the video id only.
 * Never throws: on any error the description is shown as plain text.
 */
export function renderDescription(md: string): string {
  const hit = rendered.get(md);
  if (hit !== undefined) return hit;
  let out: string;
  try {
    const raw = marked.parse(md, { async: false, gfm: true, breaks: false }) as string;
    const doc = new DOMParser().parseFromString(raw, "text/html");
    doc.querySelectorAll("iframe, img").forEach((el) => {
      const src = embedUrl(el.getAttribute("src") ?? "");
      if (src) {
        const ph = doc.createElement("div");
        ph.setAttribute("data-embed", src);
        el.replaceWith(ph);
      } else if (el.tagName === "IMG") {
        // big GIF banners are common: decode them only when scrolled into view
        el.setAttribute("loading", "lazy");
        el.setAttribute("decoding", "async");
      }
    });
    const clean = DOMPurify.sanitize(doc.body.innerHTML, {
      ADD_ATTR: ["loading", "decoding", "data-embed"],
      FORBID_TAGS: ["style", "form", "input", "button", "script", "object", "embed", "iframe"],
      FORBID_ATTR: ["style"],
    });
    const tpl = document.createElement("template");
    tpl.innerHTML = clean;
    tpl.content.querySelectorAll("[data-embed]").forEach((n) => {
      const src = embedUrl(n.getAttribute("data-embed") ?? "");
      if (src) n.replaceWith(makeFrame(src));
      else n.removeAttribute("data-embed");
    });
    out = tpl.innerHTML;
  } catch {
    out = `<pre style="white-space:pre-wrap">${esc(md)}</pre>`;
  }
  if (rendered.size >= 32) rendered.clear();
  rendered.set(md, out);
  return out;
}
