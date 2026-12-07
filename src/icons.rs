//! Async icon cache: downloads / extracts an image on a worker thread, decodes it to a small
//! texture and hands it back on a later frame.
use eframe::egui::{self, ColorImage, TextureHandle, TextureOptions};
use std::collections::{HashMap, VecDeque};
use std::io::Read;
use std::sync::{Arc, Mutex};

const MAX_ACTIVE: usize = 6;
const ICON_PX: u32 = 96;
/// Decoded textures kept; the oldest are dropped (freeing GPU memory) and reload on demand.
const MAX_READY: usize = 300;

enum State {
    Loading,
    Ready(TextureHandle),
    Failed,
}

#[derive(Default)]
struct Inner {
    map: HashMap<String, State>,
    /// Keys of Ready textures, oldest first.
    order: VecDeque<String>,
    active: usize,
}

#[derive(Clone, Default)]
pub struct Icons {
    inner: Arc<Mutex<Inner>>,
}

fn decode(bytes: &[u8], px: u32) -> Result<ColorImage, String> {
    let img = image::load_from_memory(bytes).map_err(|e| e.to_string())?;
    let img = if img.width().max(img.height()) > px || px == ICON_PX {
        img.resize(px, px, image::imageops::FilterType::Triangle)
    } else {
        img
    }
    .to_rgba8();
    let size = [img.width() as usize, img.height() as usize];
    Ok(ColorImage::from_rgba_unmultiplied(size, img.as_raw()))
}

fn download(url: &str) -> Result<Vec<u8>, String> {
    if !url.starts_with("https://") {
        return Err("icon url must be https".into());
    }
    let resp = ureq::get(url)
        .set("User-Agent", "kintil555/EmeraldLauncher/0.2")
        .call()
        .map_err(|e| e.to_string())?;
    let mut buf = Vec::new();
    resp.into_reader().take(8_000_000).read_to_end(&mut buf).map_err(|e| e.to_string())?;
    Ok(buf)
}

impl Icons {
    /// Texture for `key`, or None while loading / on failure. `load` runs once, on a worker thread.
    pub fn get(
        &self,
        ctx: &egui::Context,
        key: &str,
        load: impl FnOnce() -> Result<Vec<u8>, String> + Send + 'static,
    ) -> Option<TextureHandle> {
        self.get_px(ctx, key, ICON_PX, load)
    }

    /// Like `get`, but keeps images up to `px` on the longest side (for description pictures).
    pub fn get_px(
        &self,
        ctx: &egui::Context,
        key: &str,
        px: u32,
        load: impl FnOnce() -> Result<Vec<u8>, String> + Send + 'static,
    ) -> Option<TextureHandle> {
        {
            let mut g = self.inner.lock().unwrap();
            match g.map.get(key) {
                Some(State::Ready(t)) => return Some(t.clone()),
                Some(State::Loading) | Some(State::Failed) => return None,
                None => {}
            }
            if g.active >= MAX_ACTIVE {
                ctx.request_repaint();
                return None;
            }
            g.active += 1;
            g.map.insert(key.to_string(), State::Loading);
        }
        let (me, ctx, key) = (self.clone(), ctx.clone(), key.to_string());
        std::thread::spawn(move || {
            let st = match load().and_then(|b| decode(&b, px)) {
                Ok(img) => State::Ready(ctx.load_texture(format!("icon-{key}"), img, TextureOptions::LINEAR)),
                Err(_) => State::Failed,
            };
            {
                let mut g = me.inner.lock().unwrap();
                if matches!(st, State::Ready(_)) {
                    g.order.push_back(key.clone());
                    while g.order.len() > MAX_READY {
                        if let Some(old) = g.order.pop_front() {
                            g.map.remove(&old);
                        }
                    }
                }
                g.map.insert(key, st);
                g.active -= 1;
            }
            ctx.request_repaint();
        });
        None
    }

    /// Picture from a remote https url, up to `px` pixels wide/high.
    pub fn url_px(&self, ctx: &egui::Context, url: &str, px: u32) -> Option<TextureHandle> {
        if !url.starts_with("https://") {
            return None;
        }
        let u = url.to_string();
        self.get_px(ctx, &format!("{px}|{url}"), px, move || download(&u))
    }

    /// Icon from a remote https url (empty url = none).
    pub fn url(&self, ctx: &egui::Context, url: &str) -> Option<TextureHandle> {
        if url.is_empty() {
            return None;
        }
        let u = url.to_string();
        self.get(ctx, url, move || download(&u))
    }
}

/// Loader / vanilla logo as a texture (embedded PNGs, created once per context).
pub fn loader_icon(ctx: &egui::Context, loader: &str) -> TextureHandle {
    let (key, bytes): (&str, &[u8]) = match loader.to_lowercase().as_str() {
        "fabric" => ("fabric", include_bytes!("../assets/loaders/fabric.png")),
        "forge" => ("forge", include_bytes!("../assets/loaders/forge.png")),
        "neoforge" => ("neoforge", include_bytes!("../assets/loaders/neoforge.png")),
        "quilt" => ("quilt", include_bytes!("../assets/loaders/quilt.png")),
        _ => ("vanilla", include_bytes!("../assets/loaders/vanilla.png")),
    };
    let id = egui::Id::new(("loader_icon", key));
    if let Some(t) = ctx.data(|d| d.get_temp::<TextureHandle>(id)) {
        return t;
    }
    let img = decode(bytes, 64).unwrap_or_else(|_| ColorImage::filled([4, 4], egui::Color32::GRAY));
    let tex = ctx.load_texture(format!("loader_{key}"), img, TextureOptions::LINEAR);
    ctx.data_mut(|d| d.insert_temp(id, tex.clone()));
    tex
}

/// EmeraldLauncher logo for the title bar (embedded PNG, created once per context).
pub fn app_logo(ctx: &egui::Context) -> TextureHandle {
    let id = egui::Id::new("app_logo");
    if let Some(t) = ctx.data(|d| d.get_temp::<TextureHandle>(id)) {
        return t;
    }
    let img = decode(include_bytes!("../assets/icon.png"), 128).unwrap_or_else(|_| ColorImage::filled([4, 4], egui::Color32::GRAY));
    let tex = ctx.load_texture("app_logo", img, TextureOptions::LINEAR);
    ctx.data_mut(|d| d.insert_temp(id, tex.clone()));
    tex
}
