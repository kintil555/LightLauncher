use eframe::egui::{
    self, epaint::Mesh, pos2, vec2, Color32, ColorImage, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, Painter, Rect, Stroke,
    TextStyle,
};
use eframe::egui_wgpu;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU8, Ordering::Relaxed};
use std::sync::{Arc, Mutex, OnceLock};

pub const TEXT: Color32 = Color32::from_rgb(236, 240, 245);
pub const MUTED: Color32 = Color32::from_rgb(150, 162, 176);
pub const DANGER: Color32 = Color32::from_rgb(255, 73, 110);

pub const PALETTE: [Color32; 6] = [
    Color32::from_rgb(120, 190, 255),
    Color32::from_rgb(150, 220, 200),
    Color32::from_rgb(190, 170, 255),
    Color32::from_rgb(255, 190, 150),
    Color32::from_rgb(255, 170, 190),
    Color32::from_rgb(200, 225, 140),
];

// ---------- user preferences (global, set from Settings > Preferences) ----------

/// Default accent (Modrinth brand green).
pub const DEFAULT_ACCENT: [u8; 3] = [27, 217, 106];

/// Accent presets offered in Preferences: (name, rgb).
pub const ACCENT_PRESETS: [(&str, [u8; 3]); 8] = [
    ("Green", DEFAULT_ACCENT),
    ("Blue", [74, 144, 255]),
    ("Purple", [168, 110, 255]),
    ("Pink", [255, 105, 180]),
    ("Red", [255, 82, 82]),
    ("Orange", [255, 152, 56]),
    ("Yellow", [250, 204, 21]),
    ("Cyan", [34, 211, 238]),
];

static ACCENT_RGB: AtomicU32 = AtomicU32::new(0x001B_D96A);
static GLASS: AtomicBool = AtomicBool::new(false);
static DOCK: AtomicU8 = AtomicU8::new(0);

pub fn set_accent(rgb: [u8; 3]) {
    ACCENT_RGB.store(u32::from_be_bytes([0, rgb[0], rgb[1], rgb[2]]), Relaxed);
}

pub fn accent_rgb() -> [u8; 3] {
    let b = ACCENT_RGB.load(Relaxed).to_be_bytes();
    [b[1], b[2], b[3]]
}

pub fn set_glass(on: bool) {
    GLASS.store(on, Relaxed);
}

/// True when the frosted glass look is active.
pub fn glass() -> bool {
    GLASS.load(Relaxed)
}

/// 0 = default dock, 1 = variant 1 (single capsule).
pub fn set_dock_variant(v: u8) {
    DOCK.store(v.min(1), Relaxed);
}

pub fn dock_variant() -> u8 {
    DOCK.load(Relaxed)
}

fn lerp(a: Color32, b: Color32, t: f32) -> Color32 {
    a.lerp_to_gamma(b, t)
}

pub fn col_accent() -> Color32 {
    let [r, g, b] = accent_rgb();
    Color32::from_rgb(r, g, b)
}

pub fn col_accent_dim() -> Color32 {
    lerp(col_accent(), Color32::BLACK, 0.2)
}

/// Text/icon colour on top of the accent: near-black on light accents, white on dark ones.
pub fn col_on_accent() -> Color32 {
    let [r, g, b] = accent_rgb();
    let lum = 0.2126 * r as f32 + 0.7152 * g as f32 + 0.0722 * b as f32;
    if lum > 120.0 {
        lerp(col_accent(), Color32::BLACK, 0.9)
    } else {
        Color32::WHITE
    }
}

/// Opaque base colour (also used as mix target).
pub fn col_bg() -> Color32 {
    if glass() {
        Color32::from_rgb(16, 18, 36)
    } else {
        Color32::from_rgb(22, 24, 28)
    }
}

pub fn col_panel() -> Color32 {
    if glass() {
        Color32::from_white_alpha(18)
    } else {
        Color32::from_rgb(29, 31, 35)
    }
}

pub fn col_card() -> Color32 {
    if glass() {
        Color32::from_white_alpha(20)
    } else {
        Color32::from_rgb(39, 41, 46)
    }
}

pub fn col_card_hover() -> Color32 {
    if glass() {
        Color32::from_white_alpha(42)
    } else {
        Color32::from_rgb(52, 54, 60)
    }
}

/// Fill for full-window panels: transparent in glass mode so the backdrop shows through.
pub fn surface() -> Color32 {
    if glass() {
        Color32::TRANSPARENT
    } else {
        col_bg()
    }
}

/// Fill for modal windows.
pub fn modal_fill() -> Color32 {
    if glass() {
        Color32::from_rgba_unmultiplied(16, 18, 30, 200)
    } else {
        col_bg()
    }
}

// ---------- glass painting ----------

fn blob(p: &Painter, center: egui::Pos2, radius: f32, c: Color32) {
    const N: u32 = 48;
    let mut m = Mesh::default();
    m.colored_vertex(center, c);
    for i in 0..N {
        let a = i as f32 / N as f32 * std::f32::consts::TAU;
        m.colored_vertex(center + vec2(a.cos(), a.sin()) * radius, Color32::TRANSPARENT);
    }
    for i in 0..N {
        m.add_triangle(0, 1 + i, 1 + (i + 1) % N);
    }
    p.add(egui::Shape::mesh(m));
}

/// Colourful soft backdrop that frosted panels sit on: dark gradient plus large blurred colour blobs.
pub fn paint_glass_bg(p: &Painter, r: Rect, accent: Color32) {
    let p = p.with_clip_rect(r);
    let (top, bot) = (Color32::from_rgb(28, 24, 70), Color32::from_rgb(8, 24, 52));
    let mut m = Mesh::default();
    m.colored_vertex(r.left_top(), top);
    m.colored_vertex(r.right_top(), lerp(top, bot, 0.5));
    m.colored_vertex(r.right_bottom(), bot);
    m.colored_vertex(r.left_bottom(), lerp(top, bot, 0.5));
    m.add_triangle(0, 1, 2);
    m.add_triangle(0, 2, 3);
    p.add(egui::Shape::mesh(m));
    let s = r.width().max(r.height());
    blob(&p, pos2(r.left() + r.width() * 0.18, r.top() + r.height() * 0.25), s * 0.42, accent.gamma_multiply(0.55));
    blob(&p, pos2(r.left() + r.width() * 0.82, r.top() + r.height() * 0.15), s * 0.36, Color32::from_rgb(150, 90, 255).gamma_multiply(0.5));
    blob(&p, pos2(r.left() + r.width() * 0.6, r.bottom() - r.height() * 0.1), s * 0.45, Color32::from_rgb(40, 150, 255).gamma_multiply(0.45));
}

// ---------- egui style ----------

/// Hardcoded app font (Minecraft Five (FontStruct)), embedded in the binary. Swap the file to change it.
const FONT_BYTES: &[u8] = include_bytes!("../assets/fonts/MinecraftFive.otf");

fn load_font(ctx: &egui::Context) {
    let mut fonts = FontDefinitions::default();
    fonts.font_data.insert("app".into(), Arc::new(FontData::from_static(FONT_BYTES).tweak(egui::FontTweak { scale: 0.78, ..Default::default() })));
    // Front of the list; egui's built-in fonts stay behind it as fallback for symbols/emoji.
    for fam in [FontFamily::Proportional, FontFamily::Monospace] {
        if let Some(list) = fonts.families.get_mut(&fam) {
            list.insert(0, "app".into());
        }
    }
    ctx.set_fonts(fonts);
}

/// One-time setup: font + style.
pub fn apply(ctx: &egui::Context) {
    load_font(ctx);
    restyle(ctx);
}

/// Rebuild visuals from the current preferences (call after changing accent / look).
pub fn restyle(ctx: &egui::Context) {
    let (accent, dim, card, hover) = (col_accent(), col_accent_dim(), col_card(), col_card_hover());
    let mut v = egui::Visuals::dark();
    v.panel_fill = surface();
    v.window_fill = if glass() { modal_fill() } else { col_panel() };
    v.extreme_bg_color = if glass() { Color32::from_black_alpha(90) } else { Color32::from_rgb(14, 15, 18) };
    v.window_corner_radius = CornerRadius::same(16);
    v.window_stroke = Stroke::new(1.0, hover);
    v.selection.bg_fill = dim;
    v.selection.stroke = Stroke::new(1.0, TEXT);
    v.hyperlink_color = accent;
    let r = CornerRadius::same(12);
    v.widgets.noninteractive.corner_radius = r;
    v.widgets.inactive.corner_radius = r;
    v.widgets.hovered.corner_radius = r;
    v.widgets.active.corner_radius = r;
    v.widgets.noninteractive.fg_stroke = Stroke::new(1.0, TEXT);
    v.widgets.inactive.fg_stroke = Stroke::new(1.0, TEXT);
    v.widgets.hovered.fg_stroke = Stroke::new(1.0, Color32::WHITE);
    v.widgets.active.fg_stroke = Stroke::new(1.0, Color32::WHITE); // also drives RichText::strong()
    v.widgets.noninteractive.bg_fill = col_panel();
    v.widgets.inactive.bg_fill = card;
    v.widgets.inactive.weak_bg_fill = card;
    v.widgets.hovered.bg_fill = hover;
    v.widgets.hovered.weak_bg_fill = hover;
    v.widgets.hovered.bg_stroke = Stroke::new(1.0, dim);
    v.widgets.inactive.bg_stroke = Stroke::new(1.0, hover);
    v.widgets.noninteractive.bg_stroke = Stroke::new(1.0, hover);
    v.widgets.active.bg_fill = accent;
    v.widgets.active.weak_bg_fill = accent;
    if glass() {
        v.popup_shadow.color = Color32::from_black_alpha(90);
        v.window_shadow.color = Color32::from_black_alpha(110);
    }
    ctx.set_visuals(v);
    ctx.global_style_mut(|s| {
        s.spacing.item_spacing = egui::vec2(10.0, 12.0);
        s.spacing.interact_size.y = 30.0;
        s.spacing.scroll.bar_width = 8.0;
        s.spacing.button_padding = egui::vec2(11.0, 5.0);
        s.text_styles.insert(TextStyle::Heading, FontId::proportional(26.0));
        s.text_styles.insert(TextStyle::Body, FontId::proportional(14.0));
        s.text_styles.insert(TextStyle::Button, FontId::proportional(14.0));
        s.text_styles.insert(TextStyle::Small, FontId::proportional(12.0));
        s.text_styles.insert(TextStyle::Monospace, FontId::monospace(14.0));
    });
}

// ---------- frosted glass (egui_glass) ----------
//
// egui paints in a single pass, so panels cannot sample what is already on screen. egui_glass solves this
// on the GPU: we register one backdrop image (a procedural scene tinted by the accent colour), draw it
// behind everything, and every glass surface refracts, blurs and tints that same image at its own screen
// position. The scene is only re-uploaded when the accent colour changes.

use egui_glass::GlassStyle;

static RENDER_STATE: OnceLock<egui_wgpu::RenderState> = OnceLock::new();
static BACKDROP_ACCENT: Mutex<Option<[u8; 3]>> = Mutex::new(None);

/// Which kind of glass surface to paint.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum GlassKind {
    /// Full-width bars (title bar, dock): flat frosted sheet, no rounded corners.
    Bar,
    /// Cards and tiles on pages.
    Card,
    /// Modal windows: heavier frost and tint so text stays readable over busy content.
    Modal,
}

/// Material for a surface of `kind` with the given corner radius.
pub fn glass_style(kind: GlassKind, radius: f32) -> GlassStyle {
    let base = GlassStyle::panel_dark().with_corner_radius(radius);
    match kind {
        GlassKind::Bar => GlassStyle {
            blur: 34.0,
            refraction: 0.0,
            edge_width: 1.0,
            tint: Color32::from_rgba_unmultiplied(255, 255, 255, 26),
            brightness: 1.0,
            saturation: 1.35,
            specular: 0.2,
            border: 0.3,
            shadow: 0.0,
            ..base
        },
        GlassKind::Card => GlassStyle {
            blur: 22.0,
            refraction: 9.0,
            edge_width: 12.0,
            chromatic: 0.18,
            tint: Color32::from_rgba_unmultiplied(255, 255, 255, 22),
            brightness: 1.0,
            saturation: 1.4,
            specular: 0.5,
            border: 0.4,
            shadow: 0.2,
            shadow_radius: 14.0,
            shadow_offset: 4.0,
            ..base
        },
        GlassKind::Modal => GlassStyle {
            blur: 44.0,
            refraction: 8.0,
            edge_width: 12.0,
            chromatic: 0.1,
            tint: Color32::from_rgba_unmultiplied(255, 255, 255, 30),
            brightness: 0.92,
            saturation: 1.3,
            specular: 0.4,
            border: 0.38,
            shadow: 0.35,
            shadow_radius: 26.0,
            shadow_offset: 8.0,
            ..base
        },
    }
}

/// Paints a glass surface filling `rect`. Call it before the content that sits on top.
pub fn paint_glass(ui: &egui::Ui, rect: Rect, kind: GlassKind, radius: f32) {
    egui_glass::paint_glass(ui, rect, &glass_style(kind, radius));
}

/// A framed surface: frosted glass of `kind` in glass mode, a flat rounded frame otherwise. `margin` is the inner padding.
pub fn surface_frame<R>(ui: &mut egui::Ui, kind: GlassKind, radius: f32, margin: i8, add: impl FnOnce(&mut egui::Ui) -> R) -> R {
    if glass() {
        egui_glass::Glass::new(glass_style(kind, radius)).inner_margin(egui::Margin::same(margin)).preserve_theme(true).show(ui, add).inner
    } else {
        let fill = if kind == GlassKind::Card { col_card() } else { col_panel() };
        egui::Frame::NONE
            .fill(fill)
            .stroke(Stroke::new(1.0, lerp(col_card(), col_card_hover(), 0.7)))
            .corner_radius(CornerRadius::from(radius))
            .inner_margin(egui::Margin::same(margin))
            .show(ui, add)
            .inner
    }
}

/// A card on a page.
pub fn card_frame<R>(ui: &mut egui::Ui, radius: f32, margin: i8, add: impl FnOnce(&mut egui::Ui) -> R) -> R {
    surface_frame(ui, GlassKind::Card, radius, margin, add)
}

/// A modal window. In glass mode the whole window (title row included) is one frosted plate; otherwise a normal
/// egui window. `width` fixes the content width; `open` adds a close button and is cleared when it is pressed.
pub fn glass_window<R>(
    ctx: &egui::Context,
    title: &str,
    width: Option<f32>,
    open: Option<&mut bool>,
    anchor: egui::Align2,
    offset: [f32; 2],
    add: impl FnOnce(&mut egui::Ui) -> R,
) -> Option<R> {
    let mut win = egui::Window::new(title).collapsible(false).resizable(false).anchor(anchor, offset);
    if !glass() {
        if let Some(o) = open {
            win = win.open(o);
        }
        return win.show(ctx, add).and_then(|r| r.inner);
    }
    let has_close = open.is_some();
    let mut close = false;
    let out = win.title_bar(false).frame(egui::Frame::NONE).show(ctx, |ui| {
        egui_glass::Glass::new(glass_style(GlassKind::Modal, 16.0))
            .inner_margin(egui::Margin::same(18))
            .preserve_theme(true)
            .show(ui, |ui| {
                if let Some(w) = width {
                    ui.set_width(w);
                }
                let header = |ui: &mut egui::Ui, close: &mut bool| {
                    ui.label(egui::RichText::new(title).size(18.0).strong().color(col_accent()));
                    if has_close && ui.small_button("\u{2715}").clicked() {
                        *close = true;
                    }
                };
                if width.is_some() {
                    ui.horizontal(|ui| {
                        ui.label(egui::RichText::new(title).size(18.0).strong().color(col_accent()));
                        if has_close {
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                if ui.small_button("\u{2715}").clicked() {
                                    close = true;
                                }
                            });
                        }
                    });
                } else {
                    ui.horizontal(|ui| header(ui, &mut close));
                }
                ui.add_space(6.0);
                add(ui)
            })
            .inner
    });
    if close {
        if let Some(o) = open {
            *o = false;
        }
    }
    out.and_then(|r| r.inner)
}

/// Keeps the wgpu render state so the backdrop can be re-uploaded when the accent changes. Call once at start-up.
pub fn init_glass(cc: &eframe::CreationContext<'_>) {
    if let Some(rs) = cc.wgpu_render_state.as_ref() {
        egui_glass::init(rs, 1);
        let _ = RENDER_STATE.set(rs.clone());
        ensure_backdrop(&cc.egui_ctx);
    }
}

/// Uploads the backdrop scene for the current accent if it is not the one already on the GPU.
pub fn ensure_backdrop(ctx: &egui::Context) {
    let Some(rs) = RENDER_STATE.get() else { return };
    let acc = accent_rgb();
    let mut cur = BACKDROP_ACCENT.lock().unwrap();
    if *cur == Some(acc) {
        return;
    }
    let (w, h) = (480usize, 270usize);
    egui_glass::set_backdrop(ctx, rs, &scene_image(w, h, acc));
    *cur = Some(acc);
}

/// Draws the backdrop over the whole window (call first each frame, before any panel). No-op outside glass mode.
pub fn paint_backdrop(ui: &mut egui::Ui) {
    if glass() && RENDER_STATE.get().is_some() {
        ensure_backdrop(&ui.ctx().clone());
        let r = ui.ctx().content_rect();
        egui_glass::show_backdrop(ui, r);
    }
}

fn smooth(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// The scene frosted glass sits on: dark gradient, large soft glows and a few lit orbs (so refraction and blur are visible).
fn scene_image(w: usize, h: usize, acc: [u8; 3]) -> ColorImage {
    let (wf, hf) = (w as f32, h as f32);
    let top = [52.0, 44.0, 130.0];
    let bot = [18.0, 52.0, 110.0];
    let accf = [acc[0] as f32, acc[1] as f32, acc[2] as f32];
    let glows: [(f32, f32, f32, [f32; 3]); 3] = [
        (0.18, 0.25, 0.75, accf),
        (0.82, 0.15, 0.62, [150.0, 90.0, 255.0]),
        (0.60, 0.92, 0.78, [40.0, 150.0, 255.0]),
    ];
    let orbs: [(f32, f32, f32, [f32; 3]); 3] = [
        (0.17, 0.34, 0.19, accf),
        (0.84, 0.26, 0.11, [170.0, 110.0, 255.0]),
        (0.66, 0.84, 0.15, [60.0, 170.0, 255.0]),
    ];
    let light = {
        let (x, y, z) = (-0.45f32, -0.55f32, 0.70f32);
        let n = (x * x + y * y + z * z).sqrt();
        (x / n, y / n, z / n)
    };
    let mut rgb = Vec::with_capacity(w * h * 3);
    for y in 0..h {
        for x in 0..w {
            let t = (x as f32 / wf + y as f32 / hf) * 0.5;
            let mut c = [top[0] + (bot[0] - top[0]) * t, top[1] + (bot[1] - top[1]) * t, top[2] + (bot[2] - top[2]) * t];
            let (px, py) = (x as f32, y as f32);
            for (gx, gy, gr, gc) in glows {
                let d = ((px - gx * wf).powi(2) + (py - gy * hf).powi(2)).sqrt() / (gr * hf);
                let a = (1.0 - d).clamp(0.0, 1.0);
                let a = a * a * 0.55;
                for k in 0..3 {
                    c[k] += (gc[k] - c[k]) * a;
                }
            }
            for (ox, oy, or, oc) in orbs {
                let r = or * hf;
                let (dx, dy) = (px - ox * wf, py - oy * hf);
                let d = (dx * dx + dy * dy).sqrt() / r;
                if d < 1.0 + 1.5 / r {
                    let cover = smooth(1.0 + 1.0 / r, 1.0 - 1.0 / r, d);
                    let dd = d.min(1.0);
                    let nz = (1.0 - dd * dd).sqrt();
                    let diff = ((dx / r) * light.0 + (dy / r) * light.1 + nz * light.2).max(0.0);
                    let spec = diff.powf(28.0) * 0.45;
                    for k in 0..3 {
                        let lit = oc[k] * (0.26 + 0.82 * diff) + 255.0 * spec;
                        c[k] += (lit.min(255.0) - c[k]) * cover;
                    }
                }
            }
            rgb.extend(c.map(|v| v.clamp(0.0, 255.0) as u8));
        }
    }
    ColorImage::from_rgb([w, h], &rgb)
}
