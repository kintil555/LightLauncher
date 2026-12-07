//! App-level settings page (Modrinth-style): default Java, app file locations, storage cleanup and
//! moving the app data folder to another directory.
use crate::skinview::mix;
use crate::{runtime, store, theme, theme::*};
use eframe::egui::{self, vec2, Align, Button, Frame, Layout, Margin, ProgressBar, RichText, CornerRadius, ScrollArea, Stroke, Ui};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

const POINTER_NAME: &str = "location.json";

// ---------- persisted settings ----------

#[derive(Serialize, Deserialize, Default, Clone)]
struct Settings {
    /// Default Java executable. Empty = auto (managed runtime per Minecraft version).
    #[serde(default)]
    java_path: String,
    /// Accent colour (RGB). `None` = default green.
    #[serde(default)]
    accent: Option<[u8; 3]>,
    /// Frosted glass look instead of the default flat look.
    #[serde(default)]
    glass: bool,
    /// Dock layout: 0 = default, 1 = variant 1 (capsule).
    #[serde(default)]
    dock: u8,
}

impl Settings {
    fn push_to_theme(&self) {
        theme::set_accent(self.accent.unwrap_or(theme::DEFAULT_ACCENT));
        theme::set_glass(self.glass);
        theme::set_dock_variant(self.dock);
    }
}

/// Load saved look (accent, glass, dock) into the global theme. Call before `theme::apply`.
pub fn load_prefs() {
    load().push_to_theme();
}

fn settings_file() -> PathBuf {
    store::root().join("settings.json")
}

fn load() -> Settings {
    std::fs::read_to_string(settings_file())
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}

fn save(s: &Settings) {
    let _ = std::fs::create_dir_all(store::root());
    if let Ok(j) = serde_json::to_string_pretty(s) {
        let _ = std::fs::write(settings_file(), j);
    }
}

/// Global default Java, used by instances whose Java path is `java`. `None` = auto.
pub fn global_java() -> Option<String> {
    let p = load().java_path.trim().to_string();
    if !p.is_empty() && Path::new(&p).is_file() {
        Some(p)
    } else {
        None
    }
}

// ---------- fs helpers ----------

fn dir_size(p: &Path) -> u64 {
    let Ok(md) = std::fs::symlink_metadata(p) else { return 0 };
    if md.is_file() {
        return md.len();
    }
    if !md.is_dir() {
        return 0;
    }
    std::fs::read_dir(p).map(|rd| rd.flatten().map(|e| dir_size(&e.path())).sum()).unwrap_or(0)
}

fn fmt_size(b: u64) -> String {
    let gb = b as f64 / 1_073_741_824.0;
    if gb >= 1.0 {
        return format!("{gb:.2} GB");
    }
    let mb = b as f64 / 1_048_576.0;
    if mb >= 1.0 {
        format!("{mb:.1} MB")
    } else {
        format!("{:.0} KB", b as f64 / 1024.0)
    }
}

fn child_dirs(p: &Path) -> Vec<PathBuf> {
    let mut v: Vec<PathBuf> = std::fs::read_dir(p)
        .map(|rd| rd.flatten().map(|e| e.path()).filter(|p| p.is_dir()).collect())
        .unwrap_or_default();
    v.sort();
    v
}

fn name_of(p: &Path) -> String {
    p.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default()
}

fn remove_path(p: &Path) -> std::io::Result<()> {
    match std::fs::symlink_metadata(p) {
        Ok(m) if m.is_dir() => std::fs::remove_dir_all(p),
        Ok(_) => std::fs::remove_file(p),
        Err(_) => Ok(()),
    }
}

/// True when `dir` does not exist or only holds the location pointer file.
fn is_effectively_empty(dir: &Path) -> bool {
    match std::fs::read_dir(dir) {
        Ok(rd) => rd.flatten().all(|e| e.file_name() == POINTER_NAME),
        Err(_) => !dir.exists(),
    }
}

/// Canonical form of a path that may not exist yet (canonicalizes the nearest existing ancestor).
fn canon(p: &Path) -> PathBuf {
    let mut tail: Vec<std::ffi::OsString> = Vec::new();
    let mut cur = p.to_path_buf();
    loop {
        if let Ok(c) = std::fs::canonicalize(&cur) {
            let mut out = c;
            for t in tail.iter().rev() {
                out.push(t);
            }
            return out;
        }
        match (cur.file_name().map(|n| n.to_os_string()), cur.parent().map(|p| p.to_path_buf())) {
            (Some(n), Some(parent)) => {
                tail.push(n);
                cur = parent;
            }
            _ => return p.to_path_buf(),
        }
    }
}

fn java_version(path: &str) -> String {
    let mut c = std::process::Command::new(path);
    c.arg("-version");
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        c.creation_flags(0x0800_0000);
    }
    match c.output() {
        Ok(o) => {
            let raw = if o.stderr.is_empty() { &o.stdout } else { &o.stderr };
            let text = String::from_utf8_lossy(raw).to_string();
            let first = text.lines().next().unwrap_or("").trim().to_string();
            if o.status.success() {
                format!("OK: {first}")
            } else {
                format!("Failed: {first}")
            }
        }
        Err(e) => format!("Cannot run '{path}': {e}"),
    }
}

// ---------- storage scan ----------

#[derive(Default, Clone)]
struct Usage {
    total: u64,
    parts: Vec<(&'static str, u64)>,
    /// Re-creatable files: loader installers, modpack downloads, extracted natives, partial runtimes.
    cache: Vec<(PathBuf, u64)>,
    /// Game versions no instance uses (client jar + version json).
    unused_versions: Vec<(PathBuf, u64)>,
    /// Instance folders that are not in instances.json.
    orphans: Vec<(PathBuf, u64)>,
    /// Managed Java runtimes.
    runtimes: Vec<(String, PathBuf, u64)>,
}

fn scan(ids: &[String], used_versions: &[String]) -> Usage {
    let root = store::root();
    let mut u = Usage { total: dir_size(&root), ..Default::default() };
    for (label, dir) in [
        ("Instances", "instances"),
        ("Game versions", "versions"),
        ("Libraries", "libraries"),
        ("Assets", "assets"),
        ("Java runtimes", "runtimes"),
        ("Skins", "skins"),
        ("Modpack downloads", "modpacks"),
        ("Loader installers", "installers"),
    ] {
        u.parts.push((label, dir_size(&root.join(dir))));
    }
    for d in ["installers", "modpacks"] {
        let p = root.join(d);
        let s = dir_size(&p);
        if s > 0 {
            u.cache.push((p, s));
        }
    }
    for v in child_dirs(&store::versions_dir()) {
        let name = name_of(&v);
        if name == "loaders" {
            continue;
        }
        let json = std::fs::read_to_string(v.join(format!("{name}.json")))
            .ok()
            .and_then(|s| serde_json::from_str::<serde_json::Value>(&s).ok());
        let unused = match &json {
            Some(val) => {
                let base = val["inheritsFrom"].as_str().unwrap_or(&name).to_string();
                !used_versions.contains(&base)
            }
            None => false,
        };
        if unused {
            u.unused_versions.push((v.clone(), dir_size(&v)));
        } else {
            let n = v.join("natives");
            let s = dir_size(&n);
            if s > 0 {
                u.cache.push((n, s));
            }
        }
    }
    for r in child_dirs(&runtime::root()) {
        let name = name_of(&r);
        let s = dir_size(&r);
        if name.ends_with(".tmp") {
            u.cache.push((r, s));
        } else {
            u.runtimes.push((name, r, s));
        }
    }
    for i in child_dirs(&root.join("instances")) {
        if !ids.contains(&name_of(&i)) {
            let s = dir_size(&i);
            u.orphans.push((i, s));
        }
    }
    u
}

// ---------- migration ----------

#[derive(Default)]
struct Mig {
    running: bool,
    stage: String,
    done: u64,
    total: u64,
    result: Option<Result<String, String>>,
}

fn validate(src: &Path, dst: &Path) -> Result<(), String> {
    let (a, b) = (canon(src), canon(dst));
    if a == b {
        return Err("Already using this folder.".into());
    }
    if b.starts_with(&a) {
        return Err("The new folder cannot be inside the current data folder.".into());
    }
    if a.starts_with(&b) {
        return Err("The new folder cannot contain the current data folder.".into());
    }
    if dst.exists() && !dst.is_dir() {
        return Err("The chosen path is not a folder.".into());
    }
    if !is_effectively_empty(dst) {
        return Err("The new folder must be empty.".into());
    }
    Ok(())
}

fn collect(base: &Path, rel: &Path, files: &mut Vec<(PathBuf, u64)>, dirs: &mut Vec<PathBuf>) -> Result<(), String> {
    for e in std::fs::read_dir(base.join(rel)).map_err(|e| format!("{}: {e}", rel.display()))?.flatten() {
        let r = rel.join(e.file_name());
        if rel.as_os_str().is_empty() && e.file_name() == POINTER_NAME {
            continue;
        }
        let Ok(md) = std::fs::symlink_metadata(e.path()) else { continue };
        if md.is_dir() {
            dirs.push(r.clone());
            collect(base, &r, files, dirs)?;
        } else if md.is_file() {
            files.push((r, md.len()));
        }
    }
    Ok(())
}

fn clear_contents(dir: &Path) {
    if let Ok(rd) = std::fs::read_dir(dir) {
        for e in rd.flatten() {
            if e.file_name() != POINTER_NAME {
                let _ = remove_path(&e.path());
            }
        }
    }
}

fn migrate(src: &Path, dst: &Path, delete_old: bool, mig: &Arc<Mutex<Mig>>, ctx: &egui::Context) -> Result<String, String> {
    let dst_existed = dst.exists();
    let (mut files, mut dirs) = (Vec::new(), Vec::new());
    collect(src, Path::new(""), &mut files, &mut dirs)?;
    {
        let mut m = mig.lock().unwrap();
        m.total = files.iter().map(|f| f.1).sum();
        m.done = 0;
        m.stage = "Copying files…".into();
    }
    std::fs::create_dir_all(dst).map_err(|e| format!("Cannot create {}: {e}", dst.display()))?;
    let copied = (|| -> Result<(), String> {
        for d in &dirs {
            std::fs::create_dir_all(dst.join(d)).map_err(|e| format!("{}: {e}", d.display()))?;
        }
        for (rel, size) in &files {
            let to = dst.join(rel);
            if let Some(p) = to.parent() {
                std::fs::create_dir_all(p).map_err(|e| e.to_string())?;
            }
            std::fs::copy(src.join(rel), &to).map_err(|e| format!("{}: {e}", rel.display()))?;
            mig.lock().unwrap().done += size;
            ctx.request_repaint();
        }
        Ok(())
    })();
    let rollback = || {
        if dst_existed {
            clear_contents(dst);
        } else {
            let _ = std::fs::remove_dir_all(dst);
        }
    };
    if let Err(e) = copied {
        rollback();
        return Err(format!("Copy failed, nothing was changed: {e}"));
    }
    if let Err(e) = store::set_root(dst) {
        rollback();
        return Err(format!("Cannot save the new location, nothing was changed: {e}"));
    }
    let mut note = String::new();
    if delete_old {
        mig.lock().unwrap().stage = "Removing old files…".into();
        let mut first_err: Option<String> = None;
        if let Ok(rd) = std::fs::read_dir(src) {
            for e in rd.flatten() {
                if e.file_name() == POINTER_NAME {
                    continue;
                }
                if let Err(err) = remove_path(&e.path()) {
                    first_err.get_or_insert(format!("{}: {err}", e.path().display()));
                }
            }
        }
        let _ = std::fs::remove_dir(src);
        if let Some(e) = first_err {
            note = format!(" The old folder could not be fully removed ({e}).");
        }
    }
    Ok(format!("App data moved to {}.{note}", dst.display()))
}

// ---------- UI ----------

#[derive(Clone, Copy, PartialEq, Eq)]
enum Tab {
    Preferences,
    Java,
    Resources,
    Directory,
}

/// Mini preview of the dock for the Preferences cards.
fn mini_dock(p: &egui::Painter, area: egui::Rect, u: f32, variant: u8, glass: bool, acc: egui::Color32) {
    use egui::{pos2, Color32, Rect};
    let on = theme::col_on_accent();
    let idle = if glass { Color32::from_white_alpha(46) } else { Color32::from_rgb(52, 54, 60) };
    if variant == 1 {
        // full-width bar at the bottom edge: [Instance: | picker | Play] | Home [Discover] | Instance
        let bar = Rect::from_min_max(pos2(area.left(), area.bottom() - 24.0 * u), area.max);
        p.rect_filled(bar, 0.0, if glass { Color32::from_white_alpha(34) } else { Color32::from_rgb(29, 31, 35) });
        p.line_segment([bar.left_top() + vec2(0.0, 0.5), bar.right_top() + vec2(0.0, 0.5)], Stroke::new(1.5, acc));
        let cy = bar.center().y;
        let mut x = bar.left() + 10.0 * u;
        let blk = |x: f32, w: f32, h: f32, fill: Color32| {
            let r = Rect::from_center_size(pos2(x + w / 2.0, cy), vec2(w, h));
            p.rect_filled(r, 3.5 * u, fill);
            r
        };
        blk(x, 22.0 * u, 10.0 * u, idle);
        x += 25.0 * u;
        let sel = blk(x, 52.0 * u, 11.0 * u, idle);
        p.rect_filled(Rect::from_min_size(sel.left_top() + vec2(4.0 * u, 4.5 * u), vec2(26.0 * u, 2.0 * u)), 0.0, Color32::from_gray(200));
        x += 57.0 * u;
        let play = blk(x, 30.0 * u, 13.0 * u, acc);
        p.rect_filled(Rect::from_center_size(play.center(), vec2(14.0 * u, 2.0 * u)), 0.0, on);
        x += 38.0 * u;
        p.line_segment([pos2(x, cy - 7.0 * u), pos2(x, cy + 7.0 * u)], Stroke::new(1.0, Color32::from_white_alpha(50)));
        x += 8.0 * u;
        for (w, active) in [(22.0, false), (32.0, true)] {
            let r = blk(x, w * u, 16.0 * u, if active { acc } else { Color32::TRANSPARENT });
            let fg = if active { on } else { Color32::from_gray(200) };
            p.circle_filled(r.center() - vec2(0.0, 2.5 * u), 2.6 * u, fg);
            p.rect_filled(Rect::from_center_size(r.center() + vec2(0.0, 4.5 * u), vec2(w * u * 0.6, 1.5 * u)), 0.0, fg);
            x += w * u + 3.0 * u;
        }
        p.line_segment([pos2(x + 1.0 * u, cy - 7.0 * u), pos2(x + 1.0 * u, cy + 7.0 * u)], Stroke::new(1.0, Color32::from_white_alpha(50)));
        x += 6.0 * u;
        let r = blk(x, 22.0 * u, 16.0 * u, Color32::TRANSPARENT);
        p.circle_filled(r.center() - vec2(0.0, 2.5 * u), 2.6 * u, Color32::from_gray(200));
        p.rect_filled(Rect::from_center_size(r.center() + vec2(0.0, 4.5 * u), vec2(13.0 * u, 1.5 * u)), 0.0, Color32::from_gray(200));
        return;
    }
    // default: separate floating blocks near the bottom
    let items: [(f32, f32, u8); 5] = [(54.0, 14.0, 0), (14.0, 14.0, 1), (24.0, 19.0, 2), (20.0, 15.0, 3), (20.0, 15.0, 3)];
    let gap = 4.0 * u;
    let total: f32 = items.iter().map(|i| i.0 * u).sum::<f32>() + gap * 4.0;
    let cy = area.bottom() - 15.0 * u;
    let mut x = area.center().x - total / 2.0;
    for (w, h, kind) in items {
        let (w, h) = (w * u, h * u);
        let r = Rect::from_center_size(pos2(x + w / 2.0, cy), vec2(w, h));
        x += w + gap;
        let fg = match kind {
            1 | 2 => {
                p.rect_filled(r, 4.0 * u, acc);
                on
            }
            _ => {
                p.rect_filled(r, 4.0 * u, idle);
                Color32::from_gray(190)
            }
        };
        match kind {
            0 => {
                p.rect_filled(Rect::from_min_size(r.left_top() + vec2(4.0 * u, 4.0 * u), vec2(18.0 * u, 1.5 * u)), 0.0, fg.gamma_multiply(0.5));
                p.rect_filled(Rect::from_min_size(r.left_top() + vec2(4.0 * u, 8.0 * u), vec2(30.0 * u, 2.0 * u)), 0.0, fg);
            }
            1 => {
                p.add(egui::Shape::convex_polygon(
                    vec![r.center() + vec2(-2.5 * u, -3.5 * u), r.center() + vec2(-2.5 * u, 3.5 * u), r.center() + vec2(3.5 * u, 0.0)],
                    fg,
                    Stroke::NONE,
                ));
            }
            _ => {
                p.circle_filled(r.center() - vec2(0.0, 2.5 * u), 3.0 * u, fg);
                p.rect_filled(Rect::from_center_size(r.center() + vec2(0.0, 5.0 * u), vec2(w * 0.55, 1.6 * u)), 0.0, fg.gamma_multiply(0.8));
            }
        }
    }
}

/// Selectable card with a mini UI preview. Returns true when clicked.
#[allow(clippy::too_many_arguments)]
fn pref_card(ui: &mut Ui, w: f32, selected: bool, glass: bool, dock: u8, acc: egui::Color32, title: &str, sub: &str) -> bool {
    use egui::{Color32, Rect, Sense};
    let (rect, resp) = ui.allocate_exact_size(vec2(w, 176.0), Sense::click());
    let hov = resp.hovered();
    let p = ui.painter();
    if theme::glass() {
        p.rect_filled(rect, 14.0, col_card());
    } else if selected {
        crate::skinview::gradient_rrect(p, rect, 14.0, mix(col_card(), acc, 0.22), mix(col_card(), acc, 0.06));
    } else {
        crate::skinview::gradient_rrect(p, rect, 14.0, mix(col_card(), egui::Color32::WHITE, 0.05), mix(mix(col_card(), col_bg(), 0.35), col_accent(), 0.06));
    }
    let border = if selected { Stroke::new(2.0, acc) } else { Stroke::new(1.0, if hov { col_accent_dim() } else { col_card_hover() }) };
    p.rect_stroke(rect, 14.0, border, egui::StrokeKind::Inside);

    let inner = Rect::from_min_size(rect.left_top() + vec2(10.0, 10.0), vec2(w - 20.0, 110.0));
    let u = inner.width() / 300.0;
    let clip = p.with_clip_rect(inner);
    if glass {
        theme::paint_glass_bg(&clip, inner, acc);
    } else {
        clip.rect_filled(inner, 0.0, Color32::from_rgb(22, 24, 28));
    }
    // top bar
    let bar = Rect::from_min_size(inner.left_top(), vec2(inner.width(), 13.0 * u));
    clip.rect_filled(bar, 0.0, if glass { Color32::from_white_alpha(26) } else { Color32::from_rgb(29, 31, 35) });
    clip.rect_filled(Rect::from_min_size(bar.left_top() + vec2(5.0 * u, 3.0 * u), vec2(7.0 * u, 7.0 * u)), 2.0 * u, acc);
    clip.rect_filled(Rect::from_min_size(bar.left_top() + vec2(15.0 * u, 5.0 * u), vec2(34.0 * u, 3.0 * u)), 1.0, Color32::from_gray(200));
    clip.rect_filled(Rect::from_min_size(bar.right_top() + vec2(-44.0 * u, 3.5 * u), vec2(38.0 * u, 6.0 * u)), 3.0 * u, if glass { Color32::from_white_alpha(40) } else { Color32::from_rgb(52, 54, 60) });
    // content rows
    for i in 0..2 {
        let y = inner.top() + (20.0 + i as f32 * 26.0) * u;
        let r = Rect::from_min_size(pos2_(inner.left() + 10.0 * u, y), vec2(inner.width() - 20.0 * u, 21.0 * u));
        if glass {
            clip.rect_filled(r, 5.0 * u, Color32::from_white_alpha(28));
            clip.rect_stroke(r, 5.0 * u, Stroke::new(1.0, Color32::from_white_alpha(60)), egui::StrokeKind::Inside);
            clip.line_segment([r.left_top() + vec2(5.0 * u, 0.5), r.right_top() + vec2(-5.0 * u, 0.5)], Stroke::new(1.0, Color32::from_white_alpha(100)));
        } else {
            clip.rect_filled(r, 5.0 * u, Color32::from_rgb(39, 41, 46));
        }
        clip.rect_filled(Rect::from_min_size(r.left_top() + vec2(5.0 * u, 5.0 * u), vec2(11.0 * u, 11.0 * u)), 3.0 * u, Color32::from_gray(if glass { 210 } else { 120 }));
        clip.rect_filled(Rect::from_min_size(r.left_top() + vec2(21.0 * u, 5.0 * u), vec2(40.0 * u, 3.0 * u)), 1.0, acc);
        clip.rect_filled(Rect::from_min_size(r.left_top() + vec2(21.0 * u, 11.0 * u), vec2(70.0 * u, 2.5 * u)), 1.0, Color32::from_gray(150));
    }
    mini_dock(&clip, inner, u, dock, glass, acc);
    p.rect_stroke(inner, 0.0, Stroke::new(1.0, Color32::from_white_alpha(18)), egui::StrokeKind::Inside);

    p.text(rect.left_top() + vec2(14.0, 132.0), egui::Align2::LEFT_CENTER, title, egui::FontId::proportional(15.0), TEXT);
    p.text(rect.left_top() + vec2(14.0, 154.0), egui::Align2::LEFT_CENTER, sub, egui::FontId::proportional(11.0), MUTED);
    if selected {
        p.text(rect.right_top() + vec2(-16.0, 132.0), egui::Align2::CENTER_CENTER, "✔", egui::FontId::proportional(16.0), acc);
    }
    resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked()
}

fn pos2_(x: f32, y: f32) -> egui::Pos2 {
    egui::pos2(x, y)
}

pub struct SettingsUi {
    tab: Tab,
    settings: Settings,
    loaded_root: PathBuf,
    usage: Option<Usage>,
    incoming: Arc<Mutex<Option<Usage>>>,
    want_scan: bool,
    scanning: bool,
    job: Arc<Mutex<Option<(String, bool)>>>,
    working: bool,
    status: Option<(String, bool)>,
    confirm: Option<String>,
    test: Arc<Mutex<Option<String>>>,
    testing: bool,
    test_text: Option<String>,
    mig: Arc<Mutex<Mig>>,
    mig_target: Option<PathBuf>,
    mig_delete_old: bool,
    /// Preferences changed while a drag is in progress; written to disk on release.
    prefs_dirty: bool,
}

fn section(ui: &mut Ui, title: &str, sub: &str, add: impl FnOnce(&mut Ui)) {
    ui.label(RichText::new(title).size(18.0).strong().color(TEXT));
    if !sub.is_empty() {
        ui.label(RichText::new(sub).color(MUTED));
    }
    ui.add_space(10.0);
    add(ui);
    ui.add_space(8.0);
}

fn path_row(ui: &mut Ui, label: &str, path: &Path) {
    ui.horizontal(|ui| {
        ui.label(RichText::new(label).strong().color(TEXT));
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if crate::theme::btn(ui, "Open").clicked() {
                store::open_folder(path);
            }
        });
    });
    ui.label(RichText::new(path.display().to_string()).monospace().size(12.0).color(MUTED));
    ui.add_space(6.0);
}

impl SettingsUi {
    pub fn new() -> Self {
        Self {
            tab: Tab::Java,
            settings: load(),
            loaded_root: store::root(),
            usage: None,
            incoming: Arc::default(),
            want_scan: true,
            scanning: false,
            job: Arc::default(),
            working: false,
            status: None,
            confirm: None,
            test: Arc::default(),
            testing: false,
            test_text: None,
            mig: Arc::default(),
            mig_target: None,
            mig_delete_old: true,
            prefs_dirty: false,
        }
    }

    fn poll(&mut self, ctx: &egui::Context, instances: &[store::Instance]) {
        if self.loaded_root != store::root() {
            self.settings = load();
            self.settings.push_to_theme();
            theme::restyle(ctx);
            self.loaded_root = store::root();
            self.want_scan = true;
        }
        if let Some(u) = self.incoming.lock().unwrap().take() {
            self.usage = Some(u);
            self.scanning = false;
        }
        if let Some(j) = self.job.lock().unwrap().take() {
            self.status = Some(j);
            self.working = false;
            self.want_scan = true;
        }
        if let Some(t) = self.test.lock().unwrap().take() {
            self.test_text = Some(t);
            self.testing = false;
        }
        let res = self.mig.lock().unwrap().result.take();
        if let Some(r) = res {
            match r {
                Ok(m) => {
                    self.status = Some((m, true));
                    self.mig_target = None;
                }
                Err(e) => self.status = Some((e, false)),
            }
            self.want_scan = true;
        }
        if self.want_scan && !self.scanning {
            self.want_scan = false;
            self.scanning = true;
            let ids: Vec<String> = instances.iter().map(|i| i.id.clone()).collect();
            let used: Vec<String> = instances.iter().map(|i| i.version.clone()).collect();
            let (slot, ctx2) = (self.incoming.clone(), ctx.clone());
            std::thread::spawn(move || {
                let u = scan(&ids, &used);
                *slot.lock().unwrap() = Some(u);
                ctx2.request_repaint();
            });
        }
        if self.scanning || self.working || self.testing || self.mig.lock().unwrap().running {
            ctx.request_repaint_after(Duration::from_millis(120));
        }
    }

    fn confirm_btn(&mut self, ui: &mut Ui, key: &str, label: &str, enabled: bool) -> bool {
        let armed = self.confirm.as_deref() == Some(key);
        let text = if armed { "Click again to confirm" } else { label };
        let r = crate::theme::button(ui, text, crate::theme::BtnKind::DangerSoft, enabled, vec2(0.0, 30.0), 14.0);
        if r.clicked() {
            if armed {
                self.confirm = None;
                return true;
            }
            self.confirm = Some(key.to_string());
        }
        false
    }

    fn delete_paths(&mut self, ctx: &egui::Context, paths: Vec<PathBuf>, what: &str) {
        self.working = true;
        self.status = None;
        let (slot, ctx2, what) = (self.job.clone(), ctx.clone(), what.to_string());
        std::thread::spawn(move || {
            let mut failed = 0;
            for p in &paths {
                if remove_path(p).is_err() {
                    failed += 1;
                }
            }
            let r = if failed == 0 {
                (format!("Removed {what}."), true)
            } else {
                (format!("Removed {what}, but {failed} item(s) could not be deleted (in use?)."), false)
            };
            *slot.lock().unwrap() = Some(r);
            ctx2.request_repaint();
        });
    }

    /// Modal popup (Modrinth style): dimmed backdrop, fixed-size centered card, tabs on the left.
    pub fn window(&mut self, ctx: &egui::Context, open: &mut bool, instances: &[store::Instance], busy: Option<&str>) {
        if !*open {
            return;
        }
        self.poll(ctx, instances);
        let screen = ctx.content_rect();
        let mut close = !egui::Popup::is_any_open(ctx) && ctx.input(|i| i.key_pressed(egui::Key::Escape));

        if theme::scrim(ctx, "app_settings", egui::Id::new("app_settings_window")) {
            close = true;
        }

        let size = vec2((screen.width() - 80.0).clamp(480.0, 860.0), (screen.height() - 80.0).clamp(360.0, 580.0));
        let nav_w = if size.x < 620.0 { 150.0 } else { 200.0 };
        egui::Window::new("app_settings_window")
            .id(egui::Id::new("app_settings_window"))
            .order(egui::Order::Foreground)
            .title_bar(false)
            .collapsible(false)
            .resizable(false)
            .movable(false)
            .fixed_size(size)
            .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
            .frame(
                Frame::window(&ctx.global_style())
                    .fill(if theme::glass() { egui::Color32::TRANSPARENT } else { col_bg() })
                    .stroke(Stroke::new(1.0, mix(col_card(), col_card_hover(), 0.7)))
                    .corner_radius(CornerRadius::same(16))
                    .inner_margin(Margin::ZERO),
            )
            .show(ctx, |ui| {
                if theme::glass() {
                    theme::paint_glass(ui, ui.max_rect(), theme::GlassKind::Modal, 16.0);
                }
                Frame::NONE.inner_margin(Margin::symmetric(20, 14)).show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.label(RichText::new("Settings").size(20.0).strong().color(TEXT));
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if crate::theme::button(ui, "✖", crate::theme::BtnKind::Soft, true, vec2(30.0, 30.0), 15.0).clicked() {
                                close = true;
                            }
                        });
                    });
                });
                ui.separator();
                let body_h = size.y - 74.0;
                ui.horizontal_top(|ui| {
                    ui.spacing_mut().item_spacing.x = 0.0;
                    ui.allocate_ui_with_layout(vec2(nav_w, body_h), Layout::top_down(Align::Min), |ui| {
                        ui.set_min_size(vec2(nav_w, body_h));
                        Frame::NONE.inner_margin(Margin::same(12)).show(ui, |ui| {
                            ui.set_width(nav_w - 24.0);
                            ui.label(RichText::new("APP").size(11.0).strong().color(MUTED));
                            ui.add_space(4.0);
                            for (t, icon, label) in [
                                (Tab::Preferences, "🎨", "Preferences"),
                                (Tab::Java, "☕", "Java installations"),
                                (Tab::Resources, "📊", "Resource management"),
                                (Tab::Directory, "📁", "App directory"),
                            ] {
                                let sel = self.tab == t;
                                let b = Button::new(RichText::new(format!("{icon}  {label}")).color(if sel { col_accent() } else { TEXT }))
                                    .fill(if sel { mix(col_card(), col_accent(), 0.22) } else { egui::Color32::TRANSPARENT })
                                    .stroke(Stroke::NONE)
                                    .corner_radius(CornerRadius::same(8))
                                    .min_size(vec2(nav_w - 24.0, 34.0));
                                if ui.add(b).clicked() {
                                    self.tab = t;
                                    self.confirm = None;
                                }
                            }
                            ui.with_layout(Layout::bottom_up(Align::LEFT), |ui| {
                                ui.label(RichText::new(format!("EmeraldLauncher {}", env!("CARGO_PKG_VERSION"))).size(12.0).color(MUTED));
                            });
                        });
                    });
                    let (x, y0) = (ui.cursor().min.x, ui.cursor().min.y);
                    ui.painter().vline(x, y0..=y0 + body_h, Stroke::new(1.0, mix(col_card(), col_card_hover(), 0.7)));
                    let w = size.x - nav_w - 1.0;
                    ui.allocate_ui_with_layout(vec2(w, body_h), Layout::top_down(Align::Min), |ui| {
                        ScrollArea::vertical().auto_shrink([false, false]).max_height(body_h).show(ui, |ui| {
                            Frame::NONE.inner_margin(Margin::symmetric(20, 14)).show(ui, |ui| {
                                ui.set_width(w - 40.0 - 8.0);
                                self.content(ui, ctx, busy);
                            });
                        });
                    });
                });
            });
        if close {
            *open = false;
        }
    }

    fn content(&mut self, ui: &mut Ui, ctx: &egui::Context, busy: Option<&str>) {
        if let Some((msg, ok)) = &self.status {
            ui.label(RichText::new(msg).color(if *ok { col_accent() } else { DANGER }));
            ui.add_space(8.0);
        }
        if let Some(reason) = busy {
            if matches!(self.tab, Tab::Resources | Tab::Directory) {
                ui.label(RichText::new(format!("Cleanup and moving data are disabled: {reason}.")).color(MUTED));
                ui.add_space(8.0);
            }
        }
        let idle = busy.is_none();
        match self.tab {
            Tab::Preferences => self.preferences(ui, ctx),
            Tab::Java => section(
                ui,
                "Java installations",
                "Default Java for instances whose Java path is `java`. Instances with their own path keep it.",
                |ui| self.java_inner(ui, ctx, idle),
            ),
            Tab::Resources => section(ui, "Resource management", "See what takes space and remove what can be downloaded again.", |ui| {
                self.storage_inner(ui, ctx, idle)
            }),
            Tab::Directory => {
                section(ui, "App directory", "Where EmeraldLauncher keeps its data.", |ui| self.files_inner(ui));
                section(
                    ui,
                    "Move app data",
                    "Move everything (instances, game files, runtimes, account) to another folder, for example another drive.",
                    |ui| self.migrate_inner(ui, ctx, idle),
                );
            }
        }
    }

    /// Apply the current preferences to the live theme, and persist them (deferred while dragging).
    fn commit_prefs(&mut self, ctx: &egui::Context) {
        self.settings.push_to_theme();
        theme::restyle(ctx);
        if ctx.input(|i| i.pointer.any_down()) {
            self.prefs_dirty = true;
        } else {
            save(&self.settings);
            self.prefs_dirty = false;
        }
        ctx.request_repaint();
    }

    fn preferences(&mut self, ui: &mut Ui, ctx: &egui::Context) {
        use egui::{Color32, Sense};
        if self.prefs_dirty && !ctx.input(|i| i.pointer.any_down()) {
            save(&self.settings);
            self.prefs_dirty = false;
        }
        let mut changed = false;
        let acc = col_accent();
        let cw = ((ui.available_width() - 12.0) / 2.0).floor();
        let (glass, dock) = (self.settings.glass, self.settings.dock);

        section(ui, "Appearance", "Pick how the whole launcher looks.", |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 12.0;
                for (g, title, sub) in [(false, "Default", "Flat dark surfaces"), (true, "Frosted glass", "Translucent, blurred panels")] {
                    if pref_card(ui, cw, glass == g, g, dock, acc, title, sub) {
                        self.settings.glass = g;
                        changed = true;
                    }
                }
            });
        });
        section(ui, "Dock", "Layout of the bottom bar (instance picker, Play, Home, Discover, Instance).", |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 12.0;
                for (d, title, sub) in [(0u8, "Default dock", "Separate floating buttons"), (1u8, "Variant 1", "Full-width bar docked at the bottom")] {
                    if pref_card(ui, cw, dock == d, glass, d, acc, title, sub) {
                        self.settings.dock = d;
                        changed = true;
                    }
                }
            });
        });
        section(ui, "Accent color", "Buttons, highlights and the active dock item.", |ui| {
            let cur = self.settings.accent.unwrap_or(theme::DEFAULT_ACCENT);
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing.x = 8.0;
                for (name, rgb) in theme::ACCENT_PRESETS {
                    let (rect, resp) = ui.allocate_exact_size(vec2(34.0, 34.0), Sense::click());
                    let c = Color32::from_rgb(rgb[0], rgb[1], rgb[2]);
                    let p = ui.painter();
                    theme::paint_button_ex(p, rect.shrink(4.0), 13.0, c, if resp.hovered() { 1.0 } else { 0.0 }, 0.42, 0.22);
                    if cur == rgb {
                        p.circle_stroke(rect.center(), 16.0, Stroke::new(2.0, TEXT));
                    } else if resp.hovered() {
                        p.circle_stroke(rect.center(), 16.0, Stroke::new(1.0, c));
                    }
                    if resp.on_hover_text(name).on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                        self.settings.accent = Some(rgb);
                        changed = true;
                    }
                }
                ui.add_space(8.0);
                ui.label(RichText::new("Custom").color(MUTED));
                let mut rgb = cur;
                let swatch = ui.color_edit_button_srgb(&mut rgb);
                // The picker keeps its popup; its flat swatch is covered by the same gradient as the buttons.
                theme::paint_button_ex(ui.painter(), swatch.rect, 10.0, Color32::from_rgb(rgb[0], rgb[1], rgb[2]), if swatch.hovered() { 1.0 } else { 0.0 }, 0.42, 0.22);
                if swatch.changed() {
                    self.settings.accent = Some(rgb);
                    changed = true;
                }
            });
        });
        if crate::theme::btn(ui, "Reset to defaults").clicked() {
            self.settings.accent = None;
            self.settings.glass = false;
            self.settings.dock = 0;
            changed = true;
        }
        if changed {
            self.commit_prefs(ctx);
        }
    }

    fn java_inner(&mut self, ui: &mut Ui, ctx: &egui::Context, idle: bool) {
        let _ = ctx;
        ui.label("Default Java executable");
        ui.horizontal(|ui| {
            let w = (ui.available_width() - 280.0).max(120.0);
            let r = ui.add(
                egui::TextEdit::singleline(&mut self.settings.java_path)
                    .hint_text("Empty = auto (managed runtime per Minecraft version)")
                    .desired_width(w),
            );
            if r.changed() {
                self.test_text = None;
            }
            if r.lost_focus() {
                // written once when editing ends, not on every keystroke
                save(&self.settings);
            }
            if crate::theme::btn(ui, "Browse…").clicked() {
                if let Some(p) = rfd::FileDialog::new().set_title("Select java executable").pick_file() {
                    self.settings.java_path = p.display().to_string();
                    save(&self.settings);
                    self.test_text = None;
                }
            }
            if crate::theme::btn_en(ui, !self.testing, "Test").clicked() {
                let path = if self.settings.java_path.trim().is_empty() {
                    store::resolve_java("java")
                } else {
                    self.settings.java_path.trim().to_string()
                };
                self.testing = true;
                self.test_text = None;
                let (slot, ctx2) = (self.test.clone(), ui.ctx().clone());
                std::thread::spawn(move || {
                    *slot.lock().unwrap() = Some(java_version(&path));
                    ctx2.request_repaint();
                });
            }
            if crate::theme::btn(ui, "Auto").on_hover_text("Clear: use managed runtimes").clicked() {
                self.settings.java_path.clear();
                save(&self.settings);
                self.test_text = None;
            }
        });
        let p = self.settings.java_path.trim();
        if !p.is_empty() && !Path::new(p).is_file() {
            ui.label(RichText::new("File not found. Launcher falls back to auto Java.").color(DANGER));
        }
        if self.testing {
            ui.label(RichText::new("Testing…").color(MUTED));
        } else if let Some(t) = &self.test_text {
            ui.label(RichText::new(t).color(if t.starts_with("OK") { col_accent() } else { DANGER }));
        }

        ui.add_space(12.0);
        ui.label(RichText::new("Managed Java runtimes").strong().color(TEXT));
        let list = self.usage.as_ref().map(|u| u.runtimes.clone()).unwrap_or_default();
        if list.is_empty() {
            ui.label(RichText::new("None downloaded yet. They are downloaded when an instance needs one.").color(MUTED));
        }
        for (name, path, size) in list {
            ui.horizontal(|ui| {
                ui.label(format!("{name}  ({})", fmt_size(size)));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if self.confirm_btn(ui, &format!("rt:{name}"), "Delete", idle && !self.working) {
                        self.delete_paths(ui.ctx(), vec![path.clone()], &format!("{name}"));
                    }
                    if crate::theme::btn(ui, "Open").clicked() {
                        store::open_folder(&path);
                    }
                });
            });
        }
    }

    fn files_inner(&mut self, ui: &mut Ui) {
        let root = store::root();
        let rows = [
            ("App data folder", root.clone()),
            ("Instances", root.join("instances")),
            ("Game versions", root.join("versions")),
            ("Libraries", root.join("libraries")),
            ("Assets", root.join("assets")),
            ("Java runtimes", root.join("runtimes")),
            ("Skins", root.join("skins")),
        ];
        for (label, path) in rows {
            path_row(ui, label, &path);
        }
        ui.label(RichText::new("Settings and account files").strong().color(TEXT));
        ui.label(RichText::new(root.join("config.json").display().to_string()).monospace().size(12.0).color(MUTED));
        ui.label(RichText::new(root.join("settings.json").display().to_string()).monospace().size(12.0).color(MUTED));
    }

    fn storage_inner(&mut self, ui: &mut Ui, ctx: &egui::Context, idle: bool) {
        let Some(u) = self.usage.clone() else {
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label(RichText::new("Calculating…").color(MUTED));
            });
            return;
        };
        ui.horizontal(|ui| {
            ui.label(RichText::new(format!("Total: {}", fmt_size(u.total))).size(16.0).strong().color(TEXT));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if crate::theme::btn_en(ui, !self.scanning, "Refresh").clicked() {
                    self.want_scan = true;
                }
                if self.scanning {
                    ui.spinner();
                }
            });
        });
        ui.add_space(6.0);
        for (label, size) in &u.parts {
            let frac = if u.total > 0 { *size as f32 / u.total as f32 } else { 0.0 };
            ui.horizontal(|ui| {
                ui.add_sized([150.0, 18.0], egui::Label::new(RichText::new(*label).color(MUTED)));
                ui.add(ProgressBar::new(frac).desired_width(300.0).desired_height(8.0).fill(col_accent_dim()));
                ui.label(fmt_size(*size));
            });
        }
        ui.add_space(12.0);
        ui.label(RichText::new("Clean up").strong().color(TEXT));
        ui.add_space(4.0);

        let enabled = idle && !self.working;
        let cache_total: u64 = u.cache.iter().map(|c| c.1).sum();
        let unused_total: u64 = u.unused_versions.iter().map(|c| c.1).sum();
        let orphan_total: u64 = u.orphans.iter().map(|c| c.1).sum();

        let mut run: Option<(Vec<PathBuf>, &str)> = None;
        ui.horizontal(|ui| {
            ui.label("Cache: loader installers, modpack downloads, extracted natives");
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if u.cache.is_empty() {
                    ui.label(RichText::new("Nothing to clean").color(MUTED));
                } else if self.confirm_btn(ui, "cache", &format!("Clear {}", fmt_size(cache_total)), enabled) {
                    run = Some((u.cache.iter().map(|c| c.0.clone()).collect(), "cache"));
                }
            });
        });
        ui.horizontal(|ui| {
            ui.label(format!("Unused game versions ({})", u.unused_versions.len()))
                .on_hover_text("Versions no instance uses. Libraries and assets stay. Downloaded again when needed.");
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if u.unused_versions.is_empty() {
                    ui.label(RichText::new("Nothing to clean").color(MUTED));
                } else if self.confirm_btn(ui, "versions", &format!("Remove {}", fmt_size(unused_total)), enabled) {
                    run = Some((u.unused_versions.iter().map(|c| c.0.clone()).collect(), "unused game versions"));
                }
            });
        });
        ui.horizontal(|ui| {
            let names: Vec<String> = u.orphans.iter().map(|o| name_of(&o.0)).collect();
            ui.label(format!("Orphan instance folders ({})", u.orphans.len()))
                .on_hover_text(format!("Folders without an instance entry. Worlds inside are deleted too.\n{}", names.join("\n")));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if u.orphans.is_empty() {
                    ui.label(RichText::new("Nothing to clean").color(MUTED));
                } else if self.confirm_btn(ui, "orphans", &format!("Delete {}", fmt_size(orphan_total)), enabled) {
                    run = Some((u.orphans.iter().map(|c| c.0.clone()).collect(), "orphan instance folders"));
                }
            });
        });
        if let Some((paths, what)) = run {
            self.delete_paths(ctx, paths, what);
        }
        if self.working {
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label(RichText::new("Cleaning…").color(MUTED));
            });
        }
    }

    fn migrate_inner(&mut self, ui: &mut Ui, ctx: &egui::Context, idle: bool) {
        let cur = store::root();
        let def = store::default_root();
        ui.label(RichText::new("Current location").strong().color(TEXT));
        ui.label(RichText::new(cur.display().to_string()).monospace().size(12.0).color(MUTED));
        ui.add_space(8.0);

        let (running, stage, done, total) = {
            let m = self.mig.lock().unwrap();
            (m.running, m.stage.clone(), m.done, m.total)
        };
        if running {
            let frac = if total > 0 { done as f32 / total as f32 } else { 0.0 };
            ui.label(RichText::new(format!("{stage}  {} / {}", fmt_size(done), fmt_size(total))).color(TEXT));
            ui.add(ProgressBar::new(frac).show_percentage().desired_width(ui.available_width()));
            ui.label(RichText::new("Do not close the launcher until this finishes.").color(MUTED));
            return;
        }

        ui.horizontal(|ui| {
            if crate::theme::btn_en(ui, idle, "Choose new folder…").clicked() {
                if let Some(p) = rfd::FileDialog::new().set_title("Select new app data folder").pick_folder() {
                    let t = if is_effectively_empty(&p) { p } else { p.join("EmeraldLauncher") };
                    self.mig_target = Some(t);
                    self.status = None;
                }
            }
            if cur != def && crate::theme::btn_en(ui, idle, "Reset to default location").clicked() {
                self.mig_target = Some(def.clone());
                self.status = None;
            }
        });

        let Some(target) = self.mig_target.clone() else { return };
        ui.add_space(8.0);
        ui.label(RichText::new("New location").strong().color(TEXT));
        ui.label(RichText::new(target.display().to_string()).monospace().size(12.0).color(MUTED));
        ui.checkbox(&mut self.mig_delete_old, "Delete old folder contents after a successful move");
        match validate(&cur, &target) {
            Err(e) => {
                ui.label(RichText::new(e).color(DANGER));
            }
            Ok(()) => {
                ui.horizontal(|ui| {
                    if crate::theme::button(ui, "Move data", crate::theme::BtnKind::Primary, idle, vec2(0.0, 34.0), 14.0).clicked() {
                        {
                            let mut m = self.mig.lock().unwrap();
                            *m = Mig { running: true, stage: "Scanning files…".into(), ..Default::default() };
                        }
                        let (mig, ctx2, src, delete_old) = (self.mig.clone(), ctx.clone(), cur.clone(), self.mig_delete_old);
                        let dst = target.clone();
                        std::thread::spawn(move || {
                            let r = migrate(&src, &dst, delete_old, &mig, &ctx2);
                            let mut m = mig.lock().unwrap();
                            m.running = false;
                            m.result = Some(r);
                            ctx2.request_repaint();
                        });
                    }
                    if crate::theme::btn(ui, "Cancel").clicked() {
                        self.mig_target = None;
                    }
                });
                ui.label(RichText::new("Make sure the target drive has enough free space. On failure nothing is changed.").color(MUTED));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp(name: &str) -> PathBuf {
        let p = std::env::temp_dir().join(format!("ll-test-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&p);
        std::fs::create_dir_all(&p).unwrap();
        p
    }

    #[test]
    fn prefs_roundtrip_and_old_files() {
        let old: Settings = serde_json::from_str("{\"java_path\":\"j\"}").unwrap();
        assert_eq!((old.accent, old.glass, old.dock), (None, false, 0));
        let s = Settings { glass: true, dock: 1, accent: Some([1, 2, 3]), ..Default::default() };
        let back: Settings = serde_json::from_str(&serde_json::to_string(&s).unwrap()).unwrap();
        back.push_to_theme();
        assert!(theme::glass());
        assert_eq!(theme::dock_variant(), 1);
        assert_eq!(theme::accent_rgb(), [1, 2, 3]);
        Settings::default().push_to_theme();
        assert_eq!(theme::accent_rgb(), theme::DEFAULT_ACCENT);
    }

    #[test]
    fn validate_rules() {
        let src = tmp("src");
        assert!(validate(&src, &src).is_err());
        assert!(validate(&src, &src.join("inner")).is_err());
        assert!(validate(&src, src.parent().unwrap()).is_err());
        let full = tmp("full");
        std::fs::write(full.join("x"), "1").unwrap();
        assert!(validate(&src, &full).is_err());
        let only_ptr = tmp("ptr");
        std::fs::write(only_ptr.join(POINTER_NAME), "{}").unwrap();
        assert!(validate(&src, &only_ptr).is_ok());
        assert!(validate(&src, &tmp("new").join("a").join("b")).is_ok());
    }

    #[test]
    fn migrate_copies_and_deletes_old() {
        let src = tmp("m-src");
        std::fs::create_dir_all(src.join("instances/a/saves")).unwrap();
        std::fs::write(src.join("instances/a/saves/w.dat"), vec![7u8; 1000]).unwrap();
        std::fs::write(src.join("instances.json"), "[]").unwrap();
        std::fs::write(src.join(POINTER_NAME), "keep").unwrap();
        let dst = tmp("m-dst").join("EmeraldLauncher");
        let mig = Arc::new(Mutex::new(Mig::default()));
        let ctx = egui::Context::default();
        // set_root writes the real pointer file: point config dir at a temp HOME first
        std::env::set_var("HOME", tmp("home"));
        std::env::set_var("XDG_CONFIG_HOME", tmp("cfg"));
        let msg = migrate(&src, &dst, true, &mig, &ctx).unwrap();
        assert!(msg.contains("moved"), "{msg}");
        assert_eq!(std::fs::read(dst.join("instances/a/saves/w.dat")).unwrap().len(), 1000);
        assert!(dst.join("instances.json").is_file());
        assert!(!dst.join(POINTER_NAME).exists(), "pointer must not be copied");
        assert!(!src.join("instances").exists());
        assert!(src.join(POINTER_NAME).exists() || !src.exists());
        assert_eq!(store::root(), dst);
        assert_eq!(mig.lock().unwrap().done, 1002);
    }

    #[test]
    fn scan_finds_unused_and_orphans() {
        let root = tmp("scan");
        std::env::set_var("XDG_CONFIG_HOME", tmp("cfg2"));
        store::set_root(&root).unwrap();
        for (id, inherits) in [("1.20.1", None), ("1.19.4", None), ("fabric-1.20.1", Some("1.20.1")), ("fabric-1.18", Some("1.18"))] {
            let d = root.join("versions").join(id);
            std::fs::create_dir_all(d.join("natives")).unwrap();
            let j = match inherits {
                Some(b) => format!("{{\"inheritsFrom\":\"{b}\"}}"),
                None => "{}".into(),
            };
            std::fs::write(d.join(format!("{id}.json")), j).unwrap();
            std::fs::write(d.join("natives/n.so"), "x").unwrap();
        }
        std::fs::create_dir_all(root.join("versions/loaders")).unwrap();
        std::fs::create_dir_all(root.join("instances/keep")).unwrap();
        std::fs::create_dir_all(root.join("instances/gone")).unwrap();
        std::fs::create_dir_all(root.join("runtimes/java-21")).unwrap();
        std::fs::create_dir_all(root.join("runtimes/java-17.tmp")).unwrap();
        let u = scan(&["keep".into()], &["1.20.1".into()]);
        let mut unused: Vec<String> = u.unused_versions.iter().map(|x| name_of(&x.0)).collect();
        unused.sort();
        assert_eq!(unused, vec!["1.19.4", "fabric-1.18"]);
        assert_eq!(u.orphans.len(), 1);
        assert_eq!(name_of(&u.orphans[0].0), "gone");
        assert_eq!(u.runtimes.len(), 1);
        // cache: natives of the 2 used versions + the .tmp runtime
        assert_eq!(u.cache.len(), 3);
    }
}
