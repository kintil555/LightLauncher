use eframe::egui::{
    self, epaint::Mesh, pos2, vec2, Color32, ColorImage, FontData, FontDefinitions, FontFamily, FontId, LayerId, Painter, Rect, Rounding,
    Shape, Stroke, TextStyle, TextureHandle, TextureOptions,
};
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU8, Ordering::Relaxed};
use std::sync::{Arc, Mutex};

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
        let sc = ctx.screen_rect();
        let g = glass_tex(ctx);
        ctx.layer_painter(LayerId::background()).image(g.sharp.id(), sc, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE);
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

// ---------- frosted glass: scene textures + plates ----------
//
// egui cannot sample what it already drew, so the backdrop is a known procedural scene (gradient, glows
// and shaded orbs). It is rendered once as a sharp texture and once Gaussian-blurred. Every glass plate
// shows the blurred texture at the same screen position, which is exactly what a real backdrop blur of
// that scene would give, then adds tint, an angle-dependent rim and a top highlight.

struct GlassTex {
    key: (u32, u32, [u8; 3]),
    sharp: TextureHandle,
    blur: TextureHandle,
}

static GLASS_CACHE: Mutex<Option<Arc<GlassTex>>> = Mutex::new(None);

fn smooth(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Sharp scene as linear-ish RGB floats (0..255), size w x h.
fn render_scene(w: usize, h: usize, acc: [u8; 3]) -> Vec<[f32; 3]> {
    let (wf, hf) = (w as f32, h as f32);
    let top = [28.0, 22.0, 72.0];
    let bot = [8.0, 24.0, 52.0];
    let accf = [acc[0] as f32, acc[1] as f32, acc[2] as f32];
    // (cx, cy, radius (fraction of height), colour, is_orb)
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
    let mut out = vec![[0.0f32; 3]; w * h];
    for y in 0..h {
        for x in 0..w {
            let (u, v) = (x as f32 / wf, y as f32 / hf);
            let t = (u + v) * 0.5;
            let mut c = [top[0] + (bot[0] - top[0]) * t, top[1] + (bot[1] - top[1]) * t, top[2] + (bot[2] - top[2]) * t];
            let (px, py) = (x as f32, y as f32);
            for (gx, gy, gr, gc) in glows {
                let d = (((px - gx * wf).powi(2) + (py - gy * hf).powi(2)).sqrt()) / (gr * hf);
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
                    let (nx, ny) = (dx / r, dy / r);
                    let diff = (nx * light.0 + ny * light.1 + nz * light.2).max(0.0);
                    let spec = diff.powf(28.0) * 0.45;
                    for k in 0..3 {
                        let lit = oc[k] * (0.26 + 0.82 * diff) + 255.0 * spec;
                        c[k] += (lit.min(255.0) - c[k]) * cover;
                    }
                }
            }
            out[y * w + x] = c;
        }
    }
    out
}

fn box_blur(src: &[[f32; 3]], w: usize, h: usize, rad: usize) -> Vec<[f32; 3]> {
    let mut a = src.to_vec();
    let mut b = vec![[0.0f32; 3]; w * h];
    for _ in 0..3 {
        // horizontal
        for y in 0..h {
            for x in 0..w {
                let (lo, hi) = (x.saturating_sub(rad), (x + rad).min(w - 1));
                let mut acc = [0.0f32; 3];
                for xi in lo..=hi {
                    for k in 0..3 {
                        acc[k] += a[y * w + xi][k];
                    }
                }
                let n = (hi - lo + 1) as f32;
                b[y * w + x] = [acc[0] / n, acc[1] / n, acc[2] / n];
            }
        }
        // vertical
        for y in 0..h {
            let (lo, hi) = (y.saturating_sub(rad), (y + rad).min(h - 1));
            let n = (hi - lo + 1) as f32;
            for x in 0..w {
                let mut acc = [0.0f32; 3];
                for yi in lo..=hi {
                    for k in 0..3 {
                        acc[k] += b[yi * w + x][k];
                    }
                }
                a[y * w + x] = [acc[0] / n, acc[1] / n, acc[2] / n];
            }
        }
    }
    a
}

fn to_image(px: &[[f32; 3]], w: usize, h: usize) -> ColorImage {
    let rgb: Vec<u8> = px.iter().flat_map(|c| c.map(|v| v.clamp(0.0, 255.0) as u8)).collect();
    ColorImage::from_rgb([w, h], &rgb)
}

fn glass_tex(ctx: &egui::Context) -> Arc<GlassTex> {
    let sc = ctx.screen_rect();
    let acc = accent_rgb();
    // render at half the point size (capped); the blurred copy at a quarter
    let w = ((sc.width() / 2.0) as usize).clamp(64, 800) & !1;
    let h = ((sc.height() / 2.0) as usize).clamp(64, 450) & !1;
    let key = (w as u32, h as u32, acc);
    let mut cache = GLASS_CACHE.lock().unwrap();
    if let Some(g) = cache.as_ref() {
        if g.key == key {
            return g.clone();
        }
    }
    let sharp = render_scene(w, h, acc);
    let (qw, qh) = (w / 2, h / 2);
    let mut small = vec![[0.0f32; 3]; qw * qh];
    for y in 0..qh {
        for x in 0..qw {
            let mut a = [0.0f32; 3];
            for (dx, dy) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
                let p = sharp[(y * 2 + dy) * w + x * 2 + dx];
                for k in 0..3 {
                    a[k] += p[k] * 0.25;
                }
            }
            small[y * qw + x] = a;
        }
    }
    // ~28 px of blur radius on screen (each box pass), three passes ~ Gaussian
    let blurred = box_blur(&small, qw, qh, 7);
    let g = Arc::new(GlassTex {
        key,
        sharp: ctx.load_texture("glass_sharp", to_image(&sharp, w, h), TextureOptions::LINEAR),
        blur: ctx.load_texture("glass_blur", to_image(&blurred, qw, qh), TextureOptions::LINEAR),
    });
    *cache = Some(g.clone());
    g
}

/// Rounded-rect outline points with outward normals (clockwise from the top-left corner arc).
fn rrect_ring(rect: Rect, radius: f32) -> Vec<(egui::Pos2, egui::Vec2)> {
    let r = radius.min(rect.width() / 2.0).min(rect.height() / 2.0).max(0.0);
    if r < 0.5 {
        let n = [(vec2(-1.0, -1.0), rect.left_top()), (vec2(1.0, -1.0), rect.right_top()), (vec2(1.0, 1.0), rect.right_bottom()), (vec2(-1.0, 1.0), rect.left_bottom())];
        return n.iter().map(|(v, p)| (*p, v.normalized())).collect();
    }
    let corners = [
        (rect.left() + r, rect.top() + r, 180.0f32),
        (rect.right() - r, rect.top() + r, 270.0),
        (rect.right() - r, rect.bottom() - r, 0.0),
        (rect.left() + r, rect.bottom() - r, 90.0),
    ];
    let mut pts = Vec::with_capacity(40);
    for (cx, cy, start) in corners {
        for i in 0..=6 {
            let a = (start + i as f32 * 15.0).to_radians();
            let n = vec2(a.cos(), a.sin());
            pts.push((pos2(cx, cy) + n * r, n));
        }
    }
    pts
}

/// A frosted glass plate: blurred scene + tint + rim light + top highlight. Draw it before the content.
pub fn glass_shape(ctx: &egui::Context, rect: Rect, radius: f32) -> Shape {
    let g = glass_tex(ctx);
    let sc = ctx.screen_rect();
    let ring = rrect_ring(rect, radius);
    let uv = |p: egui::Pos2| pos2((p.x - sc.left()) / sc.width(), (p.y - sc.top()) / sc.height());
    let fan = |tex: Option<egui::TextureId>, col: Color32| {
        let mut m = match tex {
            Some(t) => Mesh::with_texture(t),
            None => Mesh::default(),
        };
        let c = rect.center();
        m.vertices.push(egui::epaint::Vertex { pos: c, uv: if tex.is_some() { uv(c) } else { egui::epaint::WHITE_UV }, color: col });
        for (p, _) in &ring {
            m.vertices.push(egui::epaint::Vertex { pos: *p, uv: if tex.is_some() { uv(*p) } else { egui::epaint::WHITE_UV }, color: col });
        }
        let n = ring.len() as u32;
        for i in 0..n {
            m.indices.extend_from_slice(&[0, 1 + i, 1 + (i + 1) % n]);
        }
        Shape::mesh(m)
    };
    let mut shapes = vec![
        fan(Some(g.blur.id()), Color32::WHITE),
        // dark-blue tint keeps text readable over bright orbs, then a faint white lift
        fan(None, Color32::from_rgba_unmultiplied(10, 12, 30, 150)),
    ];
    // top highlight: soft white falling off over 18 px
    let hl_h = 18.0f32.min(rect.height());
    let inset = radius.min(rect.height() / 2.0).min(rect.width() / 2.0);
    let (x0, x1) = (rect.left() + inset * 0.6, rect.right() - inset * 0.6);
    if x1 > x0 {
        let mut m = Mesh::default();
        let (a, b) = (Color32::from_white_alpha(30), Color32::TRANSPARENT);
        for (pos, c) in [(pos2(x0, rect.top()), a), (pos2(x1, rect.top()), a), (pos2(x1, rect.top() + hl_h), b), (pos2(x0, rect.top() + hl_h), b)] {
            m.colored_vertex(pos, c);
        }
        m.add_triangle(0, 1, 2);
        m.add_triangle(0, 2, 3);
        shapes.push(Shape::mesh(m));
    }
    // rim: bright where the edge faces the light (top-left), faint opposite (bottom-right)
    let l = vec2(-0.70, -0.72);
    let n = ring.len();
    for i in 0..n {
        let (p0, n0) = ring[i];
        let (p1, n1) = ring[(i + 1) % n];
        let nn = (n0 + n1).normalized();
        let d = nn.dot(l);
        let a = 26.0 + 150.0 * d.max(0.0).powf(1.5) + 40.0 * (-d).max(0.0);
        shapes.push(Shape::line_segment([p0, p1], Stroke::new(1.2, Color32::from_white_alpha(a.min(255.0) as u8))));
    }
    Shape::Vec(shapes)
}
