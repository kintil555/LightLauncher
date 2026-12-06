#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
#![allow(deprecated)]

mod auth;
mod config;
mod content;
mod files;
mod launch;
mod loader;
mod modrinth;
mod modpack;
mod mojang;
mod store;
mod theme;

use eframe::egui::{
    self, vec2, Align, Align2, Button, Color32, FontId, Frame, Layout, Margin, Order, Painter, Rect, RichText,
    Rounding, ScrollArea, Sense, Stroke, Ui,
};
use mojang::{Downloads, Status, VersionEntry};
use std::collections::HashMap;
use std::sync::{Arc, Mutex};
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
    Modpacks,
    Instance(String),
}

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
    cf_input: String,
}

fn main() -> eframe::Result<()> {
    config::ensure_file();
    let opts = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("LightLauncher")
            .with_inner_size([1180.0, 720.0])
            .with_min_inner_size([860.0, 520.0]),
        ..Default::default()
    };
    eframe::run_native("LightLauncher", opts, Box::new(|cc| Ok(Box::new(App::new(cc)))))
}

// ---------- helpers ----------

fn tile_color(name: &str) -> Color32 {
    let h = name.bytes().fold(7usize, |a, b| a.wrapping_mul(31).wrapping_add(b as usize));
    PALETTE[h % PALETTE.len()]
}

fn draw_tile(p: &Painter, rect: Rect, name: &str) {
    p.rect_filled(rect, Rounding::same(rect.width() * 0.2), tile_color(name));
    let ch = name.chars().next().unwrap_or('?').to_uppercase().to_string();
    p.text(rect.center(), Align2::CENTER_CENTER, ch, FontId::proportional(rect.width() * 0.5), ON_ACCENT);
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
    ui.add(
        Button::new(RichText::new(text).color(ON_ACCENT).size(16.0))
            .fill(ACCENT)
            .min_size(vec2(0.0, 38.0)),
    )
}

fn nav(ui: &mut Ui, icon: &str, active: bool, tip: &str) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(vec2(48.0, 48.0), Sense::click());
    let bg = if active {
        ACCENT
    } else if resp.hovered() {
        CARD_HOVER
    } else {
        CARD
    };
    ui.painter().rect_filled(rect, Rounding::same(12.0), bg);
    ui.painter().text(
        rect.center(),
        Align2::CENTER_CENTER,
        icon,
        FontId::proportional(22.0),
        if active { ON_ACCENT } else { TEXT },
    );
    resp.on_hover_text(tip)
}

fn card<R>(ui: &mut Ui, add: impl FnOnce(&mut Ui) -> R) -> R {
    Frame::none()
        .fill(CARD)
        .rounding(Rounding::same(14.0))
        .inner_margin(Margin::same(16.0))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            add(ui)
        })
        .inner
}

// ---------- app ----------

impl App {
    fn new(cc: &eframe::CreationContext<'_>) -> Self {
        theme::apply(&cc.egui_ctx);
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
            cf_input: store::curseforge_key(),
        }
    }

    fn log(&mut self, id: &str, msg: String) {
        self.logs.lock().unwrap().entry(id.to_string()).or_default().push(msg);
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
            mojang::start_client_download(entry, self.downloads.clone(), ctx.clone());
            return;
        }
        // Marked as busy so Play cannot start a second install.
        self.running.lock().unwrap().insert(inst.id.clone(), None);
        let (dls, ctx, logs, running) = (self.downloads.clone(), ctx.clone(), self.logs.clone(), self.running.clone());
        std::thread::spawn(move || {
            let log = |m: String| {
                logs.lock().unwrap().entry(inst.id.clone()).or_default().push(m);
                ctx.request_repaint();
            };
            let java = store::resolve_java(&inst.java);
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
        launch::launch(inst, entry, self.downloads.clone(), ctx.clone(), self.logs.clone(), self.running.clone());
    }

    fn discover_instance(&self) -> Option<store::Instance> {
        let id = self.discover_for.as_ref()?;
        self.instances.iter().find(|i| &i.id == id).cloned()
    }

    fn run_search(&mut self, ctx: &egui::Context) {
        *self.hits.lock().unwrap() = None;
        let ptype = DISC_TYPES[self.disc_type].0;
        let inst = self.discover_instance();
        let (mc, loaders) = match &inst {
            Some(i) => (Some(i.version.clone()), content::loaders_for(i, ptype)),
            None => (None, Vec::new()),
        };
        let (hits, q, ctx) = (self.hits.clone(), self.query.clone(), ctx.clone());
        std::thread::spawn(move || {
            let r = modrinth::search(&q, ptype, mc.as_deref(), &loaders);
            *hits.lock().unwrap() = Some(r);
            ctx.request_repaint();
        });
    }

    fn run_pack_search(&mut self, ctx: &egui::Context) {
        *self.pack_hits.lock().unwrap() = None;
        let (hits, q, ctx) = (self.pack_hits.clone(), self.pack_query.clone(), ctx.clone());
        std::thread::spawn(move || {
            let r = modrinth::search(&q, "modpack", None, &[]);
            *hits.lock().unwrap() = Some(r);
            ctx.request_repaint();
        });
    }

    fn open_pick(&mut self, ctx: &egui::Context, project: String, update: Option<String>) {
        let versions: Shared<Vec<modrinth::Version>> = Arc::new(Mutex::new(None));
        let (slot, p, ctx) = (versions.clone(), project.clone(), ctx.clone());
        std::thread::spawn(move || {
            let r = modrinth::versions(&p, None, &[]);
            *slot.lock().unwrap() = Some(r);
            ctx.request_repaint();
        });
        self.pack_pick = Some(PackPick { project, update, versions, sel: 0 });
    }

    fn modpack_env(&self, ctx: &egui::Context) -> modpack::Env {
        modpack::Env {
            manifest: self.manifest.clone(),
            dls: self.downloads.clone(),
            ctx: ctx.clone(),
            logs: self.logs.clone(),
            running: self.running.clone(),
            pending: self.pending.clone(),
        }
    }

    fn install_content(&mut self, ctx: &egui::Context, inst: store::Instance, p: &InstallPick) {
        self.log(&inst.id, format!("Installing {}…", p.title));
        self.show_dl = true;
        content::install(inst, p.project.clone(), p.title.clone(), p.ptype.clone(), self.downloads.clone(), ctx.clone(), self.logs.clone());
    }

    // ----- panels -----

    fn top_bar(&mut self, ctx: &egui::Context) {
        egui::TopBottomPanel::top("top")
            .exact_height(54.0)
            .frame(Frame::none().fill(PANEL).inner_margin(Margin::symmetric(18.0, 8.0)))
            .show(ctx, |ui| {
                ui.horizontal_centered(|ui| {
                    ui.label(RichText::new("LightLauncher").size(22.0).color(ACCENT));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let who = match &*self.account.lock().unwrap() {
                            Some(a) => format!("Playing as {}", a.name),
                            None => "Sign in".to_string(),
                        };
                        if ui.add(Button::new(who)).on_hover_text("Microsoft account").clicked() {
                            self.account_open = true;
                        }
                        let (active, frac) = self.dl_summary();
                        let btn = if active > 0 {
                            Button::new(RichText::new(format!("⬇ {}%", (frac * 100.0) as u32)).color(ON_ACCENT))
                                .fill(ACCENT)
                        } else {
                            Button::new("⬇")
                        };
                        if ui.add(btn).on_hover_text("Downloads").clicked() {
                            self.show_dl = !self.show_dl;
                        }
                        Frame::none()
                            .fill(CARD)
                            .rounding(Rounding::same(20.0))
                            .inner_margin(Margin::symmetric(14.0, 6.0))
                            .show(ui, |ui| {
                                let n = self.running.lock().unwrap().len();
                                ui.horizontal(|ui| {
                                    let (r, _) = ui.allocate_exact_size(vec2(8.0, 8.0), Sense::hover());
                                    ui.painter().circle_filled(r.center(), 4.0, if n > 0 { ACCENT } else { MUTED });
                                    let t = if n == 0 { "No instances running".to_string() } else { format!("{n} running") };
                                    ui.label(RichText::new(t).color(if n > 0 { ACCENT } else { MUTED }).size(14.0));
                                });
                            });
                    });
                });
            });
    }

    fn side_bar(&mut self, ctx: &egui::Context) {
        let mut goto: Option<View> = None;
        let mut new = false;
        egui::SidePanel::left("side")
            .exact_width(78.0)
            .resizable(false)
            .frame(Frame::none().fill(PANEL).inner_margin(Margin::symmetric(10.0, 12.0)))
            .show(ctx, |ui| {
                ui.vertical_centered(|ui| {
                    if nav(ui, "⌂", self.view == View::Home, "Home").clicked() {
                        goto = Some(View::Home);
                    }
                    if nav(ui, "🧭", self.view == View::Discover, "Discover").clicked() {
                        goto = Some(View::Discover);
                    }
                    if nav(ui, "👕", self.view == View::Skins, "Player skin").clicked() {
                        goto = Some(View::Skins);
                    }
                    if nav(ui, "📦", self.view == View::Modpacks, "Modpacks").clicked() {
                        goto = Some(View::Modpacks);
                    }
                    ui.separator();
                    ScrollArea::vertical().max_height(ui.available_height() - 64.0).show(ui, |ui| {
                        for inst in &self.instances {
                            let active = self.view == View::Instance(inst.id.clone());
                            let (rect, resp) = ui.allocate_exact_size(vec2(48.0, 48.0), Sense::click());
                            if active || resp.hovered() {
                                ui.painter().rect_stroke(
                                    rect.expand(2.0),
                                    Rounding::same(12.0),
                                    Stroke::new(2.0, if active { ACCENT } else { ACCENT_DIM }),
                                );
                            }
                            draw_tile(ui.painter(), rect, &inst.name);
                            if resp.on_hover_text(&inst.name).clicked() {
                                goto = Some(View::Instance(inst.id.clone()));
                            }
                        }
                    });
                    ui.with_layout(Layout::bottom_up(Align::Center), |ui| {
                        if nav(ui, "＋", false, "New instance").clicked() {
                            new = true;
                        }
                    });
                });
            });
        if let Some(v) = goto {
            if v == View::Discover {
                self.discover_for = None;
                self.discover_started = false;
            }
            self.view = v;
        }
        if new {
            self.new_open = true;
        }
    }

    fn home(&mut self, ui: &mut Ui) {
        let mut goto = None;
        let mut new = false;
        ui.horizontal(|ui| {
            ui.heading("Your instances");
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if accent_button(ui, "＋ New instance").clicked() {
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
            ui.horizontal_wrapped(|ui| {
                for inst in &self.instances {
                    let (rect, resp) = ui.allocate_exact_size(vec2(250.0, 100.0), Sense::click());
                    let rr = Rounding::same(14.0);
                    let p = ui.painter();
                    p.rect_filled(rect, rr, if resp.hovered() { CARD_HOVER } else { CARD });
                    if resp.hovered() {
                        p.rect_stroke(rect, rr, Stroke::new(1.0, ACCENT_DIM));
                    }
                    draw_tile(p, Rect::from_min_size(rect.min + vec2(14.0, 18.0), vec2(64.0, 64.0)), &inst.name);
                    p.text(
                        rect.min + vec2(92.0, 36.0),
                        Align2::LEFT_CENTER,
                        ellipsize(&inst.name, 13),
                        FontId::proportional(18.0),
                        TEXT,
                    );
                    p.text(
                        rect.min + vec2(92.0, 62.0),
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
            self.view = View::Home;
            return;
        };
        let (mut play, mut settings, mut stop, mut update_pack) = (false, false, false, false);
        let is_running = self.running.lock().unwrap().contains_key(id);
        ui.horizontal(|ui| {
            let (rect, _) = ui.allocate_exact_size(vec2(72.0, 72.0), Sense::hover());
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
                if ui.add(Button::new("⚙").min_size(vec2(40.0, 38.0))).on_hover_text("Instance settings").clicked() {
                    settings = true;
                }
                if is_running {
                    let b = Button::new(RichText::new("⏹  Stop").color(Color32::WHITE).size(16.0))
                        .fill(DANGER)
                        .min_size(vec2(0.0, 38.0));
                    if ui.add(b).clicked() {
                        stop = true;
                    }
                } else if accent_button(ui, "▶  Play").clicked() {
                    play = true;
                }
            });
        });
        ui.separator();
        ui.horizontal(|ui| {
            for (t, l) in [(Tab::Content, "Content"), (Tab::Files, "Files"), (Tab::Worlds, "Worlds"), (Tab::Logs, "Logs")] {
                ui.selectable_value(&mut self.tab, t, l);
            }
        });
        let dir = store::instance_dir(&inst.id);
        match self.tab {
            Tab::Content => {
                let mods = store::mods(&inst.id);
                let mut remove: Option<String> = None;
                ui.horizontal(|ui| {
                    if accent_button(ui, "＋ Add mods").clicked() {
                        if let Some(files) = rfd::FileDialog::new().add_filter("Mods", &["jar"]).pick_files() {
                            let mdir = dir.join("mods");
                            let _ = std::fs::create_dir_all(&mdir);
                            for f in files {
                                if let Some(n) = f.file_name() {
                                    let _ = std::fs::copy(&f, mdir.join(n));
                                }
                            }
                        }
                    }
                    if ui.button("🧭 Browse content").clicked() {
                        self.discover_for = Some(id.to_string());
                        self.discover_started = false;
                        self.view = View::Discover;
                    }
                    if !inst.modpack_id.is_empty() && ui.button("⟳ Update modpack").clicked() {
                        update_pack = true;
                    }
                    ui.label(RichText::new(format!("{} mods", mods.len())).color(MUTED));
                });
                if mods.is_empty() {
                    card(ui, |ui| {
                        ui.label(RichText::new("No mods installed. Add .jar files or browse Discover.").color(MUTED));
                    });
                }
                ScrollArea::vertical().show(ui, |ui| {
                    for m in &mods {
                        Frame::none()
                            .fill(CARD)
                            .rounding(Rounding::same(10.0))
                            .inner_margin(Margin::symmetric(14.0, 8.0))
                            .show(ui, |ui| {
                                ui.set_width(ui.available_width());
                                ui.horizontal(|ui| {
                                    ui.label(m.as_str());
                                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                        if ui.add(Button::new(RichText::new("✕").color(DANGER))).on_hover_text("Remove").clicked() {
                                            remove = Some(m.clone());
                                        }
                                    });
                                });
                            });
                    }
                });
                if let Some(m) = remove {
                    let _ = std::fs::remove_file(dir.join("mods").join(m));
                }
            }
            Tab::Files => {
                card(ui, |ui| {
                    ui.label(RichText::new(dir.display().to_string()).monospace().color(MUTED));
                    let jar = store::jar_path(&inst.version);
                    let size = std::fs::metadata(&jar).map(|m| fmt_bytes(m.len())).unwrap_or_else(|_| "missing".into());
                    ui.label(format!("Client jar {}: {}", inst.version, size));
                    if ui.button("📂 Open instance folder").clicked() {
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
                for w in worlds {
                    card(ui, |ui| {
                        ui.label(w);
                    });
                }
            }
            Tab::Logs => {
                let lines = self.logs.lock().unwrap().get(id).cloned().unwrap_or_default();
                card(ui, |ui| {
                    ScrollArea::vertical().stick_to_bottom(true).max_height(360.0).show(ui, |ui| {
                        if lines.is_empty() {
                            ui.label(RichText::new("No logs yet.").color(MUTED));
                        }
                        for l in lines {
                            ui.label(RichText::new(l).monospace().color(MUTED));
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
    }

    fn discover(&mut self, ui: &mut Ui, ctx: &egui::Context) {
        if !self.discover_started {
            self.discover_started = true;
            self.run_search(ctx);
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
                ui.label(RichText::new(format!("Installing into {}  •  {l} {}", t.name, t.version)).color(ACCENT));
                if ui.small_button("✕ Any instance").clicked() {
                    clear = true;
                }
            });
        }
        let before = self.disc_type;
        ui.horizontal(|ui| {
            for (i, (_, l)) in DISC_TYPES.iter().enumerate() {
                ui.selectable_value(&mut self.disc_type, i, *l);
            }
        });
        if before != self.disc_type {
            go = true;
        }
        ui.horizontal(|ui| {
            let r = ui.add(
                egui::TextEdit::singleline(&mut self.query)
                    .hint_text("Search on Modrinth")
                    .desired_width(360.0),
            );
            if r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                go = true;
            }
            if accent_button(ui, "Search").clicked() {
                go = true;
            }
        });
        if go {
            self.run_search(ctx);
        }
        let state = self.hits.lock().unwrap().clone();
        let mut chosen: Option<modrinth::Hit> = None;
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
                ScrollArea::vertical().show(ui, |ui| {
                    for h in hits {
                        card(ui, |ui| {
                            ui.horizontal(|ui| {
                                let (rect, _) = ui.allocate_exact_size(vec2(44.0, 44.0), Sense::hover());
                                draw_tile(ui.painter(), rect, &h.title);
                                ui.vertical(|ui| {
                                    ui.label(RichText::new(&h.title).size(18.0).color(ACCENT));
                                    ui.label(
                                        RichText::new(format!("by {}  •  ⬇ {}", h.author, fmt_num(h.downloads)))
                                            .size(13.0)
                                            .color(MUTED),
                                    );
                                });
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    if accent_button(ui, "⬇ Install").clicked() {
                                        chosen = Some(h.clone());
                                    }
                                });
                            });
                            ui.label(ellipsize(&h.desc, 140));
                        });
                    }
                });
            }
        }
        if let Some(h) = chosen {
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
        ui.heading("Modpacks");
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
                if ui.button("📥 Import .mrpack / CurseForge .zip").clicked() {
                    import = true;
                }
            });
        });
        ui.horizontal(|ui| {
            ui.label(RichText::new("CurseForge API key").color(MUTED));
            let cf_env = config::curseforge_key_from_env();
            let r = ui.add_enabled(
                !cf_env,
                egui::TextEdit::singleline(&mut self.cf_input)
                    .password(true)
                    .hint_text(if cf_env { "set by LIGHTLAUNCHER_CF_KEY" } else { "only needed for CurseForge .zip packs" })
                    .desired_width(280.0),
            );
            if r.changed() {
                store::save_curseforge_key(&self.cf_input);
            }
            ui.hyperlink_to("get a key", "https://console.curseforge.com");
        });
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
        match &state {
            None => {
                ui.label(RichText::new("Searching…").color(MUTED));
            }
            Some(Err(e)) => {
                ui.label(RichText::new(format!("Error: {e}")).color(DANGER));
            }
            Some(Ok(hits)) => {
                ScrollArea::vertical().show(ui, |ui| {
                    for h in hits {
                        card(ui, |ui| {
                            ui.horizontal(|ui| {
                                let (rect, _) = ui.allocate_exact_size(vec2(44.0, 44.0), Sense::hover());
                                draw_tile(ui.painter(), rect, &h.title);
                                ui.vertical(|ui| {
                                    ui.label(RichText::new(&h.title).size(18.0).color(ACCENT));
                                    ui.label(
                                        RichText::new(format!("by {}  •  ⬇ {}", h.author, fmt_num(h.downloads)))
                                            .size(13.0)
                                            .color(MUTED),
                                    );
                                });
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    if accent_button(ui, "⬇ Install").clicked() {
                                        chosen = Some(h.id.clone());
                                    }
                                });
                            });
                            ui.label(ellipsize(&h.desc, 140));
                        });
                    }
                });
            }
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
        egui::Window::new("Install to…")
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .anchor(Align2::CENTER_CENTER, [0.0, 0.0])
            .show(ctx, |ui| {
                ui.set_width(380.0);
                ui.label(RichText::new(pick.title.as_str()).size(18.0).color(ACCENT));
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
                    if ui.button("＋ New instance").clicked() {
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
        egui::Window::new(if updating { "Update modpack" } else { "Install modpack" })
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .anchor(Align2::CENTER_CENTER, [0.0, 0.0])
            .show(ctx, |ui| {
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
        egui::Window::new("New instance")
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .anchor(Align2::CENTER_CENTER, [0.0, 0.0])
            .show(ctx, |ui| {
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
                            retry = ui.button("Retry").clicked();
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
        let (mut open, mut delete, mut changed) = (true, false, false);
        egui::Window::new("Instance settings")
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .anchor(Align2::CENTER_CENTER, [0.0, 0.0])
            .show(ctx, |ui| {
                ui.set_width(340.0);
                let inst = &mut self.instances[idx];
                ui.label("Name");
                changed |= ui.add(egui::TextEdit::singleline(&mut inst.name).desired_width(f32::INFINITY)).changed();
                ui.label("Max RAM (MB)");
                changed |= ui.add(egui::DragValue::new(&mut inst.max_ram).clamp_range(512..=32768).speed(64)).changed();
                ui.label("Java path");
                changed |= ui.add(egui::TextEdit::singleline(&mut inst.java).desired_width(f32::INFINITY)).changed();
                ui.add_space(6.0);
                if ui.add(Button::new(RichText::new("Delete instance").color(DANGER))).clicked() {
                    delete = true;
                }
            });
        if changed {
            store::save(&self.instances);
        }
        if delete {
            let _ = std::fs::remove_dir_all(store::instance_dir(&id));
            self.instances.remove(idx);
            store::save(&self.instances);
            self.view = View::Home;
            open = false;
        }
        self.settings_open = open;
    }

    fn account_window(&mut self, ctx: &egui::Context) {
        if !self.account_open {
            return;
        }
        let mut open = true;
        let (mut sign_out, mut cancel, mut login, mut login_browser) = (false, false, false, false);
        let from_env = store::client_id_from_env();
        let acct = self.account.lock().unwrap().clone();
        let st = self.auth.lock().unwrap().clone();
        egui::Window::new("Account")
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .anchor(Align2::CENTER_CENTER, [0.0, 0.0])
            .show(ctx, |ui| {
                ui.set_width(380.0);
                ui.label("Microsoft OAuth Client ID");
                ui.horizontal(|ui| {
                    let field = egui::TextEdit::singleline(&mut self.client_input)
                        .id(egui::Id::new("client_id"))
                        .hint_text("xxxxxxxx-xxxx-xxxx-xxxx-xxxxxxxxxxxx")
                        .desired_width(300.0);
                    let mut changed = ui.add_enabled(!from_env, field).changed();
                    if ui.add_enabled(!from_env, Button::new("Paste")).clicked() {
                        // Replace the whole value: select all, then paste.
                        self.client_input.clear();
                        ui.memory_mut(|m| m.request_focus(egui::Id::new("client_id")));
                        ui.ctx().send_viewport_cmd(egui::ViewportCommand::RequestPaste);
                        changed = false;
                    }
                    if changed {
                        store::save_client_id(&self.client_input);
                    }
                });
                let note = if from_env {
                    "Set by LIGHTLAUNCHER_CLIENT_ID.".to_string()
                } else {
                    format!("Saved automatically. Config: {}", config::user_path().display())
                };
                ui.label(RichText::new(note.as_str()).size(12.0).color(MUTED));
                ui.label(RichText::new("NOT APPROVED BY OR ASSOCIATED WITH MOJANG OR MICROSOFT").size(11.0).color(MUTED));
                let id_ok = config::is_valid_client_id(&self.client_input);
                if self.client_input.trim().is_empty() {
                    ui.label(RichText::new("Paste your Azure client ID above to enable sign-in.").size(12.0).color(DANGER));
                } else if !id_ok {
                    ui.label(RichText::new("Not a valid client ID (expected xxxxxxxx-xxxx-xxxx-xxxx-xxxxxxxxxxxx).").size(12.0).color(DANGER));
                }
                ui.horizontal(|ui| {
                    ui.hyperlink_to("Needs an app approved by Mojang", "https://aka.ms/mce-reviewappid");
                    if ui.small_button("Open config folder").clicked() {
                        store::open_folder(&store::root());
                    }
                });
                ui.separator();
                if let Some(a) = &acct {
                    ui.label(RichText::new(format!("Playing as {}", a.name)).size(20.0).color(ACCENT));
                    ui.label(RichText::new(a.uuid.as_str()).size(12.0).color(MUTED));
                    if ui.button("Sign out").clicked() {
                        sign_out = true;
                    }
                    return;
                }
                match &st {
                    auth::Auth::Code { code, uri } => {
                        ui.label(format!("Open {uri} and enter this code:"));
                        ui.label(RichText::new(code.as_str()).size(34.0).color(ACCENT));
                        ui.horizontal(|ui| {
                            if ui.button("Copy code").clicked() {
                                ui.output_mut(|o| o.copied_text = code.clone());
                            }
                            if ui.button("Open page").clicked() {
                                store::open_url(uri);
                            }
                            if ui.button("Cancel").clicked() {
                                cancel = true;
                            }
                        });
                    }
                    auth::Auth::Working(m) => {
                        ui.label(RichText::new(m.as_str()).color(MUTED));
                        if ui.button("Cancel").clicked() {
                            cancel = true;
                        }
                    }
                    _ => {
                        if let auth::Auth::Error(e) = &st {
                            ui.label(RichText::new(e.as_str()).color(DANGER));
                        }
                        ui.horizontal(|ui| {
                            if ui.add_enabled(id_ok, egui::Button::new("Sign in (device code)")).clicked() {
                                login = true;
                            }
                            if ui.add_enabled(id_ok, egui::Button::new("Sign in (browser)")).clicked() {
                                login_browser = true;
                            }
                        });
                        ui.label(RichText::new("Browser sign-in needs redirect URI http://localhost on the Azure app.").size(11.0).color(MUTED));
                    }
                }
            });
        if sign_out {
            auth::sign_out(&self.account);
        }
        if cancel {
            *self.auth.lock().unwrap() = auth::Auth::Idle;
        }
        if login_browser {
            auth::start_login_browser(self.client_input.trim().to_string(), self.auth.clone(), self.account.clone(), ctx.clone());
        }
        if login {
            auth::start_login(self.client_input.trim().to_string(), self.auth.clone(), self.account.clone(), ctx.clone());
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
                Frame::none()
                    .fill(PANEL)
                    .stroke(Stroke::new(1.0, CARD_HOVER))
                    .rounding(Rounding::same(14.0))
                    .inner_margin(Margin::same(14.0))
                    .show(ui, |ui| {
                        ui.set_width(340.0);
                        let mut g = self.downloads.lock().unwrap();
                        ui.horizontal(|ui| {
                            ui.label(RichText::new("Downloads").size(18.0).color(ACCENT));
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                if ui.small_button("Clear finished").clicked() {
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
                            ui.add(egui::ProgressBar::new(frac).fill(ACCENT).desired_width(ui.available_width()));
                            let (txt, col) = match &d.status {
                                Status::Running if d.count => (format!("{} / {} files", d.done, d.total), MUTED),
                                Status::Running => (format!("{} / {}", fmt_bytes(d.done), fmt_bytes(d.total)), MUTED),
                                Status::Done => ("Done".to_string(), ACCENT),
                                Status::Failed(e) => (format!("Failed: {e}"), DANGER),
                            };
                            ui.label(RichText::new(txt).size(13.0).color(col));
                        }
                    });
            });
    }
}

impl eframe::App for App {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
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
        self.top_bar(ctx);
        self.side_bar(ctx);
        egui::CentralPanel::default()
            .frame(Frame::none().fill(BG).inner_margin(Margin::same(24.0)))
            .show(ctx, |ui| match self.view.clone() {
                View::Home => self.home(ui),
                View::Discover => self.discover(ui, ctx),
                View::Skins => App::placeholder(ui, "Player skin", "Skin manager coming soon. See TODO.md"),
                View::Modpacks => self.modpacks(ui, ctx),
                View::Instance(id) => self.instance_page(ui, ctx, &id),
            });
        self.new_window(ctx);
        self.dest_window(ctx);
        self.pick_window(ctx);
        self.settings_window(ctx);
        self.account_window(ctx);
        self.downloads_popup(ctx);
    }
}
