use eframe::egui::{
    self, epaint::Mesh, pos2, vec2, Color32, FontData, FontDefinitions, FontFamily, FontId, LayerId, Painter, Rect, Rounding, Stroke,
    TextStyle,
};
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU8, Ordering::Relaxed};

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
        Color32::from_rgba_unmultiplied(22, 24, 48, 150)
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
        Color32::from_rgba_unmultiplied(20, 22, 46, 205)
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

/// Backdrop for the whole window (drawn first, below every panel). No-op outside glass mode.
pub fn paint_backdrop(ctx: &egui::Context) {
    if glass() {
        let p = ctx.layer_painter(LayerId::background());
        paint_glass_bg(&p, ctx.screen_rect(), col_accent());
    }
}

/// Bright 1px edge along the top and a faint one along the left, like light catching frosted glass.
pub fn glass_sheen(p: &Painter, r: Rect, radius: f32) {
    if !glass() {
        return;
    }
    let rad = radius.min(r.height() / 2.0).min(r.width() / 2.0);
    p.line_segment([r.left_top() + vec2(rad, 0.5), r.right_top() + vec2(-rad, 0.5)], Stroke::new(1.0, Color32::from_white_alpha(90)));
    p.line_segment([r.left_top() + vec2(0.5, rad), r.left_bottom() + vec2(0.5, -rad)], Stroke::new(1.0, Color32::from_white_alpha(28)));
}

// ---------- egui style ----------

/// Hardcoded app font (Minecraft Five (FontStruct)), embedded in the binary. Swap the file to change it.
const FONT_BYTES: &[u8] = include_bytes!("../assets/fonts/MinecraftFive.otf");

fn load_font(ctx: &egui::Context) {
    let mut fonts = FontDefinitions::default();
    fonts.font_data.insert("app".into(), FontData::from_static(FONT_BYTES).tweak(egui::FontTweak { scale: 0.78, ..Default::default() }));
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
    v.window_rounding = Rounding::same(16.0);
    v.window_stroke = Stroke::new(1.0, hover);
    v.selection.bg_fill = dim;
    v.selection.stroke = Stroke::new(1.0, TEXT);
    v.hyperlink_color = accent;
    let r = Rounding::same(12.0);
    v.widgets.noninteractive.rounding = r;
    v.widgets.inactive.rounding = r;
    v.widgets.hovered.rounding = r;
    v.widgets.active.rounding = r;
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
    ctx.style_mut(|s| {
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
