#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
#![allow(deprecated)]

// UI-free modules now live in crates/core (re-exported so `crate::modrinth` etc. keep working)
pub use lightlauncher_core::{html, auth, config, content, curseforge, files, hub, jarmeta, launch, loader, modpack, modrinth, mojang, nbt, runtime, seedgen, settings, store, Notify};
/// Bridge egui's repaint into the UI-free core.
pub fn nfy(ctx: &egui::Context) -> Notify {
    let c = ctx.clone();
    Notify::new(move || c.request_repaint())
}
mod appsettings;
mod blocks;
mod icons;
mod md;
mod player;
mod seedmap;
mod skins;
mod skinview;
mod theme;
mod updater;

use eframe::egui::{
    self, vec2, Align, Align2, Color32, FontId, Frame, Layout, Margin, Order, Painter, Rect, RichText,
    CornerRadius, ScrollArea, Sense, Stroke, Ui,
};
use mojang::{Downloads, Status, VersionEntry};
use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use skinview::{gradient_rrect, grid_cols, mix};
use theme::*;

type Shared<T> = Arc<Mutex<Option<Result<T, String>>>>;

const KINDS: [(&str, &str); 4] = [
    ("release", "Release"),
    ("snapshot", "Snapshot"),
    ("old_beta", "Old Beta"),
    ("old_alpha", "Old Alpha"),
];

fn kind_label(kind: &str) -> &'static str {
    KINDS.iter().find(|k| k.0 == kind).map(|k| k.1).unwrap_or("Custom")
}

#[derive(PartialEq, Clone)]
enum View {
    Home,
    Discover,
    Skins,
    Instances,
    Project,
    Instance(String),
    SeedMap,
}

const PER_PAGE: usize = 10;

/// Free space kept at the end of scrolling lists so the last row can scroll above the floating dock.
const DOCK_CLEAR: f32 = 110.0;

/// (instance sub folder, label) shown in the instance Content tab; same order as DISC_TYPES.
const CONTENT_KINDS: [(&str, &str); 3] = [("mods", "Mods"), ("resourcepacks", "Resource packs"), ("shaderpacks", "Shaders")];

const DISC_TYPES: [(&str, &str); 3] = [("mod", "Mods"), ("resourcepack", "Resource packs"), ("shader", "Shaders")];

/// Content waiting for the person to choose (or create) a target instance.
#[derive(Clone)]
struct InstallPick {
    project: String,
    title: String,
    ptype: String,
    sel: usize,
}

struct PackPick {
    project: String,
    update: Option<String>,
    versions: Shared<Vec<modrinth::Version>>,
    sel: usize,
}

#[derive(PartialEq, Clone, Copy)]
enum Tab {
    Content,
    Files,
    Worlds,
    Logs,
}

struct App {
    view: View,
    tab: Tab,
    instances: Vec<store::Instance>,
    manifest: Shared<Vec<VersionEntry>>,
    downloads: Downloads,
    show_dl: bool,
    new_open: bool,
    new_name: String,
    new_kind: usize,
    new_version: String,
    new_loader: usize,
    new_loader_version: String,
    /// (loader, minecraft version) the list below belongs to
    loader_key: (usize, String),
    loader_list: Shared<Vec<String>>,
    settings_open: bool,
    /// Selected tab of the instance settings window.
    inst_tab: u8,
    /// Selected tab of the project (mod) page.
    proj_tab: usize,
    logs: launch::Logs,
    running: launch::Running,
    auth: auth::AuthState,
    account: auth::AccountSlot,
    account_open: bool,
    client_input: String,
    query: String,
    hits: Shared<Vec<modrinth::Hit>>,
    discover_started: bool,
    /// Instance whose version/loader Discover filters by and installs into.
    discover_for: Option<String>,
    disc_type: usize,
    install_pick: Option<InstallPick>,
    pending_mod: Option<InstallPick>,
    pack_query: String,
    pack_hits: Shared<Vec<modrinth::Hit>>,
    pack_started: bool,
    pack_pick: Option<PackPick>,
    pending: modpack::Pending,
    skins: skins::SkinsUi,
    update: updater::Shared,
    update_dismissed: bool,
    app_settings: appsettings::SettingsUi,
    app_settings_open: bool,
    icons: icons::Icons,
    metas: HashMap<String, jarmeta::Meta>,
    content_sub: usize,
    disc_page: usize,
    pack_page: usize,
    proj: Option<(Arc<Mutex<modrinth::Hit>>, Shared<modrinth::Info>)>,
    proj_back: View,
    /// Breadcrumb trail (view, label) and the entries popped by Back (top = next Forward).
    trail: Vec<(View, String)>,
    fwd: Vec<(View, String)>,
    last_view: View,
    /// Instance chosen in the dock selector and whether its menu is open.
    dock_inst: Option<String>,
    dock_menu: bool,
    seedmap: seedmap::SeedMap,
    thumbs: seedmap::Thumbs,
}

fn main() -> eframe::Result<()> {
    config::ensure_file();
    let opts = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("EmeraldLauncher")
            .with_decorations(false)
            .with_inner_size([1180.0, 720.0])
            .with_min_inner_size([860.0, 520.0])
            .with_icon(load_app_icon()),
        renderer: eframe::Renderer::Wgpu,
        ..Default::default()
    };
    eframe::run_native("EmeraldLauncher", opts, Box::new(|cc| Ok(Box::new(App::new(cc)))))
}

/// Window / taskbar icon (pixel-art gem), embedded in the binary.
fn load_app_icon() -> egui::IconData {
    const BYTES: &[u8] = include_bytes!("../assets/icon.png");
    match image::load_from_memory(BYTES) {
        Ok(img) => {
            let img = img.to_rgba8();
            let (width, height) = (img.width(), img.height());
            egui::IconData { rgba: img.into_raw(), width, height }
        }
        Err(_) => egui::IconData::default(),
    }
}

// ---------- helpers ----------

/// Display name of a mod loader ("neoforge" -> "NeoForge").
fn loader_name(l: &str) -> String {
    match l.to_lowercase().as_str() {
        "fabric" => "Fabric".into(),
        "forge" => "Forge".into(),
        "neoforge" => "NeoForge".into(),
        "quilt" => "Quilt".into(),
        _ => "Vanilla".into(),
    }
}

/// "Fabric 1.21.1" / "Vanilla 1.21.1".
fn loader_sub(i: &store::Instance) -> String {
    format!("{} {}", loader_name(&i.loader), i.version)
}

/// Draws the loader logo (grass block for vanilla) into `rect`.
fn draw_loader_icon(p: &Painter, ctx: &egui::Context, loader: &str, rect: Rect) {
    let tex = icons::loader_icon(ctx, loader);
    p.image(tex.id(), rect, Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)), Color32::WHITE);
}

fn tile_color(name: &str) -> Color32 {
    let h = name.bytes().fold(7usize, |a, b| a.wrapping_mul(31).wrapping_add(b as usize));
    PALETTE[h % PALETTE.len()]
}

fn draw_tile(p: &Painter, rect: Rect, name: &str) {
    let t = tile_color(name);
    gradient_rrect(p, rect, rect.width() * 0.2, t, mix(t, Color32::BLACK, 0.28));
    let ch = name.chars().next().unwrap_or('?').to_uppercase().to_string();
    p.text(rect.center(), Align2::CENTER_CENTER, ch, FontId::proportional(rect.width() * 0.5), col_on_accent());
}

fn ellipsize(s: &str, max: usize) -> String {
    if s.chars().count() <= max {
        s.to_string()
    } else {
        format!("{}…", s.chars().take(max.saturating_sub(1)).collect::<String>())
    }
}

fn fmt_bytes(b: u64) -> String {
    let mb = b as f64 / 1_048_576.0;
    if mb >= 1.0 {
        format!("{mb:.1} MB")
    } else {
        format!("{:.0} KB", b as f64 / 1024.0)
    }
}

fn fmt_num(n: u64) -> String {
    if n >= 1_000_000 {
        format!("{:.1}M", n as f64 / 1e6)
    } else if n >= 1_000 {
        format!("{:.1}K", n as f64 / 1e3)
    } else {
        n.to_string()
    }
}

fn accent_button(ui: &mut Ui, text: &str) -> egui::Response {
    theme::button(ui, text, theme::BtnKind::Primary, true, vec2(0.0, 32.0), 14.0)
}

/// Soft fade at the bottom edge so the floating dock stays readable over scrolling content.
fn bottom_fade(ctx: &egui::Context) {
    let sc = ctx.content_rect();
    let r = Rect::from_min_max(egui::pos2(sc.left(), sc.bottom() - 120.0), sc.max);
    let p = ctx.layer_painter(egui::LayerId::new(Order::Middle, egui::Id::new("dock_fade")));
    let mut m = egui::epaint::Mesh::default();
    let (top, bot) = (col_bg().gamma_multiply(0.0), col_bg().gamma_multiply(0.92));
    for (pos, c) in [(r.left_top(), top), (r.right_top(), top), (r.right_bottom(), bot), (r.left_bottom(), bot)] {
        m.colored_vertex(pos, c);
    }
    m.add_triangle(0, 1, 2);
    m.add_triangle(0, 2, 3);
    p.add(egui::Shape::mesh(m));
}

fn circ_btn(ui: &mut Ui, icon: &str, enabled: bool) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(vec2(30.0, 30.0), Sense::click());
    let hov = enabled && resp.hovered();
    let p = ui.painter();
    theme::glass_shadow(p, rect, 15.0, 0.8);
    theme::paint_button_ex(p, rect, 15.0, if hov { col_card_hover() } else { mix(col_card_hover(), col_card(), 0.35) }, if hov { 1.0 } else { 0.0 }, 0.14, 0.16);
    p.text(rect.center(), Align2::CENTER_CENTER, icon, FontId::proportional(20.0), if enabled { TEXT } else { mix(MUTED, col_bg(), 0.55) });
    if enabled {
        resp.on_hover_cursor(egui::CursorIcon::PointingHand)
    } else {
        resp
    }
}

/// Custom window control: 0 minimize, 1 maximize, 2 close.
fn win_btn(ui: &mut Ui, kind: u8) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(vec2(44.0, 36.0), Sense::click());
    let p = ui.painter();
    if resp.hovered() {
        p.rect_filled(rect, CornerRadius::same(8), if kind == 2 { DANGER } else { col_card_hover() });
    }
    let c = rect.center();
    let st = Stroke::new(1.5, TEXT);
    match kind {
        0 => {
            p.line_segment([c + vec2(-6.0, 0.0), c + vec2(6.0, 0.0)], st);
        }
        1 => {
            p.rect_stroke(Rect::from_center_size(c, vec2(11.0, 11.0)), CornerRadius::same(1), st, egui::StrokeKind::Inside);
        }
        _ => {
            p.line_segment([c + vec2(-5.5, -5.5), c + vec2(5.5, 5.5)], st);
            p.line_segment([c + vec2(-5.5, 5.5), c + vec2(5.5, -5.5)], st);
        }
    }
    resp
}

/// Highlight pill that slides between dock buttons. The edge it travels toward leads and the other edge
/// trails, so the pill stretches while it moves and then settles. `None` target = no dock button is active
/// (the pill fades out in place). Returns the current rect and opacity, or `None` once fully faded.
fn dock_indicator(ctx: &egui::Context, target: Option<Rect>, variant: u8) -> Option<(Rect, f32)> {
    let id = egui::Id::new(("dock_indicator", variant));
    let alpha = ctx.animate_bool_with_time(id.with("alpha"), target.is_some(), 0.18);
    let cur: Option<[f32; 4]> = ctx.data(|d| d.get_temp(id));
    let t = match (target, cur) {
        (Some(r), _) => [r.left(), r.top(), r.right(), r.bottom()],
        (None, Some(c)) => c,
        (None, None) => return None,
    };
    let mut c = cur.unwrap_or(t);
    let dt = ctx.input(|i| i.stable_dt).clamp(0.001, 0.05);
    let step = |speed: f32| 1.0 - (-speed * dt).exp();
    let (fast, slow) = (30.0_f32, 9.0_f32);
    let still = (t[0] - c[0]).abs() < 0.5 && (t[2] - c[2]).abs() < 0.5;
    let right = t[0] + t[2] > c[0] + c[2];
    let (kl, kr) = if still {
        (fast, fast)
    } else if right {
        (slow, fast)
    } else {
        (fast, slow)
    };
    c[0] += (t[0] - c[0]) * step(kl);
    c[2] += (t[2] - c[2]) * step(kr);
    c[1] += (t[1] - c[1]) * step(fast);
    c[3] += (t[3] - c[3]) * step(fast);
    if (0..4).all(|i| (t[i] - c[i]).abs() < 0.3) {
        c = t;
    } else {
        ctx.request_repaint();
    }
    ctx.data_mut(|d| d.insert_temp(id, c));
    if alpha <= 0.0 {
        return None;
    }
    Some((Rect::from_min_max(egui::pos2(c[0], c[1]), egui::pos2(c[2], c[3])), alpha))
}

/// Paints the sliding highlight: accent glow, shadow and the gradient button body.
fn paint_dock_pill(ui: &Ui, rect: Rect, radius: f32, alpha: f32) {
    let mut p = ui.painter().clone();
    p.multiply_opacity(alpha);
    for i in 1..=6 {
        let e = i as f32 * 2.0;
        p.rect_filled(rect.expand(e), CornerRadius::from(radius + e), col_accent().gamma_multiply(0.07 * (7 - i) as f32 / 6.0));
    }
    theme::glass_shadow(&p, rect, radius, 1.0);
    theme::paint_button(&p, rect, radius, col_accent(), 0.0);
}

/// Body rect of a dock button at rest (the sliding highlight uses this as its target).
fn dock_body(rect: Rect) -> Rect {
    if theme::dock_variant() == 1 {
        Rect::from_center_size(rect.center(), vec2(rect.width(), rect.height().min(50.0)))
    } else {
        Rect::from_center_size(rect.center(), rect.size() - vec2(12.0, 8.0))
    }
}

/// Draws the sliding highlight behind the active one of `rects` (call before the buttons).
fn dock_highlight(ui: &Ui, rects: &[(Rect, bool)]) {
    let target = rects.iter().find(|(_, on)| *on).map(|(r, _)| dock_body(*r));
    let variant = theme::dock_variant();
    if let Some((r, alpha)) = dock_indicator(ui.ctx(), target, variant) {
        paint_dock_pill(ui, r, if variant == 1 { 14.0 } else { 16.0 }, alpha);
    }
}

/// Dock button: grows slightly and glows while hovered. The active button has no body of its own: the
/// sliding highlight (`dock_highlight`) sits behind it and its text colour fades to match.
fn dock_btn(ui: &mut Ui, rect: Rect, icon: &str, label: &str, active: bool) -> egui::Response {
    let size = rect.size();
    let resp = ui.allocate_rect(rect, Sense::click());
    let t = ui.ctx().animate_bool_with_time(resp.id, resp.hovered(), 0.12);
    // 0..1: how selected the button is; text colour follows the highlight as it arrives or leaves.
    let a = ui.ctx().animate_bool_with_time(resp.id.with("active"), active, 0.22);
    let fg = mix(TEXT, col_on_accent(), a);
    if theme::dock_variant() == 1 {
        // Variant 1: icon over label; hover = soft highlight.
        let body = dock_body(rect);
        let p = ui.painter();
        if t > 0.0 && a < 1.0 {
            p.rect_filled(body, CornerRadius::same(14), Color32::from_white_alpha((24.0 * t * (1.0 - a)) as u8));
        }
        let c = body.center();
        p.text(egui::pos2(c.x, c.y - 9.0), Align2::CENTER_CENTER, icon, FontId::proportional(22.0), fg);
        p.text(egui::pos2(c.x, c.y + 14.0), Align2::CENTER_CENTER, label, FontId::proportional(12.0), fg);
        return resp.on_hover_cursor(egui::CursorIcon::PointingHand);
    }
    let lift = t * (1.0 - a);
    let body = Rect::from_center_size(rect.center(), (size - vec2(12.0, 8.0)) * (1.0 + 0.12 * lift));
    let p = ui.painter();
    if lift > 0.0 {
        for i in 1..=6 {
            let e = i as f32 * 2.0;
            p.rect_filled(body.expand(e), CornerRadius::from(16.0 + e), col_accent().gamma_multiply(0.08 * lift * (7 - i) as f32 / 6.0));
        }
    }
    if a < 0.98 {
        if theme::glass() {
            if a < 0.5 {
                theme::paint_glass(ui, body, theme::GlassKind::Card, 16.0);
            }
        } else {
            let mut pp = p.clone();
            pp.multiply_opacity(1.0 - a);
            gradient_rrect(&pp, body, 16.0, mix(col_card(), col_card_hover(), 0.4 + 0.6 * t), mix(col_card(), col_bg(), 0.3));
        }
    }
    if lift > 0.0 {
        p.rect_stroke(body, CornerRadius::same(16), Stroke::new(1.0, col_accent().gamma_multiply(0.6 * lift)), egui::StrokeKind::Inside);
    }
    let c = body.center();
    p.text(egui::pos2(c.x, c.y - body.height() * 0.13), Align2::CENTER_CENTER, icon, FontId::proportional(body.height() * 0.42), fg);
    p.text(egui::pos2(c.x, body.bottom() - body.height() * 0.2), Align2::CENTER_CENTER, label, FontId::proportional(if size.x > 125.0 { 13.0 } else { 11.0 }), fg);
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

fn card<R>(ui: &mut Ui, add: impl FnOnce(&mut Ui) -> R) -> R {
    theme::card_frame(ui, 14.0, 18, |ui| {
        ui.set_width(ui.available_width());
        add(ui)
    })
}

/// Pill-shaped tab / filter button.
fn chip(ui: &mut Ui, selected: bool, text: &str) -> egui::Response {
    let fg = if selected { col_on_accent() } else { TEXT };
    let galley = ui.painter().layout_no_wrap(text.to_owned(), FontId::proportional(13.0), fg);
    let (rect, resp) = ui.allocate_exact_size(vec2(galley.size().x + 24.0, 28.0), Sense::click());
    let t = ui.ctx().animate_bool_with_time(resp.id, resp.hovered(), 0.12);
    theme::glass_shadow(ui.painter(), rect, 14.0, 0.7);
    if selected {
        theme::paint_button(ui.painter(), rect, 14.0, col_accent(), t);
    } else {
        theme::paint_button_ex(ui.painter(), rect, 14.0, mix(col_card_hover(), col_card(), 0.35), t, 0.14, 0.16);
    }
    ui.painter().galley(rect.center() - galley.size() / 2.0, galley, fg);
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// Real icon when loaded, else a colored letter tile.
fn icon_box(ui: &mut Ui, tex: Option<&egui::TextureHandle>, name: &str, size: f32) {
    match tex {
        Some(t) => {
            ui.add(egui::Image::new(t).fit_to_exact_size(vec2(size, size)).corner_radius(CornerRadius::from(size * 0.2)));
        }
        None => {
            let (rect, _) = ui.allocate_exact_size(vec2(size, size), Sense::hover());
            draw_tile(ui.painter(), rect, name);
        }
    }
}

/// Search result row: icon, title, author/source, description, and a fixed-width Install button
/// that can never be pushed out of the card by long text.
fn hit_row(ui: &mut Ui, ctx: &egui::Context, icons: &icons::Icons, h: &modrinth::Hit, label: &str) -> u8 {
    let mut clicked = 0u8;
    card(ui, |ui| {
        let (icon, btn_w, gap) = (52.0_f32, 104.0_f32, 12.0_f32);
        let text_w = (ui.available_width() - icon - btn_w - 72.0 - gap * 3.0 - 4.0).max(140.0);
        let tex = icons.url(ctx, &h.icon);
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = gap;
            icon_box(ui, tex.as_ref(), &h.title, icon);
            ui.allocate_ui_with_layout(vec2(text_w, icon), Layout::top_down(Align::LEFT), |ui| {
                ui.set_width(text_w);
                let cols = (text_w / 8.0) as usize;
                let t = ui.add(egui::Label::new(RichText::new(ellipsize(&h.title, cols)).size(16.0).color(col_accent())).sense(Sense::click()));
                if t.on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text("View description").clicked() {
                    clicked = 2;
                }
                ui.label(
                    RichText::new(format!("by {}  •  {} downloads  •  {}", h.author, fmt_num(h.downloads), hub::source(&h.id)))
                        .size(12.5)
                        .color(MUTED),
                );
                ui.label(RichText::new(ellipsize(&h.desc, cols * 2)).size(13.5));
            });
            ui.vertical(|ui| {
                ui.add_space((icon - 32.0) / 2.0);
                if crate::theme::button(ui, "Details", crate::theme::BtnKind::Soft, true, vec2(72.0, 32.0), 13.0).clicked() {
                    clicked = 2;
                }
            });
            ui.vertical(|ui| {
                ui.add_space((icon - 32.0) / 2.0);
                if crate::theme::button(ui, label, crate::theme::BtnKind::Primary, true, vec2(btn_w, 32.0), 14.0).clicked() {
                    clicked = 1;
                }
            });
        });
    });
    clicked
}

/// Page buttons for `total` results, PER_PAGE per page.
fn pager(ui: &mut Ui, page: &mut usize, total: usize) {
    let pages = ((total + PER_PAGE - 1) / PER_PAGE).max(1);
    if *page >= pages {
        *page = pages - 1;
    }
    ui.horizontal(|ui| {
        if crate::theme::btn_en(ui, *page > 0, "‹ Prev").clicked() {
            *page -= 1;
        }
        let hi = (page.saturating_sub(2) + 5).min(pages);
        let lo = hi.saturating_sub(5);
        for p in lo..hi {
            if chip(ui, p == *page, &(p + 1).to_string()).clicked() {
                *page = p;
            }
        }
        if crate::theme::btn_en(ui, *page + 1 < pages, "Next ›").clicked() {
            *page += 1;
        }
        ui.label(RichText::new(format!("{total} results  •  page {} of {pages}", *page + 1)).color(MUTED));
    });
}

/// Installed mod / resource pack / shader row with icon and description read from the file.
/// Returns true when the remove button was clicked.
#[allow(clippy::too_many_arguments)]
fn content_row(
    ui: &mut Ui,
    ctx: &egui::Context,
    icons: &icons::Icons,
    metas: &mut HashMap<String, jarmeta::Meta>,
    budget: &mut usize,
    dir: &std::path::Path,
    folder: &str,
    file: &str,
) -> u8 {
    let path = dir.join(file);
    let key = path.to_string_lossy().to_string();
    if !metas.contains_key(&key) {
        if *budget == 0 {
            ctx.request_repaint();
        } else {
            *budget -= 1;
            metas.insert(key.clone(), jarmeta::read(&path, folder));
        }
    }
    let meta = metas.get(&key).cloned();
    let tex = if meta.is_some() {
        let (p, f) = (path.clone(), folder.to_string());
        icons.get(ctx, &format!("file:{key}"), move || jarmeta::icon_bytes(&p, &f))
    } else {
        None
    };
    let title = meta.as_ref().map(|m| m.name.clone()).unwrap_or_else(|| file.to_string());
    let desc = meta.as_ref().map(|m| m.desc.clone()).unwrap_or_default();
    let mut act = 0u8;
    // Every row has the same fixed geometry: icon | text (one title line, one description line) | Details | remove.
    // The column widths are exact, so rows line up whatever the text length.
    const ROW_H: f32 = 44.0;
    const GAP: f32 = 12.0;
    const DETAILS_W: f32 = 78.0;
    const REMOVE_W: f32 = 34.0;
    theme::card_frame(ui, 12.0, 12, |ui| {
            let full = ui.available_width();
            ui.set_width(full);
            let text_w = (full - ROW_H - DETAILS_W - REMOVE_W - GAP * 3.0).max(80.0);
            ui.allocate_ui_with_layout(vec2(full, ROW_H), Layout::left_to_right(Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = GAP;
                icon_box(ui, tex.as_ref(), &title, ROW_H);
                ui.allocate_ui_with_layout(vec2(text_w, ROW_H), Layout::top_down(Align::LEFT).with_main_align(Align::Center), |ui| {
                    ui.set_width(text_w);
                    ui.spacing_mut().item_spacing.y = 2.0;
                    let t = ui.add(egui::Label::new(RichText::new(&title).size(15.0).color(TEXT)).truncate().sense(Sense::click()));
                    if t.on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text("View details").clicked() {
                        act = 2;
                    }
                    let sub = if desc.is_empty() { file.to_string() } else { desc.clone() };
                    ui.add(egui::Label::new(RichText::new(sub).size(12.5).color(MUTED)).truncate());
                });
                if crate::theme::button(ui, "Details", crate::theme::BtnKind::Soft, true, vec2(DETAILS_W, 30.0), 13.0).clicked() {
                    act = 2;
                }
                if crate::theme::button(ui, "✖", crate::theme::BtnKind::DangerSoft, true, vec2(REMOVE_W, 30.0), 14.0).on_hover_text("Remove").clicked() {
                    act = 1;
                }
            });
        });
    act
}

fn side_card(ui: &mut Ui, title: &str, add: impl FnOnce(&mut Ui)) {
    card(ui, |ui| {
        ui.label(RichText::new(title).size(15.0).color(col_accent()));
        add(ui);
    });
}

fn tag_row(ui: &mut Ui, items: &[String], max: usize) {
    let shown: Vec<&String> = items.iter().take(max).collect();
    let avail = ui.available_width();
    let font = FontId::proportional(12.0);
    let widths: Vec<f32> = shown
        .iter()
        .map(|t| ui.fonts_mut(|f| f.layout_no_wrap(t.to_string(), font.clone(), TEXT).size().x) + 20.0)
        .collect();
    let mut rows: Vec<Vec<usize>> = vec![Vec::new()];
    let mut x = 0.0;
    for (i, w) in widths.iter().enumerate() {
        if x + w > avail && !rows.last().map_or(true, |r| r.is_empty()) {
            rows.push(Vec::new());
            x = 0.0;
        }
        if let Some(r) = rows.last_mut() {
            r.push(i);
        }
        x += w + 6.0;
    }
    ui.scope(|ui| {
        ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
        for r in rows {
            ui.horizontal(|ui| {
                for i in r {
                    Frame::NONE
                        .fill(col_card_hover())
                        .corner_radius(CornerRadius::same(20))
                        .inner_margin(Margin::symmetric(9, 3))
                        .show(ui, |ui| {
                            ui.add(egui::Label::new(RichText::new(shown[i].as_str()).size(12.0).color(TEXT)).extend());
                        });
                }
            });
        }
        if items.len() > max {
            ui.label(RichText::new(format!("+{} more", items.len() - max)).size(12.0).color(MUTED));
        }
    });
}

// ---------- app ----------

impl App {
    fn new(cc: &eframe::CreationContext<'_>) -> Self {
        appsettings::load_prefs();
        theme::init_glass(cc);
        theme::apply(&cc.egui_ctx);
        updater::cleanup();
        let update = updater::new_state();
        updater::check(update.clone(), cc.egui_ctx.clone());
        let manifest: Shared<Vec<VersionEntry>> = Arc::new(Mutex::new(None));
        {
            let m = manifest.clone();
            let ctx = cc.egui_ctx.clone();
            std::thread::spawn(move || {
                let r = mojang::fetch_manifest();
                *m.lock().unwrap() = Some(r);
                ctx.request_repaint();
            });
        }
        Self {
            view: View::Home,
            tab: Tab::Content,
            instances: store::load(),
            manifest,
            downloads: Arc::new(Mutex::new(Vec::new())),
            show_dl: false,
            new_open: false,
            new_name: String::new(),
            new_kind: 0,
            new_version: String::new(),
            new_loader: 0,
            new_loader_version: String::new(),
            loader_key: (0, String::new()),
            loader_list: Arc::new(Mutex::new(None)),
            settings_open: false,
            inst_tab: 0,
            proj_tab: 0,
            logs: Arc::new(Mutex::new(HashMap::new())),
            running: Arc::new(Mutex::new(HashMap::new())),
            auth: Arc::new(Mutex::new(auth::Auth::Idle)),
            account: Arc::new(Mutex::new(auth::load())),
            account_open: false,
            client_input: store::client_id(),
            query: String::new(),
            hits: Arc::new(Mutex::new(None)),
            discover_started: false,
            discover_for: None,
            disc_type: 0,
            install_pick: None,
            pending_mod: None,
            pack_query: String::new(),
            pack_hits: Arc::new(Mutex::new(None)),
            pack_started: false,
            pack_pick: None,
            pending: Arc::new(Mutex::new(Vec::new())),
            skins: skins::SkinsUi::new(),
            update,
            update_dismissed: false,
            app_settings: appsettings::SettingsUi::new(),
            app_settings_open: false,
            icons: icons::Icons::default(),
            metas: HashMap::new(),
            content_sub: 0,
            disc_page: 0,
            pack_page: 0,
            proj: None,
            proj_back: View::Discover,
            trail: vec![(View::Home, "Home".to_string())],
            fwd: Vec::new(),
            last_view: View::Home,
            dock_inst: None,
            dock_menu: false,
            seedmap: seedmap::SeedMap::default(),
            thumbs: seedmap::Thumbs::default(),
        }
    }

    fn log(&mut self, id: &str, msg: String) {
        launch::push_log(&self.logs, id, msg);
    }

    fn find_entry(&self, v: &str) -> Option<VersionEntry> {
        let g = self.manifest.lock().unwrap();
        let r = match &*g {
            Some(Ok(l)) => l.iter().find(|e| e.id == v).cloned(),
            _ => None,
        };
        r
    }

    fn versions_of_kind(&self, kind: &str) -> Vec<VersionEntry> {
        let g = self.manifest.lock().unwrap();
        let r = match &*g {
            Some(Ok(l)) => l.iter().filter(|e| e.kind == kind).cloned().collect(),
            _ => Vec::new(),
        };
        r
    }

    /// Fetches loader versions in the background when the loader or game version changes.
    fn refresh_loader_list(&mut self, ctx: &egui::Context) {
        let key = (self.new_loader, self.new_version.clone());
        if key == self.loader_key {
            return;
        }
        self.loader_key = key;
        self.new_loader_version.clear();
        // A fresh slot, so a slow earlier request cannot overwrite this one.
        self.loader_list = Arc::new(Mutex::new(None));
        if self.new_loader == 0 || self.new_version.is_empty() {
            return;
        }
        let (slot, ctx, mc) = (self.loader_list.clone(), ctx.clone(), self.new_version.clone());
        let name = loader::LOADERS[self.new_loader].0;
        std::thread::spawn(move || {
            let r = loader::versions(name, &mc);
            *slot.lock().unwrap() = Some(r);
            ctx.request_repaint();
        });
    }

    /// Downloads the client jar and installs the loader right after instance creation.
    fn install_instance(&mut self, ctx: &egui::Context, inst: store::Instance, entry: VersionEntry) {
        if inst.loader == "vanilla" {
            self.log(&inst.id, format!("Downloading client jar {}…", inst.version));
            mojang::start_client_download(entry, self.downloads.clone(), nfy(ctx));
            return;
        }
        // Marked as busy so Play cannot start a second install.
        self.running.lock().unwrap().insert(inst.id.clone(), None);
        let (dls, ctx, logs, running) = (self.downloads.clone(), nfy(ctx), self.logs.clone(), self.running.clone());
        std::thread::spawn(move || {
            let log = |m: String| {
                launch::push_log(&logs, &inst.id, m);
                ctx.request_repaint();
            };
            let java = match runtime::major_for(&entry).and_then(|m| runtime::ensure(&inst.java, m, &dls, &ctx, &log)) {
                Ok(j) => j,
                Err(e) => {
                    log(format!("ERROR: {e}"));
                    running.lock().unwrap().remove(&inst.id);
                    ctx.request_repaint();
                    return;
                }
            };
            if let Err(e) = loader::ensure(&inst.loader, &entry, &inst.loader_version, &java, &dls, &ctx, &log) {
                log(format!("ERROR: {e}"));
            }
            running.lock().unwrap().remove(&inst.id);
            ctx.request_repaint();
        });
    }

    fn dl_summary(&self) -> (usize, f32) {
        let g = self.downloads.lock().unwrap();
        let run: Vec<_> = g.iter().filter(|d| d.status == Status::Running).collect();
        let (d, t) = run.iter().fold((0u64, 0u64), |a, x| (a.0 + x.done, a.1 + x.total));
        (run.len(), if t > 0 { d as f32 / t as f32 } else { 0.0 })
    }

    fn play(&mut self, ctx: &egui::Context, id: &str) {
        let Some(inst) = self.instances.iter().find(|i| i.id == id).cloned() else { return };
        if self.running.lock().unwrap().contains_key(id) {
            return;
        }
        let Some(entry) = self.find_entry(&inst.version) else {
            self.log(id, "Version manifest not loaded yet.".into());
            return;
        };
        self.log(id, format!("Preparing {}…", inst.version));
        self.show_dl = true;
        launch::launch(inst, entry, self.downloads.clone(), nfy(ctx), self.logs.clone(), self.running.clone());
    }

    fn discover_instance(&self) -> Option<store::Instance> {
        let id = self.discover_for.as_ref()?;
        self.instances.iter().find(|i| &i.id == id).cloned()
    }

    fn run_search(&mut self, ctx: &egui::Context) {
        self.disc_page = 0;
        *self.hits.lock().unwrap() = None;
        let ptype = DISC_TYPES[self.disc_type].0;
        let inst = self.discover_instance();
        let (mc, loaders) = match &inst {
            Some(i) => (Some(i.version.clone()), content::loaders_for(i, ptype)),
            None => (None, Vec::new()),
        };
        let (hits, q, ctx) = (self.hits.clone(), self.query.clone(), ctx.clone());
        std::thread::spawn(move || {
            let r = hub::search(&q, ptype, mc.as_deref(), &loaders);
            *hits.lock().unwrap() = Some(r);
            ctx.request_repaint();
        });
    }

    fn run_pack_search(&mut self, ctx: &egui::Context) {
        self.pack_page = 0;
        *self.pack_hits.lock().unwrap() = None;
        let (hits, q, ctx) = (self.pack_hits.clone(), self.pack_query.clone(), ctx.clone());
        std::thread::spawn(move || {
            let r = hub::search(&q, "modpack", None, &[]);
            *hits.lock().unwrap() = Some(r);
            ctx.request_repaint();
        });
    }

    fn open_pick(&mut self, ctx: &egui::Context, project: String, update: Option<String>) {
        let versions: Shared<Vec<modrinth::Version>> = Arc::new(Mutex::new(None));
        let (slot, p, ctx) = (versions.clone(), project.clone(), ctx.clone());
        std::thread::spawn(move || {
            let r = hub::versions(&p, None, &[]);
            *slot.lock().unwrap() = Some(r);
            ctx.request_repaint();
        });
        self.pack_pick = Some(PackPick { project, update, versions, sel: 0 });
    }

    fn modpack_env(&self, ctx: &egui::Context) -> modpack::Env {
        modpack::Env {
            manifest: self.manifest.clone(),
            dls: self.downloads.clone(),
            ctx: nfy(ctx),
            logs: self.logs.clone(),
            running: self.running.clone(),
            pending: self.pending.clone(),
        }
    }

    fn install_content(&mut self, ctx: &egui::Context, inst: store::Instance, p: &InstallPick) {
        self.log(&inst.id, format!("Installing {}…", p.title));
        self.show_dl = true;
        content::install(inst, p.project.clone(), p.title.clone(), p.ptype.clone(), self.downloads.clone(), nfy(ctx), self.logs.clone());
    }

    fn install_hit(&mut self, ctx: &egui::Context, h: modrinth::Hit) {
        if h.ptype == "modpack" {
            self.open_pick(ctx, h.id, None);
            return;
        }
        let target = self.discover_instance();
        let p = InstallPick { project: h.id, title: h.title, ptype: h.ptype, sel: 0 };
        if let Some(t) = target {
            self.install_content(ctx, t, &p);
        } else if self.instances.is_empty() {
            self.pending_mod = Some(p);
            self.new_open = true;
        } else {
            self.install_pick = Some(p);
        }
    }

    fn open_project(&mut self, ctx: &egui::Context, h: modrinth::Hit) {
        let slot: Shared<modrinth::Info> = Arc::new(Mutex::new(None));
        let (s, id, c) = (slot.clone(), h.id.clone(), ctx.clone());
        std::thread::spawn(move || {
            let r = hub::info(&id);
            *s.lock().unwrap() = Some(r);
            c.request_repaint();
        });
        self.proj_tab = 0;
        self.proj = Some((Arc::new(Mutex::new(h)), slot));
        self.proj_back = if self.view == View::Project { self.proj_back.clone() } else { self.view.clone() };
        self.view = View::Project;
    }

    /// Description page for a file already in an instance: looked up on Modrinth by SHA-1,
    /// falling back to what the file itself says.
    fn open_installed(&mut self, ctx: &egui::Context, path: std::path::PathBuf, meta: jarmeta::Meta) {
        let local = modrinth::Hit {
            id: format!("local:{}", path.display()),
            title: meta.name.clone(),
            desc: meta.desc.clone(),
            author: String::new(),
            downloads: 0,
            ptype: "mod".into(),
            icon: String::new(),
        };
        let hit = Arc::new(Mutex::new(local));
        let slot: Shared<modrinth::Info> = Arc::new(Mutex::new(None));
        let (h2, s2, c, desc) = (hit.clone(), slot.clone(), ctx.clone(), meta.desc.clone());
        std::thread::spawn(move || {
            let found = modrinth::sha1_of(&path).and_then(|h| modrinth::hit_by_hash(&h));
            let res = match found {
                Ok(h) => {
                    let id = h.id.clone();
                    *h2.lock().unwrap() = h;
                    hub::info(&id)
                }
                Err(_) => {
                    let body = if desc.is_empty() { "No description available (file not found on Modrinth).".to_string() } else { desc };
                    Ok(modrinth::Info { body, ..Default::default() })
                }
            };
            *s2.lock().unwrap() = Some(res);
            c.request_repaint();
        });
        self.proj_tab = 0;
        self.proj = Some((hit, slot));
        self.proj_back = if self.view == View::Project { self.proj_back.clone() } else { self.view.clone() };
        self.view = View::Project;
    }

    /// Project (mod) page laid out like Modrinth: header with stats and categories, Description / Gallery /
    /// Versions tabs on the left, Compatibility / Links / Creators / Details on the right.
    fn project_page(&mut self, ui: &mut Ui, ctx: &egui::Context) {
        let Some((hit, slot)) = self.proj.clone() else {
            self.view = View::Discover;
            return;
        };
        let h = hit.lock().unwrap().clone();
        let local = h.id.starts_with("local:");
        let (mut back, mut install) = (false, false);
        if crate::theme::btn(ui, "‹  Back").clicked() {
            back = true;
        }
        let state = slot.lock().unwrap().clone();
        let info_ready: Option<modrinth::Info> = match &state {
            Some(Ok(i)) => Some(i.clone()),
            _ => None,
        };
        let tex = self.icons.url(ctx, &h.icon);
        card(ui, |ui| {
            let btn_w = if local { 0.0 } else { 130.0 };
            let text_w = (ui.available_width() - 80.0 - btn_w - 28.0).max(160.0);
            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = 16.0;
                icon_box(ui, tex.as_ref(), &h.title, 80.0);
                ui.allocate_ui_with_layout(vec2(text_w, 80.0), Layout::top_down(Align::LEFT), |ui| {
                    ui.set_width(text_w);
                    ui.spacing_mut().item_spacing.y = 5.0;
                    ui.label(RichText::new(&h.title).size(23.0).color(TEXT));
                    ui.label(RichText::new(&h.desc).size(13.5).color(MUTED));
                    if !local {
                        let by = if h.author.is_empty() { String::new() } else { format!("by {}  •  ", h.author) };
                        let followers = info_ready.as_ref().map(|i| format!("  •  {} followers", fmt_num(i.followers))).unwrap_or_default();
                        ui.label(RichText::new(format!("{by}{} downloads{followers}  •  {}", fmt_num(h.downloads), hub::source(&h.id))).size(12.5).color(MUTED));
                    }
                    if let Some(i) = &info_ready {
                        if !i.categories.is_empty() {
                            tag_row(ui, &i.categories, 8);
                        }
                    }
                });
                if !local {
                    ui.vertical(|ui| {
                        ui.add_space(22.0);
                        if crate::theme::button(ui, "⬇ Install", crate::theme::BtnKind::Primary, true, vec2(btn_w, 38.0), 15.0).clicked() {
                            install = true;
                        }
                    });
                }
            });
        });
        match state {
            None => {
                ui.label(RichText::new("Loading description…").color(MUTED));
            }
            Some(Err(e)) => {
                ui.label(RichText::new(format!("Error: {e}")).color(DANGER));
            }
            Some(Ok(info)) => {
                // Tabs: Description always; Gallery and Versions when the project has any.
                let mut tabs: Vec<(&str, String)> = vec![("description", "Description".to_string())];
                if !info.gallery.is_empty() {
                    tabs.push(("gallery", format!("Gallery ({})", info.gallery.len())));
                }
                if !info.versions.is_empty() {
                    tabs.push(("versions", format!("Versions ({})", info.versions.len())));
                }
                let mut tab = self.proj_tab.min(tabs.len() - 1);
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;
                    for (i, (_, label)) in tabs.iter().enumerate() {
                        if chip(ui, tab == i, label).clicked() {
                            tab = i;
                        }
                    }
                });
                self.proj_tab = tab;
                let kind = tabs[tab].0;
                let cap = |s: &str| {
                    let mut c = s.chars();
                    c.next().map(|f| f.to_uppercase().collect::<String>() + c.as_str()).unwrap_or_default()
                };
                let (side_w, gap) = (264.0_f32, 16.0_f32);
                ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                    let main_w = (ui.available_width() - side_w - gap).max(300.0);
                    ui.horizontal_top(|ui| {
                        ui.spacing_mut().item_spacing.x = gap;
                        ui.allocate_ui_with_layout(vec2(main_w, 0.0), Layout::top_down(Align::LEFT), |ui| {
                            ui.set_width(main_w);
                            ui.spacing_mut().item_spacing.y = 10.0;
                            match kind {
                                "gallery" => {
                                    for g in info.gallery.chunks(2) {
                                        ui.horizontal_top(|ui| {
                                            ui.spacing_mut().item_spacing.x = 10.0;
                                            let w = ((main_w - 10.0) / 2.0).floor();
                                            for item in g {
                                                ui.allocate_ui_with_layout(vec2(w, 0.0), Layout::top_down(Align::LEFT), |ui| {
                                                    ui.set_width(w);
                                                    theme::card_frame(ui, 12.0, 10, |ui| {
                                                        ui.set_width(w - 20.0);
                                                        match self.icons.url_px(ctx, &item.url, 700) {
                                                            Some(t) => {
                                                                let sz = t.size_vec2();
                                                                let scale = ((w - 20.0) / sz.x).min(1.0);
                                                                ui.add(egui::Image::new(&t).fit_to_exact_size(sz * scale).corner_radius(CornerRadius::same(8)));
                                                            }
                                                            None => {
                                                                let (r, _) = ui.allocate_exact_size(vec2(w - 20.0, (w - 20.0) * 9.0 / 16.0), Sense::hover());
                                                                ui.painter().rect_filled(r, CornerRadius::same(8), col_bg());
                                                            }
                                                        }
                                                        if !item.title.is_empty() {
                                                            ui.label(RichText::new(&item.title).size(14.0).color(TEXT));
                                                        }
                                                        if !item.desc.is_empty() {
                                                            ui.label(RichText::new(&item.desc).size(12.0).color(MUTED));
                                                        }
                                                    });
                                                });
                                            }
                                        });
                                    }
                                }
                                "versions" => {
                                    for v in &info.versions {
                                        card(ui, |ui| {
                                            ui.horizontal(|ui| {
                                                let title = if v.name.is_empty() { v.number.clone() } else { v.name.clone() };
                                                ui.label(RichText::new(title).size(15.0).color(TEXT));
                                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                                    let c = match v.vtype.as_str() {
                                                        "release" => col_accent(),
                                                        "beta" => Color32::from_rgb(255, 170, 60),
                                                        _ => DANGER,
                                                    };
                                                    ui.label(RichText::new(cap(&v.vtype)).size(12.5).color(c));
                                                });
                                            });
                                            let mut mc = v.game_versions.clone();
                                            mc.reverse();
                                            let more = mc.len().saturating_sub(4);
                                            let mut mc_txt = mc.into_iter().take(4).collect::<Vec<_>>().join(", ");
                                            if more > 0 {
                                                mc_txt.push_str(&format!(" +{more}"));
                                            }
                                            let loaders = v.loaders.iter().map(|l| loader::label(l).to_string()).collect::<Vec<_>>().join(", ");
                                            ui.label(RichText::new(format!("{}  •  {loaders}  •  {mc_txt}", v.number)).size(12.5).color(MUTED));
                                            ui.label(RichText::new(format!("{} downloads  •  {}", fmt_num(v.downloads), v.date)).size(12.0).color(MUTED));
                                        });
                                    }
                                }
                                _ => {
                                    card(ui, |ui| {
                                        if info.body.trim().is_empty() {
                                            ui.label(RichText::new("No description.").color(MUTED));
                                        } else {
                                            md::render(ui, ctx, &self.icons, &info.body);
                                        }
                                    });
                                }
                            }
                        });
                        ui.allocate_ui_with_layout(vec2(side_w, 0.0), Layout::top_down(Align::LEFT), |ui| {
                            ui.set_width(side_w);
                            ui.spacing_mut().item_spacing.y = 10.0;
                            let sub = |ui: &mut Ui, t: &str| {
                                ui.add_space(2.0);
                                ui.label(RichText::new(t).size(12.0).strong().color(MUTED));
                            };
                            side_card(ui, "Compatibility", |ui| {
                                ui.spacing_mut().item_spacing.y = 6.0;
                                if !info.game_versions.is_empty() {
                                    sub(ui, "Minecraft: Java Edition");
                                    let mut v = info.game_versions.clone();
                                    v.reverse();
                                    tag_row(ui, &v, 14);
                                }
                                if !info.loaders.is_empty() {
                                    sub(ui, "Platforms");
                                    tag_row(ui, &info.loaders.iter().map(|l| loader::label(l).to_string()).collect::<Vec<_>>(), 12);
                                }
                                if !info.client.is_empty() || !info.server.is_empty() {
                                    sub(ui, "Environments");
                                    if !info.client.is_empty() {
                                        ui.label(RichText::new(format!("Client: {}", cap(&info.client))).size(12.5).color(TEXT));
                                    }
                                    if !info.server.is_empty() {
                                        ui.label(RichText::new(format!("Server: {}", cap(&info.server))).size(12.5).color(TEXT));
                                    }
                                } else if !info.env.is_empty() {
                                    sub(ui, "Environments");
                                    ui.label(RichText::new(&info.env).size(12.5).color(TEXT));
                                }
                            });
                            if !info.links.is_empty() || !info.donations.is_empty() {
                                side_card(ui, "Links", |ui| {
                                    ui.spacing_mut().item_spacing.y = 5.0;
                                    for (l, u) in &info.links {
                                        ui.hyperlink_to(l.as_str(), u.as_str());
                                    }
                                    for (l, u) in &info.donations {
                                        ui.hyperlink_to(format!("Donate ({l})"), u.as_str());
                                    }
                                });
                            }
                            if !info.members.is_empty() {
                                side_card(ui, "Creators", |ui| {
                                    ui.spacing_mut().item_spacing.y = 6.0;
                                    for (name, role) in &info.members {
                                        ui.horizontal(|ui| {
                                            ui.label(RichText::new(name).size(13.0).color(TEXT));
                                            if !role.is_empty() {
                                                ui.label(RichText::new(role).size(12.0).color(MUTED));
                                            }
                                        });
                                    }
                                });
                            }
                            side_card(ui, "Details", |ui| {
                                ui.spacing_mut().item_spacing.y = 6.0;
                                let mut rows: Vec<(&str, String)> = vec![("Downloads", fmt_num(h.downloads)), ("Followers", fmt_num(info.followers))];
                                if !info.license.is_empty() {
                                    rows.push(("Licensed", info.license.clone()));
                                }
                                if !info.published.is_empty() {
                                    rows.push(("Published", info.published.clone()));
                                }
                                if !info.updated.is_empty() {
                                    rows.push(("Updated", info.updated.clone()));
                                }
                                for (k, v) in rows {
                                    ui.horizontal(|ui| {
                                        ui.label(RichText::new(k).size(12.5).color(MUTED));
                                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                            ui.label(RichText::new(v).size(12.5).color(TEXT));
                                        });
                                    });
                                }
                            });
                        });
                    });
                    ui.add_space(DOCK_CLEAR);
                });
            }
        }
        if back {
            if self.trail.len() > 1 {
                self.go_back();
            } else {
                self.view = self.proj_back.clone();
            }
        }
        if install {
            self.install_hit(ctx, h);
        }
    }

    // ----- panels -----

    // ----- breadcrumb navigation -----

    fn crumb_label(&self, v: &View) -> String {
        match v {
            View::Home => "Home".into(),
            View::Discover => "Discover".into(),
            View::Skins => "Skins".into(),
            View::Instances => "Instances".into(),
            View::SeedMap => "Seed Map".into(),
            View::Project => self.proj.as_ref().map(|(h, _)| h.lock().unwrap().title.clone()).unwrap_or_else(|| "Project".into()),
            View::Instance(id) => self.instances.iter().find(|i| &i.id == id).map(|i| i.name.clone()).unwrap_or_else(|| "Instance".into()),
        }
    }

    /// Dock navigation: starts a fresh trail.
    fn reset_trail(&mut self, v: View) {
        let l = self.crumb_label(&v);
        self.trail = vec![(v.clone(), l)];
        self.fwd.clear();
        self.last_view = v.clone();
        self.view = v;
    }

    /// Any other view change extends the trail (or rewinds it when the view is already in it).
    fn sync_trail(&mut self) {
        if self.view == self.last_view {
            return;
        }
        let v = self.view.clone();
        let label = self.crumb_label(&v);
        if v == View::Project {
            if matches!(self.trail.last(), Some((View::Project, _))) {
                self.trail.pop();
            }
            self.trail.push((v.clone(), label));
        } else if let Some(i) = self.trail.iter().position(|(x, _)| *x == v) {
            self.trail.truncate(i + 1);
        } else {
            self.trail.push((v.clone(), label));
        }
        self.fwd.clear();
        self.last_view = v;
    }

    fn go_to_crumb(&mut self, i: usize) {
        if i + 1 >= self.trail.len() {
            return;
        }
        let mut removed: Vec<(View, String)> = self.trail.drain(i + 1..).collect();
        removed.reverse();
        self.fwd.extend(removed);
        let v = self.trail[i].0.clone();
        self.last_view = v.clone();
        self.view = v;
    }

    fn go_back(&mut self) {
        if self.trail.len() > 1 {
            self.go_to_crumb(self.trail.len() - 2);
        }
    }

    fn go_forward(&mut self) {
        if let Some(c) = self.fwd.pop() {
            self.last_view = c.0.clone();
            self.view = c.0.clone();
            self.trail.push(c);
        }
    }

    // ----- panels -----

    fn top_bar(&mut self, root: &mut Ui) {
        let ctx = &root.ctx().clone();
        let (mut back, mut fwd, mut settings) = (false, false, false);
        let mut jump: Option<usize> = None;
        let (can_back, can_fwd, n) = (self.trail.len() > 1, !self.fwd.is_empty(), self.trail.len());
        let crumbs: Vec<String> = self.trail.iter().map(|(_, l)| ellipsize(l, 24)).collect();
        let wide = ctx.content_rect().width() > 1000.0;
        let glass_on = theme::glass();
        egui::Panel::top("top")
            .exact_size(60.0)
            .frame(Frame::NONE.fill(if glass_on { Color32::TRANSPARENT } else { col_panel() }).inner_margin(Margin::symmetric(18, 8)))
            .show(root, |ui| {
                if glass_on {
                    let sc = ctx.content_rect();
                    theme::paint_glass(ui, Rect::from_min_size(sc.min, vec2(sc.width(), 60.0)), theme::GlassKind::Bar, 0.0);
                }
                let drag = ui.interact(ui.max_rect(), egui::Id::new("titlebar_drag"), Sense::click_and_drag());
                if drag.drag_started() {
                    ctx.send_viewport_cmd(egui::ViewportCommand::StartDrag);
                }
                if drag.double_clicked() {
                    let m = ctx.input(|i| i.viewport().maximized.unwrap_or(false));
                    ctx.send_viewport_cmd(egui::ViewportCommand::Maximized(!m));
                }
                ui.horizontal_centered(|ui| {
                    let (r, _) = ui.allocate_exact_size(vec2(34.0, 34.0), Sense::hover());
                    let logo = icons::app_logo(ctx);
                    ui.painter().image(logo.id(), r, Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)), Color32::WHITE);
                    if wide {
                        ui.label(RichText::new("EmeraldLauncher").size(20.0).strong().color(TEXT));
                    }
                    ui.add_space(8.0);
                    if circ_btn(ui, "‹", can_back).clicked() && can_back {
                        back = true;
                    }
                    if circ_btn(ui, "›", can_fwd).clicked() && can_fwd {
                        fwd = true;
                    }
                    ui.add_space(4.0);
                    for (i, c) in crumbs.iter().enumerate() {
                        if i > 0 {
                            ui.label(RichText::new("›").size(16.0).color(MUTED));
                        }
                        let last = i + 1 == n;
                        let lbl = egui::Label::new(RichText::new(c).size(16.0).color(if last { TEXT } else { MUTED })).sense(Sense::click());
                        let r = ui.add(lbl);
                        if !last && r.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                            jump = Some(i);
                        }
                    }
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if win_btn(ui, 2).clicked() {
                            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                        }
                        if win_btn(ui, 1).clicked() {
                            let m = ctx.input(|i| i.viewport().maximized.unwrap_or(false));
                            ctx.send_viewport_cmd(egui::ViewportCommand::Maximized(!m));
                        }
                        if win_btn(ui, 0).clicked() {
                            ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(true));
                        }
                        ui.add_space(6.0);
                        if crate::theme::button(ui, "⚙", crate::theme::BtnKind::Soft, true, vec2(44.0, 36.0), 16.0).on_hover_text("App settings").clicked() {
                            settings = true;
                        }
                        let who = match &*self.account.lock().unwrap() {
                            Some(a) => format!("Playing as {}", a.name),
                            None => "Sign in".to_string(),
                        };
                        if crate::theme::button(ui, &who, crate::theme::BtnKind::Soft, true, vec2(0.0, 36.0), 14.0).on_hover_text("Microsoft account").clicked() {
                            self.account_open = true;
                        }
                        let (active, frac) = self.dl_summary();
                        let (dl_text, dl_kind) = if active > 0 {
                            (format!("⬇ {}%", (frac * 100.0) as u32), crate::theme::BtnKind::Primary)
                        } else {
                            ("⬇".to_string(), crate::theme::BtnKind::Soft)
                        };
                        if crate::theme::button(ui, &dl_text, dl_kind, true, vec2(44.0, 36.0), 14.0).on_hover_text("Downloads").clicked() {
                            self.show_dl = !self.show_dl;
                        }
                        theme::card_frame(ui, 18.0, 10, |ui| {
                                let n = self.running.lock().unwrap().len();
                                ui.horizontal(|ui| {
                                    let (r, _) = ui.allocate_exact_size(vec2(8.0, 8.0), Sense::hover());
                                    ui.painter().circle_filled(r.center(), 4.0, if n > 0 { col_accent() } else { MUTED });
                                    let t = if n == 0 { "No instances running".to_string() } else { format!("{n} running") };
                                    ui.label(RichText::new(t).color(if n > 0 { col_accent() } else { MUTED }).size(14.0));
                                });
                            });
                    });
                });
            });
        if back {
            self.go_back();
        }
        if fwd {
            self.go_forward();
        }
        if let Some(i) = jump {
            self.go_to_crumb(i);
        }
        if settings {
            self.app_settings_open = !self.app_settings_open;
        }
    }

    fn dock(&mut self, root: &mut Ui) {
        let ctx = &root.ctx().clone();
        let mut goto: Option<View> = None;
        let (mut toggle, mut start, mut stop) = (false, false, false);
        let mut sel_rect = Rect::NOTHING;
        let sel_id = self
            .dock_inst
            .clone()
            .filter(|id| self.instances.iter().any(|i| &i.id == id))
            .or_else(|| self.instances.first().map(|i| i.id.clone()));
        let sel_name = sel_id
            .as_ref()
            .and_then(|id| self.instances.iter().find(|i| &i.id == id))
            .map(|i| ellipsize(&i.name, 20))
            .unwrap_or_else(|| "No instance".to_string());
        let (sel_loader, sel_sub) = sel_id
            .as_ref()
            .and_then(|id| self.instances.iter().find(|i| &i.id == id))
            .map(|i| (i.loader.clone(), loader_sub(i)))
            .unwrap_or_else(|| ("vanilla".to_string(), String::new()));
        let is_running = sel_id.as_ref().map(|id| self.running.lock().unwrap().contains_key(id)).unwrap_or(false);
        let active_of = |v: &View| match v {
            View::Discover => matches!(self.view, View::Discover | View::Project),
            View::Home => self.view == View::Home,
            View::SeedMap => self.view == View::SeedMap,
            _ => matches!(self.view, View::Instances | View::Instance(_)),
        };
        let acts = [active_of(&View::Discover), active_of(&View::Home), active_of(&View::Instances), active_of(&View::SeedMap)];
        // Floating dock (no panel): the whole button cluster is centred horizontally near the bottom.
        let sc = ctx.content_rect();
        if theme::dock_variant() == 1 {
            // Variant 1: full-width bar docked to the bottom edge.
            egui::Panel::bottom("dock_bar")
                .exact_size(66.0)
                .frame(Frame::NONE.fill(if theme::glass() { Color32::TRANSPARENT } else { col_panel() }))
                .show(root, |ui| {
                    let bar = ui.max_rect();
                    if theme::glass() {
                        theme::paint_glass(ui, bar, theme::GlassKind::Bar, 0.0);
                    }
                    let (cy, acc) = (bar.center().y, col_accent());
                    {
                        let p = ui.painter();
                        let mut m = egui::epaint::Mesh::default();
                        let (a, b) = (acc.gamma_multiply(0.22), Color32::TRANSPARENT);
                        for (pos, col) in [(bar.left_top(), a), (bar.right_top(), a), (bar.right_top() + vec2(0.0, 16.0), b), (bar.left_top() + vec2(0.0, 16.0), b)] {
                            m.colored_vertex(pos, col);
                        }
                        m.add_triangle(0, 1, 2);
                        m.add_triangle(0, 2, 3);
                        p.add(egui::Shape::mesh(m));
                        p.line_segment([bar.left_top() + vec2(0.0, 0.75), bar.right_top() + vec2(0.0, 0.75)], Stroke::new(1.5, acc.gamma_multiply(0.85)));
                    }
                    let mut x = bar.left() + 28.0;
                    if bar.width() > 980.0 {
                        let lbl = Rect::from_min_size(egui::pos2(x, cy - 17.0), vec2(108.0, 34.0));
                        let p = ui.painter();
                        gradient_rrect(p, lbl, 12.0, mix(col_card(), col_card_hover(), 0.5), mix(col_card(), col_bg(), 0.3));
                        p.rect_stroke(lbl, CornerRadius::same(12), Stroke::new(1.0, col_card_hover()), egui::StrokeKind::Inside);
                        p.text(lbl.center(), Align2::CENTER_CENTER, "Instance:", FontId::proportional(13.0), TEXT);
                        x += 108.0 + 8.0;
                    }
                    // selector (menu opens upward)
                    let sr = Rect::from_min_size(egui::pos2(x, cy - 23.0), vec2(214.0, 46.0));
                    sel_rect = sr;
                    x += 214.0 + 24.0;
                    let resp = ui.allocate_rect(sr, Sense::click());
                    let t = ui.ctx().animate_bool_with_time(resp.id, resp.hovered() || self.dock_menu, 0.12);
                    let p = ui.painter();
                    if theme::glass() {
                        theme::paint_glass(ui, sr, theme::GlassKind::Card, 12.0);
                    } else {
                        gradient_rrect(p, sr, 12.0, mix(col_card(), col_card_hover(), 0.5), mix(col_card(), col_bg(), 0.3));
                    }
                    p.rect_stroke(sr, CornerRadius::same(12), Stroke::new(1.0, mix(col_card_hover(), acc, 0.7 * t)), egui::StrokeKind::Inside);
                    // keep the name clear of the dropdown arrow
                    let name_clip = Rect::from_min_max(sr.min, egui::pos2(sr.right() - 34.0, sr.bottom()));
                    let pc = p.with_clip_rect(name_clip);
                    draw_loader_icon(&pc, ctx, &sel_loader, Rect::from_center_size(sr.left_center() + vec2(24.0, 0.0), vec2(28.0, 28.0)));
                    pc.text(sr.left_center() + vec2(46.0, -8.0), Align2::LEFT_CENTER, &sel_name, FontId::proportional(14.0), TEXT);
                    pc.text(sr.left_center() + vec2(46.0, 10.0), Align2::LEFT_CENTER, &sel_sub, FontId::proportional(11.0), MUTED);
                    let ac = sr.right_center() - vec2(18.0, 0.0);
                    p.add(egui::Shape::convex_polygon(vec![ac + vec2(-5.0, -3.0), ac + vec2(5.0, -3.0), ac + vec2(0.0, 3.5)], TEXT, Stroke::NONE));
                    if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                        toggle = true;
                    }
                    // play / stop
                    let br = Rect::from_min_size(egui::pos2(x, cy - 25.0), vec2(132.0, 50.0));
                    x += 132.0 + 34.0;
                    let bresp = ui.allocate_rect(br, Sense::click());
                    let bt = ui.ctx().animate_bool_with_time(bresp.id, bresp.hovered(), 0.12);
                    let p = ui.painter();
                    let col = if is_running { DANGER } else { acc };
                    for i in 1..=5 {
                        let e = i as f32 * 2.0;
                        p.rect_filled(br.expand(e), CornerRadius::from(12.0 + e), col.gamma_multiply(0.09 * bt * (6 - i) as f32 / 5.0));
                    }
                    theme::glass_shadow(p, br, 12.0, 1.0);
                    if sel_id.is_some() {
                        theme::paint_button(p, br, 12.0, col, bt);
                    } else {
                        gradient_rrect(p, br, 12.0, col_card_hover(), col_card());
                    }
                    let on = if is_running { Color32::WHITE } else { col_on_accent() };
                    p.text(br.center(), Align2::CENTER_CENTER, if is_running { "⏹ Stop" } else { "▶ Play" }, FontId::proportional(19.0), on);
                    if bresp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() && sel_id.is_some() {
                        if is_running {
                            stop = true;
                        } else {
                            start = true;
                        }
                    }
                    let divider = |ui: &Ui, x: f32| {
                        ui.painter().line_segment([egui::pos2(x, cy - 22.0), egui::pos2(x, cy + 22.0)], Stroke::new(1.0, col_card_hover()));
                    };
                    divider(ui, x);
                    x += 34.0;
                    {
                        let rh = Rect::from_min_size(egui::pos2(x, cy - 26.0), vec2(84.0, 52.0));
                        let rd = Rect::from_min_size(egui::pos2(x + 84.0 + 6.0, cy - 26.0), vec2(120.0, 52.0));
                        let ri = Rect::from_min_size(egui::pos2(x + 84.0 + 6.0 + 120.0 + 24.0 + 12.0, cy - 26.0), vec2(100.0, 52.0));
                        let rs = Rect::from_min_size(egui::pos2(ri.right() + 6.0, cy - 26.0), vec2(110.0, 52.0));
                        dock_highlight(ui, &[(rh, acts[1]), (rd, acts[0]), (ri, acts[2]), (rs, acts[3])]);
                    }
                    for (icon, label, active, v, w, gap) in [
                        ("🏠", "Home", acts[1], View::Home, 84.0, 6.0),
                        ("🔍", "Discover", acts[0], View::Discover, 120.0, 24.0),
                    ] {
                        let r = Rect::from_min_size(egui::pos2(x, cy - 26.0), vec2(w, 52.0));
                        if dock_btn(ui, r, icon, label, active).clicked() {
                            goto = Some(v);
                        }
                        x += w + gap;
                    }
                    divider(ui, x - 12.0);
                    x += 12.0;
                    let r = Rect::from_min_size(egui::pos2(x, cy - 26.0), vec2(100.0, 52.0));
                    if dock_btn(ui, r, "📦", "Instance", acts[2]).clicked() {
                        goto = Some(View::Instances);
                    }
                    let r = Rect::from_min_size(egui::pos2(x + 100.0 + 6.0, cy - 26.0), vec2(110.0, 52.0));
                    if dock_btn(ui, r, "🗺", "Seed Map", acts[3]).clicked() {
                        goto = Some(View::SeedMap);
                    }
                });
        } else {
        egui::Area::new(egui::Id::new("dock_area"))
            .order(Order::Foreground)
            .fixed_pos(egui::pos2(sc.center().x - 391.0 - 63.0, sc.bottom() - 62.0 - 44.0))
            .show(ctx, |ui| {
                // cluster shifted left by half of the Seed Map button so it stays centred
                let c = egui::pos2(sc.center().x - 63.0, sc.bottom() - 62.0);
                let home = Rect::from_center_size(c, vec2(130.0, 88.0));
                let br = Rect::from_center_size(egui::pos2(home.left() - 12.0 - 38.0, c.y), vec2(76.0, 58.0));
                let sr = Rect::from_center_size(egui::pos2(br.left() - 8.0 - 115.0, c.y), vec2(230.0, 58.0));
                let disc = Rect::from_center_size(egui::pos2(home.right() + 12.0 + 60.0, c.y), vec2(120.0, 66.0));
                let inst = Rect::from_center_size(egui::pos2(disc.right() + 6.0 + 60.0, c.y), vec2(120.0, 66.0));
                let seed = Rect::from_center_size(egui::pos2(inst.right() + 6.0 + 60.0, c.y), vec2(120.0, 66.0));
                sel_rect = sr;
                dock_highlight(ui, &[(disc, acts[0]), (home, acts[1]), (inst, acts[2]), (seed, acts[3])]);
                for (icon, label, active, v, rect) in [
                    ("🔍", "Discover", acts[0], View::Discover, disc),
                    ("🏠", "Home", acts[1], View::Home, home),
                    ("📦", "Instance", acts[2], View::Instances, inst),
                    ("🗺", "Seed Map", acts[3], View::SeedMap, seed),
                ] {
                    if dock_btn(ui, rect, icon, label, active).clicked() {
                        goto = Some(v);
                    }
                }
                // instance selector (menu opens upward) + start button
                let resp = ui.allocate_rect(sr, Sense::click());
                let t = ui.ctx().animate_bool_with_time(resp.id, resp.hovered() || self.dock_menu, 0.12);
                let p = ui.painter();
                if theme::glass() {
                    theme::paint_glass(ui, sr, theme::GlassKind::Card, 16.0);
                } else {
                    gradient_rrect(p, sr, 16.0, mix(col_card(), col_card_hover(), 0.4 + 0.6 * t), mix(col_card(), col_bg(), 0.3));
                }
                p.rect_stroke(sr, CornerRadius::same(16), Stroke::new(1.0, col_accent().gamma_multiply(0.6 * t)), egui::StrokeKind::Inside);
                draw_loader_icon(p, ctx, &sel_loader, Rect::from_center_size(sr.left_center() + vec2(30.0, 0.0), vec2(30.0, 30.0)));
                let sub = if sel_sub.is_empty() { "INSTANCE".to_string() } else { sel_sub.clone() };
                p.text(sr.left_top() + vec2(54.0, 18.0), Align2::LEFT_CENTER, sub, FontId::proportional(10.5), MUTED);
                p.text(sr.left_top() + vec2(54.0, 39.0), Align2::LEFT_CENTER, &sel_name, FontId::proportional(14.0), TEXT);
                let ac = sr.right_center() - vec2(20.0, 0.0);
                p.add(egui::Shape::convex_polygon(vec![ac + vec2(-6.0, 3.0), ac + vec2(6.0, 3.0), ac + vec2(0.0, -4.0)], MUTED, Stroke::NONE));
                if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                    toggle = true;
                }
                let bresp = ui.allocate_rect(br, Sense::click());
                let bt = ui.ctx().animate_bool_with_time(bresp.id, bresp.hovered(), 0.12);
                let bb = Rect::from_center_size(br.center(), br.size() * (1.0 + 0.1 * bt));
                let p = ui.painter();
                let col = if is_running { DANGER } else { col_accent() };
                for i in 1..=5 {
                    let e = i as f32 * 2.0;
                    p.rect_filled(bb.expand(e), CornerRadius::from(16.0 + e), col.gamma_multiply(0.09 * bt * (6 - i) as f32 / 5.0));
                }
                theme::glass_shadow(p, bb, 16.0, 1.0);
                if sel_id.is_some() {
                    theme::paint_button(p, bb, 16.0, col, bt);
                } else {
                    gradient_rrect(p, bb, 16.0, col_card_hover(), col_card());
                }
                p.text(bb.center(), Align2::CENTER_CENTER, if is_running { "⏹" } else { "▶" }, FontId::proportional(30.0), if is_running { Color32::WHITE } else { col_on_accent() });
                if bresp.on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text(if is_running { "Stop" } else { "Start" }).clicked() && sel_id.is_some() {
                    if is_running {
                        stop = true;
                    } else {
                        start = true;
                    }
                }
            });
        }
        if toggle {
            self.dock_menu = !self.dock_menu;
        }
        if self.app_settings_open {
            self.dock_menu = false;
        }
        if self.dock_menu {
            let mut pick: Option<String> = None;
            let area = egui::Area::new(egui::Id::new("dock_inst_menu"))
                .order(Order::Foreground)
                .fixed_pos(sel_rect.left_top() - vec2(0.0, 8.0))
                .pivot(Align2::LEFT_BOTTOM)
                .show(ctx, |ui| {
                    theme::surface_frame(ui, theme::GlassKind::Modal, 12.0, 8, |ui| {
                        // Same width as the selector it opens from.
                        ui.set_width((sel_rect.width() - 16.0).max(200.0));
                        if self.instances.is_empty() {
                            ui.label(RichText::new("No instances yet").color(MUTED));
                        }
                        ScrollArea::vertical().max_height(240.0).auto_shrink([false, true]).show(ui, |ui| {
                            for inst in &self.instances {
                                let sel = sel_id.as_deref() == Some(inst.id.as_str());
                                let (rect, r) = ui.allocate_exact_size(vec2(ui.available_width(), 42.0), Sense::click());
                                if sel || r.hovered() {
                                    if sel {
                                        gradient_rrect(ui.painter(), rect, 10.0, col_accent().gamma_multiply(0.34), col_accent().gamma_multiply(0.14));
                                    } else {
                                        ui.painter().rect_filled(rect, CornerRadius::same(10), Color32::from_white_alpha(22));
                                    }
                                }
                                draw_loader_icon(ui.painter(), ctx, &inst.loader, Rect::from_center_size(rect.left_center() + vec2(22.0, 0.0), vec2(26.0, 26.0)));
                                ui.painter().text(rect.left_center() + vec2(44.0, -8.0), Align2::LEFT_CENTER, ellipsize(&inst.name, 20), FontId::proportional(14.0), TEXT);
                                ui.painter().text(rect.left_center() + vec2(44.0, 10.0), Align2::LEFT_CENTER, loader_sub(inst), FontId::proportional(11.0), MUTED);
                                if r.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                                    pick = Some(inst.id.clone());
                                }
                            }
                        });
                    });
                });
            if let Some(id) = pick {
                self.dock_inst = Some(id);
                self.dock_menu = false;
            } else if ctx.input(|i| i.pointer.any_click()) {
                let pos = ctx.input(|i| i.pointer.interact_pos());
                if pos.map(|p| !area.response.rect.contains(p) && !sel_rect.contains(p)).unwrap_or(true) {
                    self.dock_menu = false;
                }
            }
        }
        if start {
            if let Some(id) = sel_id.clone() {
                self.play(ctx, &id);
            }
        }
        if stop {
            if let Some(id) = &sel_id {
                launch::stop(&self.running, id);
            }
        }
        if let Some(v) = goto {
            if v == View::Discover {
                self.discover_for = None;
                self.discover_started = false;
            }
            self.reset_trail(v);
        }
    }

    /// Home: interactive player head in the middle; click opens the skin tab.
    fn home(&mut self, ui: &mut Ui, ctx: &egui::Context) {
        let who = match &*self.account.lock().unwrap() {
            Some(a) => a.name.clone(),
            None => "Guest".to_string(),
        };
        let size = (ui.available_height() - 130.0).clamp(200.0, 360.0);
        let mut open_skins = false;
        ui.vertical_centered(|ui| {
            let galley = ui.painter().layout_no_wrap(who, FontId::proportional(22.0), TEXT);
            let tag_h = galley.size().y + 14.0;
            // put the head itself at the vertical centre of the window
            let head_top = ctx.content_rect().center().y - size / 2.0;
            ui.add_space((head_top - ui.cursor().min.y - tag_h - 6.0).max(4.0));
            let (tag, _) = ui.allocate_exact_size(galley.size() + vec2(32.0, 14.0), Sense::hover());
            ui.painter().rect_filled(tag, CornerRadius::same(8), Color32::from_black_alpha(190));
            ui.painter().galley(tag.center() - galley.size() / 2.0, galley, TEXT);
            ui.add_space(6.0);
            open_skins = self.skins.hero_head(ui, ctx, &self.account, size);
            ui.label(RichText::new("Click the head to customize your skin").size(13.0).color(MUTED));
        });
        if open_skins {
            self.view = View::Skins;
        }
    }

    fn instances_page(&mut self, ui: &mut Ui) {
        let mut goto = None;
        let mut new = false;
        ui.horizontal(|ui| {
            ui.heading("Instances");
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if accent_button(ui, "+ New instance").clicked() {
                    new = true;
                }
            });
        });
        ui.add_space(6.0);
        if self.instances.is_empty() {
            card(ui, |ui| {
                ui.label(RichText::new("No instances yet. Create one to download any Minecraft version.").color(MUTED));
            });
        }
        ScrollArea::vertical().show(ui, |ui| {
            let (_cols, cw) = grid_cols(ui.available_width() - 6.0, 270.0, 14.0);
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = vec2(14.0, 14.0);
                for inst in &self.instances {
                    const THUMB: f32 = 118.0;
                    let (full, resp) = ui.allocate_exact_size(vec2(cw, 104.0 + THUMB), Sense::click());
                    let rr = CornerRadius::same(14);
                    let hov = resp.hovered();
                    let t = tile_color(&inst.name);
                    theme::tile_bg(ui, full, 14.0, mix(col_card(), t, if hov { 0.30 } else { 0.17 }), mix(col_card(), Color32::BLACK, 0.25));
                    // top: map of the last played world around the player's last position
                    let top = Rect::from_min_size(full.min, vec2(cw, THUMB));
                    if !self.thumbs.paint(ui, top, inst, 14) {
                        let p = ui.painter();
                        p.rect_filled(top, CornerRadius { nw: 14, ne: 14, sw: 0, se: 0 }, Color32::from_black_alpha(40));
                        p.text(top.center(), Align2::CENTER_CENTER, "🗺  No world played yet", FontId::proportional(12.5), MUTED);
                    }
                    ui.painter().line_segment([top.left_bottom(), top.right_bottom()], Stroke::new(1.0, col_card_hover()));
                    ui.painter().rect_stroke(full, rr, Stroke::new(1.0, if hov { col_accent_dim() } else { col_card_hover() }), egui::StrokeKind::Inside);
                    let rect = Rect::from_min_max(egui::pos2(full.left(), top.bottom()), full.max);
                    let p = ui.painter();
                    draw_tile(p, Rect::from_min_size(rect.min + vec2(20.0, 20.0), vec2(64.0, 64.0)), &inst.name);
                    p.text(
                        rect.min + vec2(100.0, 41.0),
                        Align2::LEFT_CENTER,
                        ellipsize(&inst.name, 13),
                        FontId::proportional(18.0),
                        TEXT,
                    );
                    p.text(
                        rect.min + vec2(100.0, 65.0),
                        Align2::LEFT_CENTER,
                        if inst.loader == "vanilla" {
                            format!("{} {}", kind_label(&inst.kind), ellipsize(&inst.version, 12))
                        } else {
                            format!("{} {}", loader::label(&inst.loader), ellipsize(&inst.version, 12))
                        },
                        FontId::proportional(13.0),
                        MUTED,
                    );
                    if resp.clicked() {
                        goto = Some(View::Instance(inst.id.clone()));
                    }
                }
            });
            ui.add_space(DOCK_CLEAR);
        });
        if let Some(v) = goto {
            self.view = v;
        }
        if new {
            self.new_open = true;
        }
    }

    fn instance_page(&mut self, ui: &mut Ui, ctx: &egui::Context, id: &str) {
        let Some(inst) = self.instances.iter().find(|i| i.id == id).cloned() else {
            self.view = View::Instances;
            return;
        };
        let (mut play, mut settings, mut stop, mut update_pack) = (false, false, false, false);
        let mut open_map: Option<nbt::WorldInfo> = None;
        let is_running = self.running.lock().unwrap().contains_key(id);
        ui.horizontal(|ui| {
            let (rect, _) = ui.allocate_exact_size(vec2(60.0, 60.0), Sense::hover());
            draw_tile(ui.painter(), rect, &inst.name);
            ui.vertical(|ui| {
                ui.heading(inst.name.as_str());
                let jar = if store::jar_path(&inst.version).exists() { "jar ready" } else { "jar not downloaded" };
                ui.label(
                    RichText::new(format!("{} {}  •  {}  •  {} MB", kind_label(&inst.kind), inst.version, jar, inst.max_ram))
                        .color(MUTED),
                );
                if inst.loader != "vanilla" {
                    let state = if loader::installed(&inst.loader, &inst.version, &inst.loader_version).is_some() {
                        "installed"
                    } else {
                        "not installed"
                    };
                    ui.label(
                        RichText::new(format!("{} {}  •  {state}", loader::label(&inst.loader), inst.loader_version))
                            .color(MUTED),
                    );
                }
            });
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if crate::theme::button(ui, "⚙", crate::theme::BtnKind::Soft, true, vec2(46.0, 46.0), 18.0).on_hover_text("Instance settings").clicked() {
                    settings = true;
                }
                if is_running {
                    if crate::theme::button(ui, "⏹  Stop", crate::theme::BtnKind::Danger, true, vec2(140.0, 46.0), 18.0).clicked() {
                        stop = true;
                    }
                } else if crate::theme::button(ui, "▶  Play", crate::theme::BtnKind::Primary, true, vec2(140.0, 46.0), 18.0).clicked() {
                    play = true;
                }
            });
        });
        ui.separator();
        ui.horizontal(|ui| {
            for (t, l) in [(Tab::Content, "Content"), (Tab::Files, "Files"), (Tab::Worlds, "Worlds"), (Tab::Logs, "Logs")] {
                if chip(ui, self.tab == t, l).clicked() {
                    self.tab = t;
                }
            }
        });
        let dir = store::instance_dir(&inst.id);
        match self.tab {
            Tab::Content => {
                let folder = CONTENT_KINDS[self.content_sub].0;
                let cdir = dir.join(folder);
                let mut items = store::content(&inst.id, folder);
                if folder == "mods" {
                    items.retain(|n| cdir.join(n).is_file());
                }
                let mut remove: Option<String> = None;
                let mut details: Option<String> = None;
                ui.horizontal(|ui| {
                    for (i, (_, l)) in CONTENT_KINDS.iter().enumerate() {
                        if chip(ui, self.content_sub == i, l).clicked() {
                            self.content_sub = i;
                        }
                    }
                });
                ui.horizontal(|ui| {
                    if accent_button(ui, "+ Add file").clicked() {
                        let exts: &[&str] = if folder == "mods" { &["jar"] } else { &["zip"] };
                        if let Some(files) = rfd::FileDialog::new().add_filter("Content", exts).pick_files() {
                            let _ = std::fs::create_dir_all(&cdir);
                            for f in files {
                                if let Some(n) = f.file_name() {
                                    let _ = std::fs::copy(&f, cdir.join(n));
                                }
                            }
                        }
                    }
                    if crate::theme::btn(ui, "Browse content").clicked() {
                        self.discover_for = Some(id.to_string());
                        self.disc_type = self.content_sub;
                        self.discover_started = false;
                        self.view = View::Discover;
                    }
                    if !inst.modpack_id.is_empty() && crate::theme::btn(ui, "⟳ Update modpack").clicked() {
                        update_pack = true;
                    }
                    ui.label(RichText::new(format!("{} items", items.len())).color(MUTED));
                });
                if items.is_empty() {
                    card(ui, |ui| {
                        ui.label(RichText::new("Nothing installed here. Add files or browse content.").color(MUTED));
                    });
                }
                let mut budget = 6usize;
                ScrollArea::vertical().auto_shrink([false, true]).show(ui, |ui| {
                    for m in &items {
                        match content_row(ui, ctx, &self.icons, &mut self.metas, &mut budget, &cdir, folder, m) {
                            1 => remove = Some(m.clone()),
                            2 => details = Some(m.clone()),
                            _ => {}
                        }
                    }
                });
                if let Some(m) = remove {
                    let p = cdir.join(&m);
                    let _ = if p.is_dir() { std::fs::remove_dir_all(&p) } else { std::fs::remove_file(&p) };
                    self.metas.remove(&p.to_string_lossy().to_string());
                }
                if let Some(m) = details {
                    let p = cdir.join(&m);
                    let meta = self.metas.get(&p.to_string_lossy().to_string()).cloned().unwrap_or_default();
                    self.open_installed(ctx, p, meta);
                }
            }
            Tab::Files => {
                card(ui, |ui| {
                    ui.label(RichText::new(dir.display().to_string()).monospace().color(MUTED));
                    let jar = store::jar_path(&inst.version);
                    let size = std::fs::metadata(&jar).map(|m| fmt_bytes(m.len())).unwrap_or_else(|_| "missing".into());
                    ui.label(format!("Client jar {}: {}", inst.version, size));
                    if crate::theme::btn(ui, "📂 Open instance folder").clicked() {
                        store::open_folder(&dir);
                    }
                });
            }
            Tab::Worlds => {
                let worlds = store::worlds(&inst.id);
                if worlds.is_empty() {
                    card(ui, |ui| {
                        ui.label(RichText::new("No worlds yet.").color(MUTED));
                    });
                }
                let infos = nbt::instance_worlds(&store::instance_dir(&inst.id));
                for w in worlds {
                    let info = infos.iter().find(|i| i.folder.file_name().map(|n| n.to_string_lossy() == w.as_str()).unwrap_or(false));
                    card(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.vertical(|ui| {
                                ui.label(w.as_str());
                                if let Some(i) = info {
                                    let mut sub = Vec::new();
                                    if let Some(seed) = i.seed {
                                        sub.push(format!("Seed {seed}"));
                                    }
                                    if let Some(v) = &i.version {
                                        sub.push(v.clone());
                                    }
                                    if let Some((p, _)) = i.player {
                                        sub.push(format!("Last at {:.0}, {:.0}, {:.0}", p[0], p[1], p[2]));
                                    }
                                    ui.label(RichText::new(sub.join("  •  ")).color(MUTED).size(12.5));
                                }
                            });
                            if let Some(i) = info.filter(|i| i.seed.is_some()) {
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    if theme::button(ui, "🗺 Open in Seed Map", theme::BtnKind::Soft, true, vec2(0.0, 30.0), 13.0).clicked() {
                                        open_map = Some(i.clone());
                                    }
                                });
                            }
                        });
                    });
                }
            }
            Tab::Logs => {
                // no per-frame clone: only the visible rows are laid out, straight from the shared buffer
                let logs = self.logs.lock().unwrap();
                let lines: &[String] = logs.get(id).map(|v| v.as_slice()).unwrap_or(&[]);
                card(ui, |ui| {
                    if lines.is_empty() {
                        ui.label(RichText::new("No logs yet.").color(MUTED));
                        return;
                    }
                    let row_h = ui.text_style_height(&egui::TextStyle::Monospace);
                    ScrollArea::vertical().stick_to_bottom(true).max_height(360.0).auto_shrink([false, true]).show_rows(ui, row_h, lines.len(), |ui, range| {
                        for l in &lines[range] {
                            ui.add(egui::Label::new(RichText::new(l.as_str()).monospace().color(MUTED)).truncate());
                        }
                    });
                });
            }
        }
        if update_pack {
            self.open_pick(ctx, inst.modpack_id.clone(), Some(id.to_string()));
        }
        if play {
            self.play(ctx, id);
        }
        if stop {
            launch::stop(&self.running, id);
        }
        if settings {
            self.settings_open = true;
        }
        if let Some(w) = open_map {
            self.seedmap.open_world(&w, &inst.version);
            self.view = View::SeedMap;
        }
    }

    fn discover(&mut self, ui: &mut Ui, ctx: &egui::Context) {
        if !self.discover_started {
            self.discover_started = true;
            if self.disc_type < DISC_TYPES.len() {
                self.run_search(ctx);
            }
        }
        let target = self.discover_instance();
        if target.is_none() {
            self.discover_for = None;
        }
        ui.heading("Discover");
        let (mut go, mut clear) = (false, false);
        if let Some(t) = &target {
            ui.horizontal(|ui| {
                let l = if t.loader == "vanilla" { "Vanilla".to_string() } else { loader::label(&t.loader).to_string() };
                ui.label(RichText::new(format!("Installing into {}  •  {l} {}", t.name, t.version)).color(col_accent()));
                if crate::theme::btn_small(ui, "✖ Any instance").clicked() {
                    clear = true;
                }
            });
        }
        let before = self.disc_type;
        ui.horizontal(|ui| {
            for (i, (_, l)) in DISC_TYPES.iter().enumerate() {
                if chip(ui, self.disc_type == i, l).clicked() {
                    self.disc_type = i;
                }
            }
            if chip(ui, self.disc_type == DISC_TYPES.len(), "Modpacks").clicked() {
                self.disc_type = DISC_TYPES.len();
            }
        });
        if self.disc_type == DISC_TYPES.len() {
            self.modpacks(ui, ctx);
            return;
        }
        if before != self.disc_type {
            go = true;
        }
        ui.horizontal(|ui| {
            let r = ui.add(
                egui::TextEdit::singleline(&mut self.query)
                    .hint_text("Search Modrinth & CurseForge")
                    .desired_width(360.0),
            );
            if r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                go = true;
            }
            if accent_button(ui, "Search").clicked() {
                go = true;
            }
        });
        if !curseforge::available() {
            ui.label(RichText::new("CurseForge is off (no API key configured); showing Modrinth only.").size(11.0).color(MUTED));
        }
        if go {
            self.run_search(ctx);
        }
        let state = self.hits.lock().unwrap().clone();
        let mut chosen: Option<modrinth::Hit> = None;
        let mut opened: Option<modrinth::Hit> = None;
        match &state {
            None => {
                ui.label(RichText::new("Searching…").color(MUTED));
            }
            Some(Err(e)) => {
                ui.label(RichText::new(format!("Error: {e}")).color(DANGER));
            }
            Some(Ok(hits)) => {
                if hits.is_empty() {
                    ui.label(RichText::new("Nothing found for this version and loader.").color(MUTED));
                }
                let pages = ((hits.len() + PER_PAGE - 1) / PER_PAGE).max(1);
                if self.disc_page >= pages {
                    self.disc_page = pages - 1;
                }
                pager(ui, &mut self.disc_page, hits.len());
                let start = self.disc_page * PER_PAGE;
                let max_h = ui.available_height().max(160.0);
                ScrollArea::vertical().max_height(max_h).auto_shrink([false, true]).show(ui, |ui| {
                    for h in hits.iter().skip(start).take(PER_PAGE) {
                        match hit_row(ui, ctx, &self.icons, h, "⬇ Install") {
                            1 => chosen = Some(h.clone()),
                            2 => opened = Some(h.clone()),
                            _ => {}
                        }
                    }
                    ui.add_space(DOCK_CLEAR);
                });
            }
        }
        if let Some(h) = opened {
            self.open_project(ctx, h);
            return;
        }
        if let Some(h) = chosen {
            self.install_hit(ctx, h);
        }
        if clear {
            self.discover_for = None;
            self.discover_started = false;
        }
    }

    fn modpacks(&mut self, ui: &mut Ui, ctx: &egui::Context) {
        if !self.pack_started {
            self.pack_started = true;
            self.run_pack_search(ctx);
        }
        let (mut go, mut import) = (false, false);
        ui.horizontal(|ui| {
            let r = ui.add(
                egui::TextEdit::singleline(&mut self.pack_query)
                    .hint_text("Search modpacks on Modrinth")
                    .desired_width(320.0),
            );
            if r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                go = true;
            }
            if accent_button(ui, "Search").clicked() {
                go = true;
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if crate::theme::btn(ui, "📥 Import .mrpack / CurseForge .zip").clicked() {
                    import = true;
                }
            });
        });
        if !curseforge::available() {
            ui.label(RichText::new("CurseForge is off (no API key configured); showing Modrinth only.").size(11.0).color(MUTED));
        }
        if go {
            self.run_pack_search(ctx);
        }
        if import {
            if let Some(p) = rfd::FileDialog::new().add_filter("Modpack", &["mrpack", "zip"]).pick_file() {
                modpack::start(modpack::Source::File(p), None, self.modpack_env(ctx));
                self.show_dl = true;
            }
        }
        let state = self.pack_hits.lock().unwrap().clone();
        let mut chosen: Option<String> = None;
        let mut opened: Option<modrinth::Hit> = None;
        match &state {
            None => {
                ui.label(RichText::new("Searching…").color(MUTED));
            }
            Some(Err(e)) => {
                ui.label(RichText::new(format!("Error: {e}")).color(DANGER));
            }
            Some(Ok(hits)) => {
                let pages = ((hits.len() + PER_PAGE - 1) / PER_PAGE).max(1);
                if self.pack_page >= pages {
                    self.pack_page = pages - 1;
                }
                pager(ui, &mut self.pack_page, hits.len());
                let start = self.pack_page * PER_PAGE;
                let max_h = ui.available_height().max(160.0);
                ScrollArea::vertical().max_height(max_h).auto_shrink([false, true]).show(ui, |ui| {
                    for h in hits.iter().skip(start).take(PER_PAGE) {
                        match hit_row(ui, ctx, &self.icons, h, "⬇ Install") {
                            1 => chosen = Some(h.id.clone()),
                            2 => opened = Some(h.clone()),
                            _ => {}
                        }
                    }
                    ui.add_space(DOCK_CLEAR);
                });
            }
        }
        if let Some(h) = opened {
            self.open_project(ctx, h);
            return;
        }
        if let Some(id) = chosen {
            self.open_pick(ctx, id, None);
        }
    }

    // ----- install windows -----

    fn dest_window(&mut self, ctx: &egui::Context) {
        let Some(mut pick) = self.install_pick.take() else { return };
        if self.instances.is_empty() {
            return;
        }
        let (mut open, mut go, mut new) = (true, false, false);
        if pick.sel >= self.instances.len() {
            pick.sel = 0;
        }
        theme::glass_window(ctx, "Install to…", Some(380.0), Some(&mut open), Align2::CENTER_CENTER, [0.0, 0.0], |ui| {
                ui.set_width(380.0);
                ui.label(RichText::new(pick.title.as_str()).size(18.0).color(col_accent()));
                ui.label(RichText::new("Choose where this goes.").color(MUTED));
                let cur = &self.instances[pick.sel];
                egui::ComboBox::from_label("Instance")
                    .selected_text(format!("{} ({} {})", cur.name, loader::label(&cur.loader), cur.version))
                    .show_ui(ui, |ui| {
                        for (i, inst) in self.instances.iter().enumerate() {
                            let t = format!("{} ({} {})", inst.name, loader::label(&inst.loader), inst.version);
                            ui.selectable_value(&mut pick.sel, i, t);
                        }
                    });
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    if accent_button(ui, "Install").clicked() {
                        go = true;
                    }
                    if crate::theme::btn(ui, "+ New instance").clicked() {
                        new = true;
                    }
                });
            });
        if go {
            let inst = self.instances[pick.sel].clone();
            self.install_content(ctx, inst, &pick);
            open = false;
        }
        if new {
            self.pending_mod = Some(pick.clone());
            self.new_open = true;
            open = false;
        }
        if open {
            self.install_pick = Some(pick);
        }
    }

    fn pick_window(&mut self, ctx: &egui::Context) {
        let Some(pick) = self.pack_pick.as_mut() else { return };
        let (project, update_id) = (pick.project.clone(), pick.update.clone());
        let updating = update_id.is_some();
        let (mut open, mut install) = (true, None::<modrinth::Version>);
        theme::glass_window(ctx, if updating { "Update modpack" } else { "Install modpack" }, Some(440.0), Some(&mut open), Align2::CENTER_CENTER, [0.0, 0.0], |ui| {
                ui.set_width(440.0);
                let g = pick.versions.lock().unwrap();
                match &*g {
                    None => {
                        ui.label(RichText::new("Loading versions…").color(MUTED));
                    }
                    Some(Err(e)) => {
                        ui.label(RichText::new(e.as_str()).color(DANGER));
                    }
                    Some(Ok(l)) if l.is_empty() => {
                        ui.label(RichText::new("No versions published.").color(MUTED));
                    }
                    Some(Ok(l)) => {
                        if pick.sel >= l.len() {
                            pick.sel = 0;
                        }
                        egui::ComboBox::from_label("Version")
                            .selected_text(ellipsize(&l[pick.sel].label(), 46))
                            .show_ui(ui, |ui| {
                                for (i, v) in l.iter().enumerate() {
                                    ui.selectable_value(&mut pick.sel, i, v.label());
                                }
                            });
                        ui.add_space(6.0);
                        if accent_button(ui, if updating { "Update" } else { "Install" }).clicked() {
                            install = Some(l[pick.sel].clone());
                        }
                    }
                }
            });
        if let Some(v) = install {
            let upd = update_id.and_then(|id| self.instances.iter().find(|i| i.id == id).cloned());
            let src = modpack::Source::Url { url: v.url, filename: v.filename, project, version: v.id };
            modpack::start(src, upd, self.modpack_env(ctx));
            self.show_dl = true;
            open = false;
        }
        if !open {
            self.pack_pick = None;
        }
    }

    fn placeholder(ui: &mut Ui, title: &str, text: &str) {
        ui.heading(title);
        card(ui, |ui| {
            ui.label(RichText::new(text).color(MUTED));
        });
    }

    // ----- windows -----

    fn new_window(&mut self, ctx: &egui::Context) {
        if !self.new_open {
            return;
        }
        let mut open = true;
        let mut create = false;
        let kind_before = self.new_kind;
        let versions = self.versions_of_kind(KINDS[self.new_kind].0);
        let loaded = matches!(&*self.manifest.lock().unwrap(), Some(Ok(_)));
        theme::glass_window(ctx, "New instance", Some(340.0), Some(&mut open), Align2::CENTER_CENTER, [0.0, 0.0], |ui| {
                ui.set_width(340.0);
                ui.label("Name");
                ui.add(egui::TextEdit::singleline(&mut self.new_name).hint_text("My instance").desired_width(f32::INFINITY));
                egui::ComboBox::from_label("Type")
                    .selected_text(KINDS[self.new_kind].1)
                    .show_ui(ui, |ui| {
                        for (i, k) in KINDS.iter().enumerate() {
                            ui.selectable_value(&mut self.new_kind, i, k.1);
                        }
                    });
                if kind_before != self.new_kind || !versions.iter().any(|v| v.id == self.new_version) {
                    self.new_version = versions.first().map(|v| v.id.clone()).unwrap_or_default();
                }
                egui::ComboBox::from_label("Version")
                    .selected_text(if loaded { self.new_version.as_str() } else { "loading…" })
                    .show_ui(ui, |ui| {
                        for v in &versions {
                            ui.selectable_value(&mut self.new_version, v.id.clone(), v.id.as_str());
                        }
                    });
                egui::ComboBox::from_label("Loader")
                    .selected_text(loader::LOADERS[self.new_loader].1)
                    .show_ui(ui, |ui| {
                        for (i, l) in loader::LOADERS.iter().enumerate() {
                            ui.selectable_value(&mut self.new_loader, i, l.1);
                        }
                    });
                self.refresh_loader_list(ui.ctx());
                let mut ready = !self.new_version.is_empty();
                if self.new_loader > 0 {
                    let mut retry = false;
                    match &*self.loader_list.lock().unwrap() {
                        None => {
                            ui.label(RichText::new("Loading loader versions…").color(MUTED));
                        }
                        Some(Err(e)) => {
                            ui.label(RichText::new(e.as_str()).color(DANGER));
                            retry = crate::theme::btn(ui, "Retry").clicked();
                        }
                        Some(Ok(list)) if list.is_empty() => {
                            ui.label(RichText::new("Not available for this Minecraft version.").color(DANGER));
                        }
                        Some(Ok(list)) => {
                            if !list.contains(&self.new_loader_version) {
                                self.new_loader_version = loader::preferred(list);
                            }
                            egui::ComboBox::from_label("Loader version")
                                .selected_text(self.new_loader_version.as_str())
                                .show_ui(ui, |ui| {
                                    for v in list {
                                        ui.selectable_value(&mut self.new_loader_version, v.clone(), v.as_str());
                                    }
                                });
                        }
                    }
                    if retry {
                        self.loader_key = (0, String::new());
                    }
                    ready &= !self.new_loader_version.is_empty();
                }
                ui.add_space(6.0);
                if ui.add_enabled_ui(ready, |ui| accent_button(ui, "Create & download")).inner.clicked() {
                    create = true;
                }
            });
        if create {
            let name = if self.new_name.trim().is_empty() { "New instance".to_string() } else { self.new_name.trim().to_string() };
            let inst = store::Instance {
                id: store::new_id(&name),
                name,
                version: self.new_version.clone(),
                kind: KINDS[self.new_kind].0.to_string(),
                loader: loader::LOADERS[self.new_loader].0.to_string(),
                loader_version: if self.new_loader == 0 { String::new() } else { self.new_loader_version.clone() },
                modpack_id: String::new(),
                modpack_version: String::new(),
                max_ram: 2048,
                java: "java".into(),
                extra: Default::default(),
            };
            let id = inst.id.clone();
            let _ = std::fs::create_dir_all(store::instance_dir(&id).join("mods"));
            self.instances.push(inst.clone());
            store::save(&self.instances);
            if let Some(entry) = self.find_entry(&inst.version) {
                self.install_instance(ctx, inst.clone(), entry);
                self.show_dl = true;
            }
            if let Some(p) = self.pending_mod.take() {
                self.install_content(ctx, inst.clone(), &p);
            }
            self.new_name.clear();
            self.view = View::Instance(id);
            open = false;
        }
        self.new_open = open;
        if !open {
            self.pending_mod = None;
        }
    }

    /// Instance settings (tabs modelled on the Modrinth app): General, Installation, Window,
    /// Java and memory, Launch hooks.
    fn settings_window(&mut self, ctx: &egui::Context) {
        if !self.settings_open {
            return;
        }
        let View::Instance(id) = self.view.clone() else {
            self.settings_open = false;
            return;
        };
        let Some(idx) = self.instances.iter().position(|i| i.id == id) else {
            self.settings_open = false;
            return;
        };
        const TABS: [&str; 5] = ["General", "Installation", "Window", "Java and memory", "Launch hooks"];
        const W: f32 = 520.0;
        // Fixed content height: every tab has the same window size, longer tabs scroll.
        const H: f32 = 380.0;
        let (mut open, mut delete, mut changed, mut duplicate) = (true, false, false, false);
        let mut tab = self.inst_tab.min(TABS.len() as u8 - 1);
        let running = self.running.lock().unwrap().contains_key(&id);
        theme::glass_window(ctx, "Instance settings", Some(W), Some(&mut open), Align2::CENTER_CENTER, [0.0, 0.0], |ui| {
            ui.set_width(W);
            let inst = &mut self.instances[idx];
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
                for (i, t) in TABS.iter().enumerate() {
                    if chip(ui, tab == i as u8, t).clicked() {
                        tab = i as u8;
                    }
                }
            });
            ui.separator();
            let hint = |ui: &mut Ui, t: &str| {
                ui.label(RichText::new(t).size(12.5).color(MUTED));
            };
            let head = |ui: &mut Ui, t: &str| {
                ui.label(RichText::new(t).size(15.0).strong().color(TEXT));
            };
            fn wide(s: &mut String) -> egui::TextEdit<'_> {
                egui::TextEdit::singleline(s).desired_width(f32::INFINITY)
            }
            egui::ScrollArea::vertical().auto_shrink([false, false]).max_height(H).min_scrolled_height(H).show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.spacing_mut().item_spacing.y = 8.0;
                match tab {
                    0 => {
                        head(ui, "Name");
                        changed |= ui.add(wide(&mut inst.name)).changed();
                        ui.add_space(4.0);
                        head(ui, "Instance folder");
                        hint(ui, &store::instance_dir(&inst.id).display().to_string());
                        if crate::theme::btn(ui, "Open folder").clicked() {
                            store::open_folder(&store::instance_dir(&inst.id));
                        }
                        ui.add_space(4.0);
                        head(ui, "Duplicate instance");
                        hint(ui, "Creates a copy with all files, mods and worlds. It is not linked to the original.");
                        if crate::theme::button(ui, "Duplicate", crate::theme::BtnKind::Soft, !running, vec2(0.0, 30.0), 14.0).clicked() {
                            duplicate = true;
                        }
                        ui.add_space(4.0);
                        head(ui, "Delete instance");
                        hint(ui, "Permanently deletes the instance and everything in it. This cannot be undone.");
                        let confirm_id = egui::Id::new(("delete_confirm", &inst.id));
                        let armed = ui.data(|d| d.get_temp::<bool>(confirm_id)).unwrap_or(false);
                        let label = if armed { "Click again to delete" } else { "Delete instance" };
                        if crate::theme::button(ui, label, crate::theme::BtnKind::DangerSoft, !running, vec2(0.0, 30.0), 14.0).clicked() {
                            if armed {
                                delete = true;
                            } else {
                                ui.data_mut(|d| d.insert_temp(confirm_id, true));
                            }
                        }
                        if running {
                            hint(ui, "Stop the instance to duplicate or delete it.");
                        }
                    }
                    1 => {
                        head(ui, "Platform");
                        ui.label(loader::label(&inst.loader));
                        head(ui, "Game version");
                        ui.label(format!("{} {}", kind_label(&inst.kind), inst.version));
                        if inst.loader != "vanilla" {
                            head(ui, "Loader version");
                            let state = if loader::installed(&inst.loader, &inst.version, &inst.loader_version).is_some() { "installed" } else { "not installed" };
                            ui.label(format!("{}  •  {state}", inst.loader_version));
                        }
                        if !inst.modpack_id.is_empty() {
                            head(ui, "Modpack");
                            ui.label(format!("{}  •  version {}", inst.modpack_id, inst.modpack_version));
                            hint(ui, "Update it from the instance page.");
                        }
                        ui.add_space(4.0);
                        hint(ui, "The game version and loader are fixed when an instance is created. Create a new instance to change them.");
                        if crate::theme::btn(ui, "Open mods folder").clicked() {
                            store::open_folder(&store::instance_dir(&inst.id).join("mods"));
                        }
                    }
                    2 => {
                        head(ui, "Fullscreen");
                        hint(ui, "Start the game in fullscreen (--fullscreen).");
                        changed |= ui.checkbox(&mut inst.extra.fullscreen, "Launch in fullscreen").changed();
                        ui.add_space(4.0);
                        head(ui, "Window size");
                        hint(ui, "Width and height of the game window. 0 keeps the game default.");
                        ui.add_enabled_ui(!inst.extra.fullscreen, |ui| {
                            ui.horizontal(|ui| {
                                ui.label("Width");
                                changed |= ui.add(egui::DragValue::new(&mut inst.extra.width).range(0..=7680).speed(10)).changed();
                                ui.label("Height");
                                changed |= ui.add(egui::DragValue::new(&mut inst.extra.height).range(0..=4320).speed(10)).changed();
                            });
                        });
                        if crate::theme::btn(ui, "Reset to default").clicked() {
                            inst.extra.fullscreen = false;
                            inst.extra.width = 0;
                            inst.extra.height = 0;
                            changed = true;
                        }
                    }
                    3 => {
                        head(ui, "Java executable");
                        hint(ui, "\"java\" downloads and uses the right runtime automatically.");
                        ui.horizontal(|ui| {
                            changed |= ui.add(egui::TextEdit::singleline(&mut inst.java).desired_width(300.0)).changed();
                            if crate::theme::btn(ui, "Browse").clicked() {
                                if let Some(p) = rfd::FileDialog::new().set_title("Select java executable").pick_file() {
                                    inst.java = p.display().to_string();
                                    changed = true;
                                }
                            }
                            if crate::theme::btn(ui, "Auto").clicked() {
                                inst.java = "java".into();
                                changed = true;
                            }
                        });
                        ui.add_space(4.0);
                        head(ui, "Memory allocated");
                        hint(ui, "Maximum heap size (-Xmx).");
                        changed |= ui.add(egui::Slider::new(&mut inst.max_ram, 512..=16384).step_by(256.0).suffix(" MB")).changed();
                        ui.add_space(4.0);
                        head(ui, "Java arguments");
                        hint(ui, "Extra JVM arguments, separated by spaces.");
                        changed |= ui.add(wide(&mut inst.extra.java_args).hint_text("-XX:+UseG1GC -Dfoo=bar")).changed();
                        ui.add_space(4.0);
                        head(ui, "Environment variables");
                        hint(ui, "One KEY=VALUE per line.");
                        changed |= ui.add(egui::TextEdit::multiline(&mut inst.extra.env_vars).desired_width(f32::INFINITY).desired_rows(3).hint_text("KEY=VALUE")).changed();
                    }
                    _ => {
                        head(ui, "Pre-launch");
                        hint(ui, "Runs before the game starts. If it fails, the launch is cancelled.");
                        changed |= ui.add(wide(&mut inst.extra.pre_launch).hint_text("echo starting")).changed();
                        ui.add_space(4.0);
                        head(ui, "Wrapper");
                        hint(ui, "Command the java command is wrapped in, e.g. gamemoderun.");
                        changed |= ui.add(wide(&mut inst.extra.wrapper).hint_text("gamemoderun")).changed();
                        ui.add_space(4.0);
                        head(ui, "Post-exit");
                        hint(ui, "Runs after the game closes.");
                        changed |= ui.add(wide(&mut inst.extra.post_exit).hint_text("echo done")).changed();
                        ui.add_space(4.0);
                        hint(ui, "Hooks run in the instance folder with INST_ID, INST_NAME, INST_DIR and INST_MC_VER set.");
                    }
                }
            });
        });
        self.inst_tab = tab;
        if duplicate {
            let mut copy = self.instances[idx].clone();
            copy.name = format!("{} (copy)", copy.name);
            copy.id = store::new_id(&copy.name);
            let _ = store::copy_dir_all(&store::instance_dir(&id), &store::instance_dir(&copy.id));
            self.instances.push(copy);
            changed = true;
        }
        if changed {
            store::save(&self.instances);
        }
        if delete {
            let _ = std::fs::remove_dir_all(store::instance_dir(&id));
            self.instances.remove(idx);
            store::save(&self.instances);
            self.view = View::Instances;
            open = false;
        }
        self.settings_open = open;
    }

    fn account_window(&mut self, ctx: &egui::Context) {
        if !self.account_open {
            return;
        }
        let mut open = true;
        let (mut sign_out, mut cancel, mut login) = (false, false, false);
        let acct = self.account.lock().unwrap().clone();
        let st = self.auth.lock().unwrap().clone();
        // While a sign-in is in progress the window only closes with its own buttons, so clicking the launcher
        // again after visiting the browser does not dismiss the code.
        let signing_in = acct.is_none() && matches!(st, auth::Auth::Code { .. } | auth::Auth::Working(_));
        theme::glass_window_ex(ctx, "Account", Some(380.0), Some(&mut open), Align2::CENTER_CENTER, [0.0, 0.0], !signing_in, |ui| {
                ui.set_width(380.0);
                ui.separator();
                if let Some(a) = &acct {
                    ui.label(RichText::new(format!("Playing as {}", a.name)).size(20.0).color(col_accent()));
                    ui.label(RichText::new(a.uuid.as_str()).size(12.0).color(MUTED));
                    if crate::theme::btn(ui, "Sign out").clicked() {
                        sign_out = true;
                    }
                    return;
                }
                match &st {
                    auth::Auth::Code { code, uri } => {
                        ui.label(format!("Open {uri} and enter this code:"));
                        ui.label(RichText::new(code.as_str()).size(34.0).color(col_accent()));
                        ui.horizontal(|ui| {
                            if crate::theme::btn(ui, "Copy code").clicked() {
                                ui.ctx().copy_text(code.clone());
                            }
                            if crate::theme::btn(ui, "Open page").clicked() {
                                store::open_url(uri);
                            }
                            if crate::theme::btn(ui, "Cancel").clicked() {
                                cancel = true;
                            }
                        });
                    }
                    auth::Auth::Working(m) => {
                        ui.label(RichText::new(m.as_str()).color(MUTED));
                        if crate::theme::btn(ui, "Cancel").clicked() {
                            cancel = true;
                        }
                    }
                    _ => {
                        if let auth::Auth::Error(e) = &st {
                            ui.label(RichText::new(e.as_str()).color(DANGER));
                        }
                        if crate::theme::btn(ui, "Sign in with Microsoft").clicked() {
                            login = true;
                        }
                    }
                }
            });
        if sign_out {
            auth::sign_out(&self.account);
        }
        if cancel {
            *self.auth.lock().unwrap() = auth::Auth::Idle;
        }
        if login {
            auth::start_login(String::new(), self.auth.clone(), self.account.clone(), nfy(ctx));
        }
        self.account_open = open;
    }

    fn downloads_popup(&mut self, ctx: &egui::Context) {
        if !self.show_dl {
            return;
        }
        egui::Area::new(egui::Id::new("dl_popup"))
            .order(Order::Foreground)
            .anchor(Align2::RIGHT_TOP, [-16.0, 60.0])
            .show(ctx, |ui| {
                theme::surface_frame(ui, theme::GlassKind::Modal, 14.0, 14, |ui| {
                        ui.set_width(340.0);
                        let mut g = self.downloads.lock().unwrap();
                        ui.horizontal(|ui| {
                            ui.label(RichText::new("Downloads").size(18.0).color(col_accent()));
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                if crate::theme::btn_small(ui, "Clear finished").clicked() {
                                    g.retain(|d| d.status == Status::Running);
                                }
                            });
                        });
                        if g.is_empty() {
                            ui.label(RichText::new("Nothing downloading.").color(MUTED));
                        }
                        for d in g.iter().rev() {
                            ui.label(d.label.as_str());
                            let frac = if d.status == Status::Done {
                                1.0
                            } else if d.total > 0 {
                                d.done as f32 / d.total as f32
                            } else {
                                0.0
                            };
                            ui.add(egui::ProgressBar::new(frac).fill(col_accent()).desired_width(ui.available_width()));
                            let (txt, col) = match &d.status {
                                Status::Running if d.count => (format!("{} / {} files", d.done, d.total), MUTED),
                                Status::Running => (format!("{} / {}", fmt_bytes(d.done), fmt_bytes(d.total)), MUTED),
                                Status::Done => ("Done".to_string(), col_accent()),
                                Status::Failed(e) => (format!("Failed: {e}"), DANGER),
                            };
                            ui.label(RichText::new(txt).size(13.0).color(col));
                        }
                    });
            });
    }
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut egui::Ui, frame: &mut eframe::Frame) {
        let ctx = &ui.ctx().clone();
        let fresh: Vec<store::Instance> = std::mem::take(&mut *self.pending.lock().unwrap());
        if !fresh.is_empty() {
            for i in fresh {
                match self.instances.iter_mut().find(|x| x.id == i.id) {
                    Some(x) => *x = i,
                    None => self.instances.push(i),
                }
            }
            store::save(&self.instances);
        }
        let busy: Option<&'static str> = if !self.running.lock().unwrap().is_empty() {
            Some("an instance is running")
        } else if self.dl_summary().0 > 0 {
            Some("downloads are in progress")
        } else {
            None
        };
        theme::paint_backdrop(ui);
        self.sync_trail();
        self.top_bar(ui);
        self.dock(ui);
        egui::CentralPanel::default()
            .frame(Frame::NONE.fill(theme::surface()).inner_margin(Margin::symmetric(32, 26)))
            .show(ui, |ui| match self.view.clone() {
                View::Home => self.home(ui, ctx),
                View::Discover => self.discover(ui, ctx),
                View::Skins => self.skins.ui(ui, ctx, &self.account),
                View::Instances => self.instances_page(ui),
                View::Project => self.project_page(ui, ctx),
                View::Instance(id) => self.instance_page(ui, ctx, &id),
                View::SeedMap => {
                    let versions: Vec<String> = match &*self.manifest.lock().unwrap() {
                        Some(Ok(l)) => l.iter().filter(|v| v.kind == "release").map(|v| v.id.clone()).collect(),
                        _ => Vec::new(),
                    };
                    self.seedmap.ui(ui, ctx, &self.instances, &versions);
                }
            });
        if !theme::glass() && theme::dock_variant() == 0 && !matches!(self.view, View::Home | View::Skins) {
            bottom_fade(ctx);
        }
        self.new_window(ctx);
        self.dest_window(ctx);
        self.pick_window(ctx);
        self.settings_window(ctx);
        self.app_settings.window(ctx, &mut self.app_settings_open, &self.instances, busy);
        self.account_window(ctx);
        self.skins.dialog(ctx, &self.account);
        self.downloads_popup(ctx);
        updater::window(ctx, &self.update, &mut self.update_dismissed);
        // leaving the Seed Map page frees the embedded WKD map's WebView right away
        if self.view != View::SeedMap && player::inline_active().as_deref() == Some(player::MAP_KEY) {
            player::inline_stop();
        }
        // inline video player follows its card (or hides) after the whole UI is laid out
        player::sync(frame, ctx);
        if self.view != self.last_view {
            ctx.request_repaint();
        }
    }
}
