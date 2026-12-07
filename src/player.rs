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
    let active = ACTIVE.with(|a| a.borrow().as_ref().map(|a| (a.key.clone(), a.url.clone())));
    #[cfg(windows)]
    win::sync(frame, ctx, active, placed);
    #[cfg(not(windows))]
    let _ = (frame, ctx, active, placed);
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

    struct Inline {
        key: String,
        // field order: the view is dropped before its context
        view: WebView,
        _context: WebContext,
        visible: bool,
        last_seen: Instant,
    }

    thread_local! {
        static INLINE: RefCell<Option<Inline>> = const { RefCell::new(None) };
    }

    fn bounds(ctx: &egui::Context, r: egui::Rect) -> wry::Rect {
        let ppp = ctx.pixels_per_point();
        wry::Rect {
            position: PhysicalPosition::new((r.min.x * ppp).round() as i32, (r.min.y * ppp).round() as i32).into(),
            size: PhysicalSize::new((r.width() * ppp).round().max(1.0) as u32, (r.height() * ppp).round().max(1.0) as u32).into(),
        }
    }

    pub fn sync(frame: &eframe::Frame, ctx: &egui::Context, active: Option<(String, String)>, placed: Option<(String, egui::Rect)>) {
        INLINE.with(|slot| {
            let mut slot = slot.borrow_mut();
            let Some((key, url)) = active else {
                *slot = None;
                return;
            };
            if slot.as_ref().map(|i| i.key != key).unwrap_or(false) {
                *slot = None;
            }
            let here = placed.filter(|(k, _)| *k == key).map(|(_, r)| r);
            if slot.is_none() {
                let Some(rect) = here else {
                    return;
                };
                let mut context = WebContext::new(Some(store::root().join("webview")));
                let built = WebViewBuilder::new_with_web_context(&mut context)
                    .with_url(url.clone())
                    .with_autoplay(true)
                    .with_bounds(bounds(ctx, rect))
                    .build_as_child(frame);
                match built {
                    Ok(view) => *slot = Some(Inline { key, view, _context: context, visible: true, last_seen: Instant::now() }),
                    Err(_) => {
                        // no WebView2 runtime: fall back to the browser
                        ACTIVE.with(|a| *a.borrow_mut() = None);
                        store::open_url(&url);
                    }
                }
                return;
            }
            let inl = slot.as_mut().unwrap();
            match here {
                Some(rect) => {
                    let _ = inl.view.set_bounds(bounds(ctx, rect));
                    if !inl.visible {
                        let _ = inl.view.set_visible(true);
                        inl.visible = true;
                    }
                    inl.last_seen = Instant::now();
                }
                None => {
                    if inl.visible {
                        // scrolled away, covered by a dialog or the page changed: pause and hide
                        let _ = inl.view.evaluate_script("window.lbCmd&&lbCmd('pauseVideo');var m=document.querySelector('video');if(m)m.pause();");
                        let _ = inl.view.set_visible(false);
                        inl.visible = false;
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
