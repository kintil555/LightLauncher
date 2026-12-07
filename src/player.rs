//! Video playback for mod descriptions. On Windows the video plays inline, inside the description card,
//! in a WebView2 child of the launcher window that follows the card while it is on screen (the way the
//! Modrinth app shows embeds in place). YouTube goes through a tiny loopback page that embeds the official
//! player: YouTube refuses embeds without a valid `Referer` (error 153) and a page served from 127.0.0.1
//! supplies one. Other platforms open the browser.
use crate::store;
use eframe::egui;
use std::cell::RefCell;

/// Video that should be playing inline: (card key, url to load).
struct Active {
    key: String,
    url: String,
}

thread_local! {
    static ACTIVE: RefCell<Option<Active>> = const { RefCell::new(None) };
    /// Where the playing card was drawn this frame (points), if fully visible.
    static PLACED: RefCell<Option<(String, egui::Rect)>> = const { RefCell::new(None) };
    /// Key of the playing card if it was drawn this frame at all (even scrolled partly out of view).
    static SEEN: RefCell<Option<String>> = const { RefCell::new(None) };
}

/// Called by the card every frame it is drawn, visible or not: a scrolled-away video keeps playing.
pub fn inline_seen(key: &str) {
    SEEN.with(|s| *s.borrow_mut() = Some(key.to_string()));
}

/// True when videos can play inside the launcher window.
pub fn inline_supported() -> bool {
    cfg!(windows)
}

/// Key of the card whose video is playing inline.
pub fn inline_active() -> Option<String> {
    ACTIVE.with(|a| a.borrow().as_ref().map(|a| a.key.clone()))
}

/// Starts inline playback for a card. YouTube ids use the loopback embed page; anything else loads `url`.
pub fn inline_play(key: &str, youtube: Option<&str>, url: &str) {
    if !inline_supported() {
        match youtube {
            Some(id) => store::open_url(&format!("https://www.youtube.com/watch?v={id}")),
            None => store::open_url(url),
        }
        return;
    }
    #[cfg(windows)]
    let target = youtube.and_then(win::embed_url).unwrap_or_else(|| url.to_string());
    #[cfg(not(windows))]
    let target = url.to_string();
    ACTIVE.with(|a| *a.borrow_mut() = Some(Active { key: key.to_string(), url: target }));
}

pub fn inline_stop() {
    ACTIVE.with(|a| *a.borrow_mut() = None);
}

/// Key used by the embedded WKD 3D world explorer (shares the single WebView with the video player).
pub const MAP_KEY: &str = "wkd-map";

fn enc(s: &str) -> String {
    s.bytes().map(|b| if b.is_ascii_alphanumeric() || b == b'.' || b == b'-' || b == b'_' { (b as char).to_string() } else { format!("%{b:02X}") }).collect()
}

/// WKD World Explorer URL. The seed / version travel in the URL fragment (ignored by the site); `INIT_JS`
/// reads them and fills the site's own seed form.
pub fn wkd_url(seed: Option<i64>, version: &str) -> String {
    let mut frag = String::new();
    if let Some(s) = seed {
        frag.push_str(&format!("lbseed={s}"));
    }
    if !version.is_empty() {
        if !frag.is_empty() {
            frag.push('&');
        }
        frag.push_str(&format!("lbver={}", enc(version)));
    }
    format!("https://wkd.gg/minecraft/world-explorer/?latest=release#{frag}")
}

/// Shows the WKD map in `rect` (points). Call every frame the map page is drawn; the WebView follows the rect
/// while it is fully visible and uncovered, and is hidden / freed otherwise.
pub fn map_show(ui: &egui::Ui, ctx: &egui::Context, rect: egui::Rect, url: String) {
    if !inline_supported() {
        return;
    }
    let same = ACTIVE.with(|a| a.borrow().as_ref().map(|a| a.key == MAP_KEY && a.url == url).unwrap_or(false));
    if !same {
        ACTIVE.with(|a| *a.borrow_mut() = Some(Active { key: MAP_KEY.to_string(), url }));
    }
    let layer = ui.layer_id();
    let uncovered = [rect.left_top(), rect.right_top(), rect.left_bottom(), rect.right_bottom(), rect.center()]
        .iter()
        .all(|p| ctx.layer_id_at(*p).map(|l| l == layer).unwrap_or(true));
    if ui.clip_rect().contains_rect(rect) && uncovered {
        inline_place(MAP_KEY, rect);
    }
}

/// Runs in every new page of the WebView (main frame only): applies `#lbseed=..&lbver=..` to the WKD form.
#[cfg(windows)]
const INIT_JS: &str = r#"(function(){
if(window.top!==window)return;
var last=null;
function arg(k){var m=location.hash.match(new RegExp('[#&]'+k+'=([^&]*)'));return m?decodeURIComponent(m[1]):null;}
function setv(el,v){var proto=el.tagName==='SELECT'?HTMLSelectElement.prototype:HTMLInputElement.prototype;Object.getOwnPropertyDescriptor(proto,'value').set.call(el,v);el.dispatchEvent(new Event('input',{bubbles:true}));el.dispatchEvent(new Event('change',{bubbles:true}));}
function hasTok(t,v){var i=t.indexOf(v);while(i>=0){var a=i===0||/\s/.test(t[i-1]),b=i+v.length>=t.length||/\s/.test(t[i+v.length]);if(a&&b)return true;i=t.indexOf(v,i+1);}return false;}
window.lbApply=function(){
 var seed=arg('lbseed'),ver=arg('lbver'),key=(seed||'')+'|'+(ver||'');
 if(seed===null||key===last)return;
 var tries=0;
 (function t(){
  var inp=document.querySelector('input[aria-label*="seed" i],input[name*="seed" i],input[id*="seed" i],input[placeholder*="seed" i]');
  var btn=[].slice.call(document.querySelectorAll('button')).find(function(b){return /^\s*load\s*$/i.test(b.textContent);});
  var sel=null,opt=null;
  if(ver){[].slice.call(document.querySelectorAll('select')).some(function(s){var o=[].slice.call(s.options).find(function(o){return hasTok(o.text,ver);});if(o){sel=s;opt=o;return true;}return false;});}
  if(inp&&btn&&(!ver||opt||tries>=40)){if(sel)setv(sel,opt.value);setv(inp,seed);btn.click();last=key;return;}
  if(++tries<120)setTimeout(t,200);
 })();
};
if(document.readyState==='loading')document.addEventListener('DOMContentLoaded',window.lbApply);else window.lbApply();
window.addEventListener('hashchange',window.lbApply);
})();"#;

/// Called by the card every frame it is drawn fully visible and not covered by another layer.
pub fn inline_place(key: &str, rect: egui::Rect) {
    PLACED.with(|p| {
        let mut p = p.borrow_mut();
        if p.is_none() {
            *p = Some((key.to_string(), rect));
        }
    });
}

/// Moves / shows / hides the inline player to match this frame. Call once per frame after the UI is built.
pub fn sync(frame: &eframe::Frame, ctx: &egui::Context) {
    let placed = PLACED.with(|p| p.borrow_mut().take());
    let seen = SEEN.with(|s| s.borrow_mut().take());
    let active = ACTIVE.with(|a| a.borrow().as_ref().map(|a| (a.key.clone(), a.url.clone())));
    #[cfg(windows)]
    win::sync(frame, ctx, active, placed, seen);
    #[cfg(not(windows))]
    let _ = (frame, ctx, active, placed, seen);
}

#[cfg(windows)]
mod win {
    use super::ACTIVE;
    use crate::store;
    use eframe::egui;
    use std::cell::RefCell;
    use std::io::{BufRead, BufReader, Write};
    use std::net::{TcpListener, TcpStream};
    use std::sync::OnceLock;
    use std::time::{Duration, Instant};
    use wry::dpi::{PhysicalPosition, PhysicalSize};
    use wry::{WebContext, WebView, WebViewBuilder};

    static PORT: OnceLock<Option<u16>> = OnceLock::new();

    fn valid_id(id: &str) -> bool {
        !id.is_empty() && id.len() <= 32 && id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
    }

    fn port() -> Option<u16> {
        *PORT.get_or_init(|| {
            let listener = TcpListener::bind("127.0.0.1:0").ok()?;
            let port = listener.local_addr().ok()?.port();
            std::thread::spawn(move || {
                for stream in listener.incoming().flatten() {
                    serve(stream, port);
                }
            });
            Some(port)
        })
    }

    /// `http://127.0.0.1:<port>/embed/<id>`; the loopback server is started on first use.
    pub fn embed_url(id: &str) -> Option<String> {
        if !valid_id(id) {
            return None;
        }
        Some(format!("http://127.0.0.1:{}/embed/{id}", port()?))
    }

    fn serve(mut stream: TcpStream, port: u16) {
        let _ = stream.set_read_timeout(Some(Duration::from_secs(3)));
        let _ = stream.set_write_timeout(Some(Duration::from_secs(3)));
        let mut line = String::new();
        if BufReader::new(&stream).read_line(&mut line).is_err() {
            return;
        }
        // "GET /embed/<id> HTTP/1.1"
        let id = line.split_whitespace().nth(1).and_then(|p| p.strip_prefix("/embed/")).filter(|id| valid_id(id));
        let (status, body) = match id {
            Some(id) => (
                "200 OK",
                format!(
                    "<!doctype html><html><head><meta charset=\"utf-8\"><title>Video</title>\
                     <style>html,body{{margin:0;height:100%;background:#000;overflow:hidden}}iframe{{position:fixed;inset:0;width:100%;height:100%;border:0}}</style></head>\
                     <body><iframe id=\"v\" src=\"https://www.youtube.com/embed/{id}?autoplay=1&rel=0&playsinline=1&enablejsapi=1&origin=http://127.0.0.1:{port}\" \
                     allow=\"autoplay; encrypted-media; picture-in-picture; fullscreen\" allowfullscreen \
                     referrerpolicy=\"strict-origin-when-cross-origin\"></iframe>\
                     <script>window.lbCmd=function(f){{var v=document.getElementById('v');if(v&&v.contentWindow)v.contentWindow.postMessage(JSON.stringify({{event:'command',func:f,args:[]}}),'*');}};</script>\
                     </body></html>"
                ),
            ),
            None => ("404 Not Found", String::new()),
        };
        let head = format!("HTTP/1.1 {status}\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n", body.len());
        let _ = stream.write_all(head.as_bytes());
        let _ = stream.write_all(body.as_bytes());
    }

    /// Hosts the embedded WebView may navigate to (same idea as the frame-src allow-list in Modrinth's CSP).
    fn allowed(first: &str, to: &str) -> bool {
        const HOSTS: [&str; 10] = [
            "127.0.0.1",
            "wkd.gg",
            "www.youtube.com",
            "youtube.com",
            "www.youtube-nocookie.com",
            "player.vimeo.com",
            "vimeo.com",
            "player.twitch.tv",
            "www.twitch.tv",
            "twitch.tv",
        ];
        if to == first || to.starts_with("about:") {
            return true;
        }
        match url::Url::parse(to) {
            Ok(u) => u.scheme() == "https" && u.host_str().map(|h| HOSTS.contains(&h)).unwrap_or(false) || u.scheme() == "http" && u.host_str() == Some("127.0.0.1"),
            Err(_) => false,
        }
    }

    /// Drops WebView2's disk caches once per launcher run (before the first view exists) so they cannot pile up.
    fn clean_cache() {
        static ONCE: std::sync::Once = std::sync::Once::new();
        ONCE.call_once(|| {
            let d = store::root().join("webview").join("EBWebView").join("Default");
            for sub in ["Cache", "Code Cache", "GPUCache", "DawnCache", "GrShaderCache", "Service Worker/CacheStorage"] {
                let _ = std::fs::remove_dir_all(d.join(sub));
            }
        });
    }

    struct Inline {
        key: String,
        url: String,
        // field order: the view is dropped before its context
        view: WebView,
        _context: WebContext,
        visible: bool,
        last_seen: Instant,
        /// last bounds sent to WebView2 (physical px); resizing it every frame makes playback stutter
        last_bounds: (i32, i32, u32, u32),
    /// last time the card moved (scroll / resize); the view stays hidden until it has been still for SETTLE
        moved: Instant,
    }

    /// Moving a native child window every frame makes WebView2 flash black, so it is hidden while the card
    /// moves (the card shows the thumbnail meanwhile) and shown again once the card has been still this long.
    const SETTLE: Duration = Duration::from_millis(160);

    thread_local! {
        static INLINE: RefCell<Option<Inline>> = const { RefCell::new(None) };
    }

    fn px(ctx: &egui::Context, r: egui::Rect) -> (i32, i32, u32, u32) {
        let ppp = ctx.pixels_per_point();
        ((r.min.x * ppp).round() as i32, (r.min.y * ppp).round() as i32, (r.width() * ppp).round().max(1.0) as u32, (r.height() * ppp).round().max(1.0) as u32)
    }

    fn bounds((x, y, w, h): (i32, i32, u32, u32)) -> wry::Rect {
        wry::Rect { position: PhysicalPosition::new(x, y).into(), size: PhysicalSize::new(w, h).into() }
    }

    pub fn sync(frame: &eframe::Frame, ctx: &egui::Context, active: Option<(String, String)>, placed: Option<(String, egui::Rect)>, seen: Option<String>) {
        INLINE.with(|slot| {
            let mut slot = slot.borrow_mut();
            let Some((key, url)) = active else {
                *slot = None;
                return;
            };
            let here = placed.filter(|(k, _)| *k == key).map(|(_, r)| r);
            if slot.is_none() {
                let Some(rect) = here else {
                    return;
                };
                clean_cache();
                let mut context = WebContext::new(Some(store::root().join("webview")));
                let b = px(ctx, rect);
                let first = url.clone();
                let built = WebViewBuilder::new_with_web_context(&mut context)
                    .with_navigation_handler(move |to| allowed(&first, &to))
                    .with_initialization_script(super::INIT_JS)
                    .with_url(url.clone())
                    .with_autoplay(true)
                    .with_bounds(bounds(b))
                    .build_as_child(frame);
                match built {
                    Ok(view) => *slot = Some(Inline { key, url, view, _context: context, visible: true, last_seen: Instant::now(), last_bounds: b, moved: Instant::now() - SETTLE }),
                    Err(_) => {
                        // no WebView2 runtime: fall back to the browser
                        ACTIVE.with(|a| *a.borrow_mut() = None);
                        store::open_url(&url);
                    }
                }
                return;
            }
            let inl = slot.as_mut().unwrap();
            // one WebView2 for everything: another card / the map reuses it instead of spawning a new process tree
            if inl.key != key {
                let _ = inl.view.load_url(&url);
                inl.key = key.clone();
                inl.url = url.clone();
            } else if inl.url != url {
                // same page, new seed / version (fragment only)
                if let Some((_, frag)) = url.split_once('#') {
                    let js = serde_json::to_string(frag).unwrap_or_else(|_| "\"\"".into());
                    let _ = inl.view.evaluate_script(&format!("location.hash={js};window.lbApply&&window.lbApply();"));
                }
                inl.url = url.clone();
            }
            match here {
                Some(rect) => {
                    let b = px(ctx, rect);
                    if b != inl.last_bounds {
                        // moved: reposition while hidden, no black frames while scrolling
                        if inl.visible {
                            let _ = inl.view.set_visible(false);
                            inl.visible = false;
                        }
                        let _ = inl.view.set_bounds(bounds(b));
                        inl.last_bounds = b;
                        inl.moved = Instant::now();
                    }
                    if !inl.visible {
                        if inl.moved.elapsed() >= SETTLE {
                            let _ = inl.view.set_visible(true);
                            inl.visible = true;
                        } else {
                            ctx.request_repaint_after(Duration::from_millis(60));
                        }
                    }
                    inl.last_seen = Instant::now();
                }
                None => {
                    let drawn = seen.as_deref() == Some(key.as_str());
                    if inl.visible {
                        // scrolled partly out / covered: just hide, playback is never auto-paused (the user pauses in the player)
                        let _ = inl.view.set_visible(false);
                        inl.visible = false;
                    }
                    if drawn {
                        inl.last_seen = Instant::now();
                    }
                    if inl.last_seen.elapsed() > Duration::from_secs(4) {
                        *slot = None;
                        ACTIVE.with(|a| *a.borrow_mut() = None);
                    } else {
                        ctx.request_repaint_after(Duration::from_millis(500));
                    }
                }
            }
        });
    }
}
