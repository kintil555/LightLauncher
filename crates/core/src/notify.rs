//! UI-agnostic "something changed, redraw / emit an event" callback.
//! egui passes `move || ctx.request_repaint()`; Tauri passes a closure that emits an event.
use std::sync::Arc;

#[derive(Clone)]
pub struct Notify(Arc<dyn Fn() + Send + Sync>);

impl Notify {
    pub fn new(f: impl Fn() + Send + Sync + 'static) -> Self {
        Notify(Arc::new(f))
    }

    /// Callback that does nothing (tests, headless use).
    pub fn none() -> Self {
        Notify::new(|| {})
    }

    pub fn request_repaint(&self) {
        (self.0)()
    }
}
