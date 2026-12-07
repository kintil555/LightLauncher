//! In-app video player: a dedicated window that plays the video page with the system WebView
//! (WebView2 on Windows). Platforms without WebView support fall back to the browser.
use crate::store;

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
