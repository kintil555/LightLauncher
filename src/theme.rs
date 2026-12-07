use eframe::egui::{
    self, epaint::Mesh, pos2, vec2, Color32, ColorImage, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, Painter, Rect, Stroke,
    TextStyle,
};
use eframe::egui_wgpu;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU8, Ordering::Relaxed};
use std::sync::{Arc, OnceLock};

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

/// Default app font: Inter (SIL OFL, see assets/fonts/Inter-license.txt), embedded in the binary.
const FONT_BYTES: &[u8] = include_bytes!("../assets/fonts/Inter-Regular.ttf");

fn load_font(ctx: &egui::Context) {
    let mut fonts = FontDefinitions::default();
    fonts.font_data.insert("app".into(), Arc::new(FontData::from_static(FONT_BYTES)));
    // Front of the list; egui's built-in fonts stay behind it as fallback for symbols/emoji Inter does not have.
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
static BACKDROP_READY: AtomicBool = AtomicBool::new(false);

/// Wallpaper the glass sits on (embedded; replace the file to change it).
const BACKDROP_BYTES: &[u8] = include_bytes!("../assets/glass_bg.jpg");
/// The wallpaper is dimmed on load so the light UI text stays readable on and behind the glass (1.0 = unchanged).
const BACKDROP_DIM: f32 = 0.86;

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
            blur: 22.0,
            refraction: 0.0,
            edge_width: 1.0,
            tint: Color32::from_rgba_unmultiplied(255, 255, 255, 12),
            brightness: 1.0,
            saturation: 1.15,
            specular: 0.2,
            border: 0.3,
            shadow: 0.0,
            ..base
        },
        GlassKind::Card => GlassStyle {
            blur: 14.0,
            refraction: 10.0,
            edge_width: 12.0,
            chromatic: 0.2,
            tint: Color32::from_rgba_unmultiplied(255, 255, 255, 10),
            brightness: 1.0,
            saturation: 1.15,
            specular: 0.5,
            border: 0.4,
            shadow: 0.2,
            shadow_radius: 14.0,
            shadow_offset: 4.0,
            ..base
        },
        GlassKind::Modal => GlassStyle {
            blur: 30.0,
            refraction: 8.0,
            edge_width: 12.0,
            chromatic: 0.1,
            tint: Color32::from_rgba_unmultiplied(0, 0, 0, 55),
            brightness: 1.0,
            saturation: 1.1,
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
        // Flat look gets the same diagonal gradient as the buttons: lighter top-left, slightly darker and
        // accent-tinted bottom-right. The shape is reserved first (below the frame stroke and content) and
        // filled once the final size is known.
        let base = if kind == GlassKind::Card { col_card() } else { col_panel() };
        let c0 = lerp(base, Color32::WHITE, 0.05);
        let c1 = lerp(lerp(base, col_bg(), 0.35), col_accent(), 0.07);
        let slot = ui.painter().add(egui::Shape::Noop);
        let out = egui::Frame::NONE
            .stroke(Stroke::new(1.0, lerp(col_card(), col_card_hover(), 0.7)))
            .corner_radius(CornerRadius::from(radius))
            .inner_margin(egui::Margin::same(margin))
            .show(ui, add);
        ui.painter().set(slot, crate::skinview::gradient_rrect_shape(out.response.rect, radius, c0, c1));
        out.inner
    }
}

/// A card on a page.
pub fn card_frame<R>(ui: &mut egui::Ui, radius: f32, margin: i8, add: impl FnOnce(&mut egui::Ui) -> R) -> R {
    surface_frame(ui, GlassKind::Card, radius, margin, add)
}

/// Dark dim layer behind a modal. Drawn in the Foreground order, and a layer shown for the first time lands on
/// top, so the scrim covers the dock and the app. It is deliberately not re-raised every frame: dropdowns
/// (combo boxes) opened inside a modal must stay above it. Returns true when the dim area was clicked
/// (ignored while a dropdown is open, so closing a dropdown does not close the modal).
///
/// egui keeps the layer order of hidden areas, and clicking the scrim (to dismiss) raises it above the modal
/// window. On the next open the scrim then covered the window. So every frame (unless a dropdown is open, which
/// must stay on top) the scrim is raised first and the modal window `win_id` right after it.
pub fn scrim(ctx: &egui::Context, key: impl std::hash::Hash + std::fmt::Debug, win_id: egui::Id) -> bool {
    let id = egui::Id::new(("scrim", key));
    if !egui::Popup::is_any_open(ctx) {
        ctx.move_to_top(egui::LayerId::new(egui::Order::Foreground, id));
        ctx.move_to_top(egui::LayerId::new(egui::Order::Foreground, win_id));
    }
    let screen = ctx.content_rect();
    let mut clicked = false;
    egui::Area::new(id).order(egui::Order::Foreground).fixed_pos(screen.min).show(ctx, |ui| {
        let r = ui.allocate_response(screen.size(), egui::Sense::click());
        ui.painter().rect_filled(screen, 0.0, Color32::from_black_alpha(160));
        clicked = r.clicked();
    });
    clicked && !egui::Popup::is_any_open(ctx)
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
    glass_window_ex(ctx, title, width, open, anchor, offset, true, add)
}

/// `glass_window` with control over outside-click / Esc dismissal. Pass `dismiss = false` while the window
/// shows something that must not vanish by accident (e.g. a sign-in code while the user is in the browser).
pub fn glass_window_ex<R>(
    ctx: &egui::Context,
    title: &str,
    width: Option<f32>,
    open: Option<&mut bool>,
    anchor: egui::Align2,
    offset: [f32; 2],
    dismiss: bool,
    add: impl FnOnce(&mut egui::Ui) -> R,
) -> Option<R> {
    // Centered windows are modals: dimmed backdrop, click outside or Esc closes, always above the dock.
    let modal = anchor == egui::Align2::CENTER_CENTER;
    let win_id = egui::Id::new(("glass_window", title));
    let mut open = open;
    let mut win = egui::Window::new(title).id(win_id).collapsible(false).resizable(false).anchor(anchor, offset);
    if modal {
        let clicked = scrim(ctx, ("glass_window", title), win_id);
        let esc = open.is_some() && !egui::Popup::is_any_open(ctx) && ctx.input(|i| i.key_pressed(egui::Key::Escape));
        if dismiss && (clicked || esc) {
            if let Some(o) = open.as_deref_mut() {
                *o = false;
                return None;
            }
        }
        win = win.order(egui::Order::Foreground);
    }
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
                    if has_close && crate::theme::btn_small(ui, "\u{2716}").clicked() {
                        *close = true;
                    }
                };
                if width.is_some() {
                    ui.horizontal(|ui| {
                        ui.label(egui::RichText::new(title).size(18.0).strong().color(col_accent()));
                        if has_close {
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                if crate::theme::btn_small(ui, "\u{2716}").clicked() {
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

/// Uploads the wallpaper once. Called at the start of a frame, never mid-frame (the previous texture is freed).
pub fn ensure_backdrop(ctx: &egui::Context) {
    let Some(rs) = RENDER_STATE.get() else { return };
    if BACKDROP_READY.swap(true, Relaxed) {
        return;
    }
    egui_glass::set_backdrop(ctx, rs, &wallpaper());
}

fn wallpaper() -> ColorImage {
    match image::load_from_memory(BACKDROP_BYTES) {
        Ok(img) => {
            let img = img.to_rgb8();
            let (w, h) = (img.width() as usize, img.height() as usize);
            let rgb: Vec<u8> = img.as_raw().iter().map(|v| (f32::from(*v) * BACKDROP_DIM) as u8).collect();
            ColorImage::from_rgb([w, h], &rgb)
        }
        Err(_) => ColorImage::filled([16, 16], Color32::from_rgb(40, 34, 70)),
    }
}

/// Draws the backdrop over the whole window (call first each frame, before any panel). No-op outside glass mode.
pub fn paint_backdrop(ui: &mut egui::Ui) {
    if glass() && RENDER_STATE.get().is_some() {
        ensure_backdrop(&ui.ctx().clone());
        let r = ui.ctx().content_rect();
        egui_glass::show_backdrop(ui, r);
    }
}

// ---------- button look ----------

/// Accent-style button body: diagonal gradient, dark at the top-left corner and bright at the bottom-right, with a
/// thin inner highlight rim and soft inner glow. `hover` (0..1) lifts the brightness.
pub fn paint_button(p: &Painter, rect: Rect, radius: f32, base: Color32, hover: f32) {
    paint_button_ex(p, rect, radius, base, hover, 0.42, 0.22);
}

/// Same look as `paint_button` with adjustable strength: `light` = brightness at the top-left corner,
/// `shade` = darkening at the bottom-right corner (both 0..1).
pub fn paint_button_ex(p: &Painter, rect: Rect, radius: f32, base: Color32, hover: f32, light0: f32, shade0: f32) {
    use egui::epaint::Vertex;
    const ROWS: usize = 16;
    let r = radius.min(rect.width() / 2.0).min(rect.height() / 2.0).max(0.0);
    let [br, bg, bb, _] = base.to_array();
    let base = [f32::from(br), f32::from(bg), f32::from(bb)];
    let (w, h) = (rect.width().max(1.0), rect.height().max(1.0));
    let color_at = |x: f32, y: f32| -> Color32 {
        // Position along the top-left -> bottom-right diagonal, 0..1 (linear, so row interpolation stays exact).
        // Dark at the top-left corner, bright at the bottom-right.
        let d = (((x - rect.left()) + (y - rect.top())) / (w + h)).clamp(0.0, 1.0);
        let light = light0 * d + 0.10 * hover;
        let shade = shade0 * (1.0 - d);
        let mut out = [0.0f32; 3];
        for k in 0..3 {
            let v = base[k] * (1.0 - shade);
            out[k] = (v + (255.0 - v) * light.min(0.6)).clamp(0.0, 255.0);
        }
        Color32::from_rgb(out[0] as u8, out[1] as u8, out[2] as u8)
    };
    let mut m = Mesh::default();
    for i in 0..=ROWS {
        let y = rect.top() + rect.height() * i as f32 / ROWS as f32;
        let d = if y < rect.top() + r {
            rect.top() + r - y
        } else if y > rect.bottom() - r {
            y - (rect.bottom() - r)
        } else {
            0.0
        };
        let dx = if r > 0.0 { r - (r * r - d * d).max(0.0).sqrt() } else { 0.0 };
        let (xl, xr) = (rect.left() + dx, rect.right() - dx);
        m.vertices.push(Vertex { pos: pos2(xl, y), uv: egui::epaint::WHITE_UV, color: color_at(xl, y) });
        m.vertices.push(Vertex { pos: pos2(xr, y), uv: egui::epaint::WHITE_UV, color: color_at(xr, y) });
    }
    for i in 0..ROWS as u32 {
        let a = i * 2;
        m.indices.extend_from_slice(&[a, a + 1, a + 3, a, a + 3, a + 2]);
    }
    p.add(egui::Shape::mesh(m));
    // Highlight, as in the usual CSS recipe (`inset 0 1px 0 rgba(255,255,255,.3)` + inner glow): thin and subtle.
    let inset = |n: f32| (r - n).max(0.0);
    // 1px dark outer edge so the bright rim reads against any background
    p.rect_stroke(rect, CornerRadius::from(r), Stroke::new(1.0, Color32::from_black_alpha(70)), egui::StrokeKind::Inside);
    // 1px bright inner rim all around, plus a fainter second ring as soft inner glow
    p.rect_stroke(rect.shrink(1.0), CornerRadius::from(inset(1.0)), Stroke::new(1.0, Color32::from_white_alpha(70)), egui::StrokeKind::Inside);
    p.rect_stroke(rect.shrink(2.0), CornerRadius::from(inset(2.0)), Stroke::new(1.0, Color32::from_white_alpha(20)), egui::StrokeKind::Inside);
    // fine specular line along the top edge
    let (x0, x1) = (rect.left() + r, rect.right() - r);
    if x1 > x0 {
        p.line_segment([pos2(x0, rect.top() + 1.5), pos2(x1, rect.top() + 1.5)], Stroke::new(1.0, Color32::from_white_alpha(55)));
    }
}

/// Soft drop shadow under a button / tile. Only drawn with the frosted glass look (the glass material
/// paints its own shadow, flat buttons need this one). Call before painting the shape itself.
pub fn glass_shadow(p: &Painter, rect: Rect, radius: f32, strength: f32) {
    if !glass() {
        return;
    }
    for i in 1..=5 {
        let e = i as f32 * 2.0;
        let a = (30.0 * strength * (6 - i) as f32 / 5.0).clamp(0.0, 255.0) as u8;
        p.rect_filled(rect.translate(vec2(0.0, 3.0)).expand(e), CornerRadius::from(radius + e), Color32::from_black_alpha(a));
    }
}

/// Tile / card background: frosted glass (with its shadow) in glass mode, a vertical gradient otherwise.
pub fn tile_bg(ui: &egui::Ui, rect: Rect, radius: f32, c0: Color32, c1: Color32) {
    if glass() {
        paint_glass(ui, rect, GlassKind::Card, radius);
        ui.painter().rect_filled(rect, CornerRadius::from(radius), c0.gamma_multiply(0.18));
    } else {
        crate::skinview::gradient_rrect(ui.painter(), rect, radius, c0, c1);
    }
}

// ---------- shared button widget ----------

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum BtnKind {
    /// Accent gradient.
    Primary,
    /// Neutral (frosted glass in glass mode).
    Soft,
    /// Solid red gradient.
    Danger,
    /// Neutral with red text.
    DangerSoft,
}

/// The launcher's one button: diagonal gradient, glossy edge highlight, shadow on glass.
/// `min` = minimum size (height is exact), `font` = text size.
pub fn button(ui: &mut egui::Ui, text: &str, kind: BtnKind, enabled: bool, min: egui::Vec2, font: f32) -> egui::Response {
    let fg = match kind {
        BtnKind::Primary => col_on_accent(),
        BtnKind::Danger => Color32::WHITE,
        BtnKind::DangerSoft => DANGER,
        BtnKind::Soft => TEXT,
    };
    let fg = if enabled { fg } else { fg.gamma_multiply(0.45) };
    // A leading download / upload symbol is drawn as a vector icon (the emoji glyphs render inconsistently).
    let (glyph, text) = split_glyph(text);
    let galley = ui.painter().layout_no_wrap(text.to_owned(), FontId::proportional(font), fg);
    let icon_w = if glyph.is_some() { font * 1.05 } else { 0.0 };
    let gap = if glyph.is_some() && !text.is_empty() { 7.0 } else { 0.0 };
    let content_w = icon_w + gap + galley.size().x;
    let size = vec2((content_w + 28.0).max(min.x), min.y);
    let (rect, resp) = ui.allocate_exact_size(size, if enabled { egui::Sense::click() } else { egui::Sense::hover() });
    let t = ui.ctx().animate_bool_with_time(resp.id, enabled && resp.hovered(), 0.12);
    let radius = (size.y * 0.4).min(12.0);
    match kind {
        BtnKind::Primary | BtnKind::Danger => {
            let base = if kind == BtnKind::Primary { col_accent() } else { DANGER };
            let base = if enabled { base } else { lerp(col_card_hover(), base, 0.3) };
            glass_shadow(ui.painter(), rect, radius, 1.0);
            paint_button(ui.painter(), rect, radius, base, t);
        }
        BtnKind::Soft | BtnKind::DangerSoft => {
            if glass() {
                paint_glass(ui, rect, GlassKind::Card, radius);
                if t > 0.0 {
                    ui.painter().rect_filled(rect, CornerRadius::from(radius), Color32::from_white_alpha((26.0 * t) as u8));
                }
            } else {
                paint_button_ex(ui.painter(), rect, radius, col_card_hover(), t, 0.16, 0.18);
            }
        }
    }
    let x0 = rect.center().x - content_w / 2.0;
    if let Some(g) = glyph {
        paint_glyph(ui.painter(), egui::pos2(x0 + icon_w / 2.0, rect.center().y), icon_w * 0.5, g, fg);
    }
    if !text.is_empty() {
        ui.painter().galley(egui::pos2(x0 + icon_w + gap, rect.center().y - galley.size().y / 2.0), galley, fg);
    }
    if enabled {
        resp.on_hover_cursor(egui::CursorIcon::PointingHand)
    } else {
        resp
    }
}

#[derive(Clone, Copy, PartialEq)]
pub enum Glyph {
    Download,
    Upload,
}

/// Splits a leading ⬇ / ⬆ / 📥 / 📤 symbol off a button label.
fn split_glyph(text: &str) -> (Option<Glyph>, &str) {
    for (g, pfx) in [(Glyph::Download, "⬇"), (Glyph::Download, "📥"), (Glyph::Upload, "⬆"), (Glyph::Upload, "📤")] {
        if let Some(rest) = text.strip_prefix(pfx) {
            return (Some(g), rest.trim_start_matches('\u{fe0f}').trim_start());
        }
    }
    (None, text)
}

/// Download (arrow into a tray) or upload (arrow out of a tray) icon, `half` = half the icon size.
pub fn paint_glyph(p: &egui::Painter, c: egui::Pos2, half: f32, g: Glyph, color: Color32) {
    let s = egui::Stroke::new((half * 0.22).max(1.6), color);
    let pt = |x: f32, y: f32| egui::pos2(c.x + x * half, c.y + y * half);
    let line = |pts: Vec<egui::Pos2>| {
        p.add(egui::Shape::line(pts, s));
    };
    // tray
    line(vec![pt(-0.85, 0.15), pt(-0.85, 0.8), pt(0.85, 0.8), pt(0.85, 0.15)]);
    match g {
        Glyph::Download => {
            line(vec![pt(0.0, -0.85), pt(0.0, 0.35)]);
            line(vec![pt(-0.5, -0.15), pt(0.0, 0.35), pt(0.5, -0.15)]);
        }
        Glyph::Upload => {
            line(vec![pt(0.0, 0.35), pt(0.0, -0.85)]);
            line(vec![pt(-0.5, -0.35), pt(0.0, -0.85), pt(0.5, -0.35)]);
        }
    }
}

/// Neutral button.
pub fn btn(ui: &mut egui::Ui, text: &str) -> egui::Response {
    button(ui, text, BtnKind::Soft, true, vec2(0.0, 30.0), 14.0)
}

/// Neutral button that can be disabled.
pub fn btn_en(ui: &mut egui::Ui, enabled: bool, text: &str) -> egui::Response {
    button(ui, text, BtnKind::Soft, enabled, vec2(0.0, 30.0), 14.0)
}

/// Compact neutral button.
pub fn btn_small(ui: &mut egui::Ui, text: &str) -> egui::Response {
    button(ui, text, BtnKind::Soft, true, vec2(0.0, 24.0), 12.5)
}
