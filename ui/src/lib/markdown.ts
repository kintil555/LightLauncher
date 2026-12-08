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
  f.src = src;
  f.loading = "lazy";
  f.referrerPolicy = "strict-origin-when-cross-origin"; // YouTube refuses embeds that send no Referer
  f.allow = "accelerometer; autoplay; clipboard-write; encrypted-media; gyroscope; picture-in-picture; fullscreen";
  f.allowFullscreen = true;
  f.title = "Video";
  f.className = "video";
  return f;
}

let hooked = false;
function installHooks() {
  if (hooked) return;
  hooked = true;
  DOMPurify.addHook("uponSanitizeElement", (node, data) => {
    if (data.tagName === "iframe" && !embedUrl((node as Element).getAttribute("src") ?? "")) {
      node.parentNode?.removeChild(node);
    }
  });
  DOMPurify.addHook("afterSanitizeAttributes", (node) => {
    const el = node as Element;
    // `![](https://youtu.be/...)` is how authors write a video in a markdown description.
    if (el.nodeName === "IFRAME" || el.nodeName === "IMG") {
      const src = embedUrl(el.getAttribute("src") ?? "");
      if (src) el.replaceWith(makeFrame(src));
      // big GIF banners are common: decode them only when scrolled into view
      else if (el.nodeName === "IMG") {
        el.setAttribute("loading", "lazy");
        el.setAttribute("decoding", "async");
      }
    }
  });
}

// Parsed descriptions are kept (capped) so going back to a mod does not re-run marked + DOMPurify.
const rendered = new Map<string, string>();
export function renderDescription(md: string): string {
  const hit = rendered.get(md);
  if (hit !== undefined) return hit;
  installHooks();
  const html = marked.parse(md, { async: false, gfm: true, breaks: false }) as string;
  const clean = DOMPurify.sanitize(html, {
    ADD_TAGS: ["iframe"],
    ADD_ATTR: ["src", "allowfullscreen", "loading", "decoding"],
    FORBID_TAGS: ["style", "form", "input", "button", "script", "object", "embed"],
    FORBID_ATTR: ["style"],
  });
  if (rendered.size >= 32) rendered.clear();
  rendered.set(md, clean);
  return clean;
}
