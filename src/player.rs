//! In-app video player: a dedicated window that plays the video page with the system WebView
//! (WebView2 on Windows). Platforms without WebView support fall back to the browser.
use crate::store;

/// Plays a YouTube video by id. On Windows it goes through a tiny loopback page that embeds the official
/// player: YouTube refuses embeds that arrive without a valid `Referer` (error 153, the same problem the
/// Modrinth app ran into), and a page served from 127.0.0.1 supplies one. Elsewhere the browser is used.
pub fn play_youtube(id: &str, title: &str) {
    #[cfg(windows)]
    {
        if let Some(url) = win::embed_url(id) {
            win::open(url, title.to_string());
            return;
        }
        win::open(format!("https://www.youtube.com/watch?v={id}"), title.to_string());
    }
    #[cfg(not(windows))]
    {
        let _ = title;
        store::open_url(&format!("https://www.youtube.com/watch?v={id}"));
    }
}

/// Opens `url` in the player window. Falls back to the default browser when no WebView is available.
pub fn play(url: &str, title: &str) {
    #[cfg(windows)]
    win::open(url.to_string(), title.to_string());
    #[cfg(not(windows))]
    {
        let _ = title;
        store::open_url(url);
    }
}

#[cfg(windows)]
mod win {
    use crate::store;
    use tao::dpi::LogicalSize;
    use tao::event::{Event, WindowEvent};
    use tao::event_loop::{ControlFlow, EventLoopBuilder};
    use tao::platform::run_return::EventLoopExtRunReturn;
    use tao::platform::windows::{EventLoopBuilderExtWindows, WindowBuilderExtWindows};
    use tao::window::WindowBuilder;
    use wry::{WebContext, WebViewBuilder};

    use std::io::{BufRead, BufReader, Write};
    use std::net::{TcpListener, TcpStream};
    use std::sync::OnceLock;
    use std::time::Duration;

    static PORT: OnceLock<Option<u16>> = OnceLock::new();

    fn valid_id(id: &str) -> bool {
        !id.is_empty() && id.len() <= 32 && id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
    }

    /// `http://127.0.0.1:<port>/embed/<id>`; the loopback server is started on first use.
    pub fn embed_url(id: &str) -> Option<String> {
        if !valid_id(id) {
            return None;
        }
        let port = (*PORT.get_or_init(|| {
            let listener = TcpListener::bind("127.0.0.1:0").ok()?;
            let port = listener.local_addr().ok()?.port();
            std::thread::spawn(move || {
                for stream in listener.incoming().flatten() {
                    serve(stream);
                }
            });
            Some(port)
        }))?;
        Some(format!("http://127.0.0.1:{port}/embed/{id}"))
    }

    fn serve(mut stream: TcpStream) {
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
                     <style>html,body{{margin:0;height:100%;background:#000}}iframe{{position:fixed;inset:0;width:100%;height:100%;border:0}}</style></head>\
                     <body><iframe src=\"https://www.youtube.com/embed/{id}?autoplay=1&rel=0\" \
                     allow=\"autoplay; encrypted-media; picture-in-picture; fullscreen\" allowfullscreen \
                     referrerpolicy=\"strict-origin-when-cross-origin\"></iframe></body></html>"
                ),
            ),
            None => ("404 Not Found", String::new()),
        };
        let head = format!("HTTP/1.1 {status}\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n", body.len());
        let _ = stream.write_all(head.as_bytes());
        let _ = stream.write_all(body.as_bytes());
    }

    /// Runs its own event loop on a worker thread so the launcher UI keeps running. `run_return` is used
    /// so closing the player does not end the whole process. A panic in the player falls back to the
    /// browser instead of taking the launcher down.
    pub fn open(url: String, title: String) {
        std::thread::spawn(move || {
            let fallback = url.clone();
            if std::panic::catch_unwind(move || run(url, title)).is_err() {
                store::open_url(&fallback);
            }
        });
    }

    fn run(url: String, title: String) {
        {
            let mut builder = EventLoopBuilder::new();
            builder.with_any_thread(true);
            let mut event_loop = builder.build();
            // eframe's winit registers the window class "Window Class" too. Sharing it makes the player window
            // use winit's window procedure and crash, so tao gets a class name of its own.
            let window = WindowBuilder::new()
                .with_window_classname("EmeraldLauncherPlayerWindow")
                .with_title(title)
                .with_inner_size(LogicalSize::new(1000.0, 620.0))
                .build(&event_loop);
            let Ok(window) = window else {
                store::open_url(&url);
                return;
            };
            let mut context = WebContext::new(Some(store::root().join("webview")));
            let webview = WebViewBuilder::new_with_web_context(&mut context).with_url(url.clone()).with_autoplay(true).build(&window);
            let Ok(_webview) = webview else {
                store::open_url(&url);
                return;
            };
            event_loop.run_return(move |event, _, flow| {
                *flow = ControlFlow::Wait;
                if let Event::WindowEvent { event: WindowEvent::CloseRequested, .. } = event {
                    *flow = ControlFlow::Exit;
                }
            });
        }
    }
}
