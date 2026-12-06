//! Skins tab: saved skin presets (gradient cards), 3D preview, edit dialog (texture / arm style / cape),
//! apply to the Microsoft account via the Minecraft services API.
use crate::skinview::{self, gradient_rrect, grid_cols, mix, SkinTex};
use crate::{auth, store, theme::*};
use eframe::egui::{
    self, pos2, vec2, Align2, Button, Color32, Context, FontId, Rect, RichText, CornerRadius, ScrollArea, Sense, Stroke, TextEdit,
    TextureHandle, Ui,
};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::io::{Read, Write};
use std::sync::{Arc, Mutex};
use std::time::Duration;

type Slot<T> = Arc<Mutex<Option<Result<T, String>>>>;

const PROFILE_URL: &str = "https://api.minecraftservices.com/minecraft/profile";
const SKINS_URL: &str = "https://api.minecraftservices.com/minecraft/profile/skins";
const CAPE_URL: &str = "https://api.minecraftservices.com/minecraft/profile/capes/active";
const PITCH: f32 = 0.18;

// ---------- storage ----------

#[derive(Serialize, Deserialize, Clone)]
struct Entry {
    id: String,
    name: String,
    #[serde(default)]
    slim: bool,
    /// Mojang cape id (must be owned by the signed-in account to be applied)
    #[serde(default)]
    cape: Option<String>,
}

#[derive(Serialize, Deserialize, Default)]
struct Saved {
    #[serde(default)]
    selected: Option<String>,
    #[serde(default)]
    skins: Vec<Entry>,
    /// Account UUIDs whose current skin was already auto-imported
    #[serde(default)]
    imported: Vec<String>,
}

fn dir() -> std::path::PathBuf {
    store::root().join("skins")
}
fn skin_path(id: &str) -> std::path::PathBuf {
    dir().join(format!("{id}.png"))
}
fn index_path() -> std::path::PathBuf {
    dir().join("skins.json")
}
fn new_id() -> String {
    let n = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0);
    format!("{n:x}")
}

// ---------- network ----------

fn agent() -> ureq::Agent {
    ureq::AgentBuilder::new().user_agent("LightLauncher").timeout(Duration::from_secs(25)).build()
}

fn err_text(e: ureq::Error) -> String {
    match e {
        ureq::Error::Status(401, _) => "Session expired, sign in again".to_string(),
        ureq::Error::Status(code, r) => {
            let body = r.into_string().unwrap_or_default();
            let body: String = body.chars().take(200).collect();
            format!("HTTP {code}: {body}")
        }
        e => e.to_string(),
    }
}

fn get_bytes(url: &str) -> Result<Vec<u8>, String> {
    let url = url.replacen("http://", "https://", 1);
    let r = agent().get(&url).call().map_err(err_text)?;
    let mut v = Vec::new();
    r.into_reader().take(8_000_000).read_to_end(&mut v).map_err(|e| e.to_string())?;
    Ok(v)
}

struct CapeData {
    id: String,
    alias: String,
    active: bool,
    png: Vec<u8>,
}

struct Profile {
    skin: Option<(Vec<u8>, bool)>,
    capes: Vec<CapeData>,
}

fn fetch_profile(token: &str) -> Result<Profile, String> {
    let r = agent().get(PROFILE_URL).set("Authorization", &format!("Bearer {token}")).call().map_err(err_text)?;
    let j: serde_json::Value = r.into_json().map_err(|e| e.to_string())?;
    let mut skin = None;
    if let Some(arr) = j["skins"].as_array() {
        let s = arr.iter().find(|s| s["state"] == "ACTIVE").or(arr.first());
        if let Some(s) = s {
            if let Some(u) = s["url"].as_str() {
                let slim = s["variant"].as_str().map(|v| v.eq_ignore_ascii_case("slim")).unwrap_or(false);
                skin = get_bytes(u).ok().map(|b| (b, slim));
            }
        }
    }
    let mut capes = Vec::new();
    for c in j["capes"].as_array().into_iter().flatten() {
        let (Some(id), Some(url)) = (c["id"].as_str(), c["url"].as_str()) else { continue };
        if let Ok(png) = get_bytes(url) {
            capes.push(CapeData {
                id: id.to_string(),
                alias: c["alias"].as_str().unwrap_or("Cape").to_string(),
                active: c["state"] == "ACTIVE",
                png,
            });
        }
    }
    Ok(Profile { skin, capes })
}

fn upload_skin(token: &str, png: &[u8], slim: bool) -> Result<(), String> {
    let b = "----LightLauncherBoundary7MA4YWxkTrZu0gW";
    let mut body: Vec<u8> = Vec::with_capacity(png.len() + 400);
    let variant = if slim { "slim" } else { "classic" };
    write!(body, "--{b}\r\nContent-Disposition: form-data; name=\"variant\"\r\n\r\n{variant}\r\n").map_err(|e| e.to_string())?;
    write!(body, "--{b}\r\nContent-Disposition: form-data; name=\"file\"; filename=\"skin.png\"\r\nContent-Type: image/png\r\n\r\n")
        .map_err(|e| e.to_string())?;
    body.extend_from_slice(png);
    write!(body, "\r\n--{b}--\r\n").map_err(|e| e.to_string())?;
    agent()
        .post(SKINS_URL)
        .set("Authorization", &format!("Bearer {token}"))
        .set("Content-Type", &format!("multipart/form-data; boundary={b}"))
        .send_bytes(&body)
        .map_err(err_text)?;
    Ok(())
}

fn set_cape(token: &str, cape: Option<&str>) -> Result<(), String> {
    let auth = format!("Bearer {token}");
    match cape {
        Some(id) => agent()
            .put(CAPE_URL)
            .set("Authorization", &auth)
            .set("Content-Type", "application/json")
            .send_string(&format!("{{\"capeId\":\"{id}\"}}"))
            .map(|_| ()),
        None => agent().delete(CAPE_URL).set("Authorization", &auth).call().map(|_| ()),
    }
    .map_err(err_text)
}

// ---------- ui state ----------

struct Draft {
    editing: Option<String>,
    name: String,
    slim: bool,
    cape: Option<String>,
    png: Option<Vec<u8>>,
    replaced: bool,
    tex: Option<SkinTex>,
    yaw: f32,
    err: Option<String>,
}

pub struct SkinsUi {
    saved: Saved,
    loaded: bool,
    tex: HashMap<String, Option<SkinTex>>,
    capes: Vec<CapeData>,
    cape_alias: HashMap<String, String>,
    cape_tex: HashMap<String, TextureHandle>,
    acct_skin: Option<(Vec<u8>, bool)>,
    profile: Slot<Profile>,
    fetching: bool,
    fetched_for: String,
    acct_name: String,
    draft: Option<Draft>,
    yaw: f32,
    hy: f32,
    hp: f32,
    task: Slot<String>,
    busy: bool,
    msg: Option<(bool, String)>,
}

fn tint(name: &str) -> Color32 {
    let h = name.bytes().fold(7usize, |a, b| a.wrapping_mul(31).wrapping_add(b as usize));
    PALETTE[h % PALETTE.len()]
}

fn ellipsize(s: &str, max: usize) -> String {
    if s.chars().count() <= max {
        s.to_string()
    } else {
        format!("{}…", s.chars().take(max.saturating_sub(1)).collect::<String>())
    }
}

fn cape_uv() -> Rect {
    // outer face of the cape texture (64x32 layout)
    Rect::from_min_max(pos2(1.0 / 64.0, 1.0 / 32.0), pos2(11.0 / 64.0, 17.0 / 32.0))
}

impl SkinsUi {
    pub fn new() -> Self {
        Self {
            saved: Saved::default(),
            loaded: false,
            tex: HashMap::new(),
            capes: Vec::new(),
            cape_alias: HashMap::new(),
            cape_tex: HashMap::new(),
            acct_skin: None,
            profile: Arc::new(Mutex::new(None)),
            fetching: false,
            fetched_for: String::new(),
            acct_name: String::new(),
            draft: None,
            yaw: 0.6,
            hy: 0.0,
            hp: 0.0,
            task: Arc::new(Mutex::new(None)),
            busy: false,
            msg: None,
        }
    }

    fn load(&mut self) {
        self.loaded = true;
        self.saved = std::fs::read_to_string(index_path()).ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default();
        let ok = self.saved.selected.as_ref().map(|id| self.saved.skins.iter().any(|e| &e.id == id)).unwrap_or(false);
        if !ok {
            self.saved.selected = self.saved.skins.first().map(|e| e.id.clone());
        }
    }

    fn save(&mut self) {
        let _ = std::fs::create_dir_all(dir());
        match serde_json::to_string_pretty(&self.saved) {
            Ok(s) => {
                if let Err(e) = std::fs::write(index_path(), s) {
                    self.msg = Some((false, format!("Could not save skins: {e}")));
                }
            }
            Err(e) => self.msg = Some((false, e.to_string())),
        }
    }

    fn selected(&self) -> Option<Entry> {
        let id = self.saved.selected.as_ref()?;
        self.saved.skins.iter().find(|e| &e.id == id).cloned()
    }

    fn tex_for(&mut self, ctx: &Context, id: &str) -> Option<SkinTex> {
        if !self.tex.contains_key(id) {
            let t = std::fs::read(skin_path(id)).ok().and_then(|b| skinview::load_skin(ctx, id, &b).ok());
            self.tex.insert(id.to_string(), t);
        }
        self.tex.get(id).and_then(|t| t.clone())
    }

    fn cape_for(&self, id: &Option<String>) -> Option<TextureHandle> {
        id.as_ref().and_then(|c| self.cape_tex.get(c).cloned())
    }

    fn poll(&mut self, ctx: &Context, account: &auth::AccountSlot) {
        let r = self.profile.lock().unwrap().take();
        if let Some(r) = r {
            self.fetching = false;
            match r {
                Ok(p) => {
                    self.cape_tex.clear();
                    self.cape_alias.clear();
                    for c in &p.capes {
                        if let Ok(t) = skinview::load_cape(ctx, &c.id, &c.png) {
                            self.cape_tex.insert(c.id.clone(), t);
                            self.cape_alias.insert(c.id.clone(), c.alias.clone());
                        }
                    }
                    self.capes = p.capes;
                    self.acct_skin = p.skin;
                    let uuid = self.fetched_for.clone();
                    if !uuid.is_empty() && self.acct_skin.is_some() && !self.saved.imported.contains(&uuid) {
                        self.saved.imported.push(uuid);
                        let name = if self.acct_name.is_empty() { "Current skin".to_string() } else { self.acct_name.clone() };
                        self.import_current(&name);
                    }
                }
                Err(e) => self.msg = Some((false, e)),
            }
        }
        let t = self.task.lock().unwrap().take();
        if let Some(t) = t {
            self.busy = false;
            match t {
                Ok(m) => {
                    self.msg = Some((true, m));
                    self.fetched_for.clear(); // refresh account skin/capes
                }
                Err(e) => self.msg = Some((false, e)),
            }
        }
        let acc = account.lock().unwrap().clone();
        match acc {
            Some(a) => {
                self.acct_name = a.name.clone();
                if !self.fetching && self.fetched_for != a.uuid {
                    self.fetching = true;
                    self.fetched_for = a.uuid.clone();
                    let slot = self.profile.clone();
                    let ctx = ctx.clone();
                    std::thread::spawn(move || {
                        let r = std::panic::catch_unwind(|| fetch_profile(&a.mc_token)).unwrap_or_else(|_| Err("Internal error".to_string()));
                        *slot.lock().unwrap() = Some(r);
                        ctx.request_repaint();
                    });
                }
            }
            None => {
                if !self.fetched_for.is_empty() {
                    self.fetched_for.clear();
                    self.capes.clear();
                    self.cape_tex.clear();
                    self.cape_alias.clear();
                    self.acct_skin = None;
                }
            }
        }
    }

    fn apply(&mut self, ctx: &Context, account: &auth::AccountSlot) {
        let Some(acc) = account.lock().unwrap().clone() else {
            self.msg = Some((false, "Sign in first".into()));
            return;
        };
        let Some(e) = self.selected() else { return };
        let Ok(png) = std::fs::read(skin_path(&e.id)) else {
            self.msg = Some((false, "Skin file missing".into()));
            return;
        };
        let cape = e.cape.clone().filter(|c| self.capes.iter().any(|x| &x.id == c));
        self.busy = true;
        self.msg = None;
        let slot = self.task.clone();
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let r = upload_skin(&acc.mc_token, &png, e.slim)
                .and_then(|_| set_cape(&acc.mc_token, cape.as_deref()))
                .map(|_| "Skin applied to your account".to_string());
            *slot.lock().unwrap() = Some(r);
            ctx.request_repaint();
        });
    }

    fn import_current(&mut self, name: &str) {
        let Some((png, slim)) = self.acct_skin.clone() else { return };
        let id = new_id();
        let _ = std::fs::create_dir_all(dir());
        if let Err(e) = std::fs::write(skin_path(&id), &png) {
            self.msg = Some((false, format!("Could not save skin: {e}")));
            return;
        }
        let cape = self.capes.iter().find(|c| c.active).map(|c| c.id.clone());
        self.saved.skins.push(Entry { id: id.clone(), name: name.to_string(), slim, cape });
        self.saved.selected = Some(id);
        self.save();
    }

    fn open_new(&mut self) {
        self.draft = Some(Draft {
            editing: None,
            name: String::new(),
            slim: false,
            cape: None,
            png: None,
            replaced: false,
            tex: None,
            yaw: 0.5,
            err: None,
        });
    }

    fn open_edit(&mut self, ctx: &Context, id: &str) {
        let Some(e) = self.saved.skins.iter().find(|e| e.id == id).cloned() else { return };
        let png = std::fs::read(skin_path(id)).ok();
        let tex = png.as_ref().and_then(|b| skinview::load_skin(ctx, "draft", b).ok());
        self.draft = Some(Draft { editing: Some(e.id), name: e.name, slim: e.slim, cape: e.cape, png, replaced: false, tex, yaw: 0.5, err: None });
    }

    // ---------- main view ----------

    /// Home-screen head that follows the mouse; darkens with a white skin icon on hover. True when clicked.
    pub fn hero_head(&mut self, ui: &mut Ui, ctx: &Context, account: &auth::AccountSlot, size: f32) -> bool {
        if !self.loaded {
            self.load();
        }
        self.poll(ctx, account);
        let (rect, resp) = ui.allocate_exact_size(vec2(size, size), Sense::click());
        let t = ctx.animate_bool_with_time(resp.id, resp.hovered(), 0.15);
        let (ty, tp) = match ui.input(|i| i.pointer.hover_pos()) {
            Some(m) => {
                let d = m - rect.center();
                ((d.x / 400.0).clamp(-1.0, 1.0) * 0.9, (d.y / 300.0).clamp(-1.0, 1.0) * 0.55)
            }
            None => (0.0, 0.0),
        };
        let k = 1.0 - (-14.0 * ui.input(|i| i.stable_dt).min(0.1)).exp();
        self.hy += (ty - self.hy) * k;
        self.hp += (tp - self.hp) * k;
        if (ty - self.hy).abs() > 0.002 || (tp - self.hp).abs() > 0.002 {
            ctx.request_repaint();
        }
        let r = Rect::from_center_size(rect.center(), rect.size() * (1.0 + 0.06 * t));
        let sel = self.selected();
        match sel.as_ref().and_then(|e| self.tex_for(ctx, &e.id)) {
            Some(tex) => skinview::draw_head(&ui.painter_at(r.expand(24.0)), r, self.hy, self.hp, &tex, t),
            None => {
                let b = r.shrink(size * 0.14);
                gradient_rrect(ui.painter(), b, 22.0, mix(col_card_hover(), Color32::BLACK, 0.5 * t), mix(col_card(), Color32::BLACK, 0.5 * t));
                ui.painter().text(b.center(), Align2::CENTER_CENTER, "?", FontId::proportional(size * 0.27), mix(MUTED, Color32::BLACK, 0.5 * t));
            }
        }
        if t > 0.0 {
            ui.painter().text(rect.center(), Align2::CENTER_CENTER, "👕", FontId::proportional(size * 0.3), Color32::WHITE.gamma_multiply(t));
        }
        resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked()
    }

    pub fn ui(&mut self, ui: &mut Ui, ctx: &Context, account: &auth::AccountSlot) {
        if !self.loaded {
            self.load();
        }
        self.poll(ctx, account);
        let signed = account.lock().unwrap().is_some();
        // Centre the whole page (preview + saved skins) horizontally.
        let avail_w = ui.available_width();
        let grid_w = (avail_w - 316.0).clamp(300.0, 760.0);
        let pad = ((avail_w - (316.0 + grid_w)) / 2.0).max(0.0);
        ui.horizontal(|ui| {
            ui.add_space(pad);
            ui.heading("Skins");
            ui.label(RichText::new(" Beta ").small().color(col_on_accent()).background_color(col_accent_dim()));
        });
        // keep the page above the floating dock
        let h = (ui.available_height() - 100.0).max(200.0);
        ui.horizontal_top(|ui| {
            ui.add_space(pad);
            self.left_panel(ui, ctx, account, signed, h);
            ui.add_space(36.0);
            ui.allocate_ui(vec2(grid_w, h), |ui| self.grid(ui, ctx));
        });
    }

    fn left_panel(&mut self, ui: &mut Ui, ctx: &Context, account: &auth::AccountSlot, signed: bool, avail_h: f32) {
        ui.vertical(|ui| {
            ui.set_width(280.0);
            ui.label(RichText::new("Preview").size(18.0).strong());
            let (rect, resp) = ui.allocate_exact_size(vec2(280.0, (avail_h - 190.0).clamp(150.0, 380.0)), Sense::drag());
            gradient_rrect(ui.painter(), rect, 16.0, Color32::from_rgb(34, 48, 66), Color32::from_rgb(15, 20, 27));
            ui.painter().rect_stroke(rect, CornerRadius::same(16), Stroke::new(1.0, col_card_hover()), egui::StrokeKind::Inside);
            let sel = self.selected();
            let skin = sel.as_ref().and_then(|e| self.tex_for(ctx, &e.id));
            match (&sel, &skin) {
                (Some(e), Some(t)) => {
                    let cape = self.cape_for(&e.cape);
                    skinview::draw_player(&ui.painter_at(rect), rect.shrink2(vec2(30.0, 28.0)), self.yaw, PITCH, e.slim, t, cape.as_ref());
                }
                _ => {
                    ui.painter().text(rect.center(), Align2::CENTER_CENTER, "No skin selected", FontId::proportional(16.0), MUTED);
                }
            }
            if resp.dragged() {
                self.yaw += resp.drag_delta().x * 0.012;
            } else if skin.is_some() {
                self.yaw += ui.input(|i| i.stable_dt).min(0.1) * 0.5;
                ctx.request_repaint_after(Duration::from_millis(33));
            }
            ui.label(RichText::new("Drag to rotate").small().color(MUTED));
            if let Some(e) = &sel {
                ui.label(RichText::new(ellipsize(&e.name, 26)).size(18.0).strong());
            }
            ui.horizontal_wrapped(|ui| {
                if let Some(e) = &sel {
                    if ui.button("✏ Edit").clicked() {
                        self.open_edit(ctx, &e.id);
                    }
                    if ui.button("Change cape").clicked() {
                        self.open_edit(ctx, &e.id);
                    }
                }
                let can_apply = signed && !self.busy && sel.is_some();
                let label = if self.busy { "Applying…" } else { "Apply to account" };
                if ui.add_enabled(can_apply, Button::new(RichText::new(label).color(col_on_accent())).fill(col_accent())).clicked() {
                    self.apply(ctx, account);
                }
                if self.acct_skin.is_some() && ui.button("Import current skin").clicked() {
                    let name = if self.acct_name.is_empty() { "Current skin".to_string() } else { self.acct_name.clone() };
                    self.import_current(&name);
                }
            });
            if !signed {
                ui.label(RichText::new("Sign in to apply skins and use capes.").small().color(MUTED));
            }
            if let Some((ok, m)) = &self.msg {
                ui.label(RichText::new(m).small().color(if *ok { col_accent() } else { DANGER }));
            }
        });
    }

    fn grid(&mut self, ui: &mut Ui, ctx: &Context) {
        ui.vertical(|ui| {
            ui.label(RichText::new("Saved skins").size(18.0).strong());
            let entries = self.saved.skins.clone();
            let mut add = false;
            let mut select: Option<String> = None;
            let mut edit: Option<String> = None;
            ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                let (_cols, cw) = grid_cols(ui.available_width() - 6.0, 150.0, 12.0);
                let ch = cw * 1.4;
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = vec2(12.0, 12.0);
                    let (rect, resp) = ui.allocate_exact_size(vec2(cw, ch), Sense::click());
                    let hov = resp.hovered();
                    gradient_rrect(ui.painter(), rect, 14.0, mix(col_card(), col_accent_dim(), if hov { 0.3 } else { 0.14 }), mix(col_card(), Color32::BLACK, 0.3));
                    ui.painter().rect_stroke(rect, CornerRadius::same(14), Stroke::new(1.0, if hov { col_accent_dim() } else { col_card_hover() }), egui::StrokeKind::Inside);
                    ui.painter().text(rect.center() - vec2(0.0, 12.0), Align2::CENTER_CENTER, "+", FontId::proportional(40.0), col_accent());
                    ui.painter().text(rect.center() + vec2(0.0, 26.0), Align2::CENTER_CENTER, "Add a skin", FontId::proportional(15.0), TEXT);
                    if resp.clicked() {
                        add = true;
                    }
                    for e in &entries {
                        let (rect, resp) = ui.allocate_exact_size(vec2(cw, ch), Sense::click());
                        let hov = resp.hovered();
                        let sel = self.saved.selected.as_deref() == Some(e.id.as_str());
                        let t = tint(&e.name);
                        gradient_rrect(
                            ui.painter(),
                            rect,
                            14.0,
                            mix(col_card(), t, if hov || sel { 0.36 } else { 0.22 }),
                            mix(col_card(), Color32::BLACK, 0.3),
                        );
                        ui.painter().rect_stroke(
                            rect,
                            CornerRadius::same(14),
                            Stroke::new(if sel { 2.0 } else { 1.0 }, if sel { col_accent() } else { col_card_hover() }),
                            egui::StrokeKind::Inside,
                        );
                        let prev = Rect::from_min_max(rect.min + vec2(10.0, 12.0), pos2(rect.max.x - 10.0, rect.max.y - 38.0));
                        if let Some(tx) = self.tex_for(ctx, &e.id) {
                            let cape = self.cape_for(&e.cape);
                            skinview::draw_player(&ui.painter_at(rect), prev, 0.45, 0.12, e.slim, &tx, cape.as_ref());
                        }
                        ui.painter().text(
                            pos2(rect.center().x, rect.max.y - 20.0),
                            Align2::CENTER_CENTER,
                            ellipsize(&e.name, 16),
                            FontId::proportional(15.0),
                            TEXT,
                        );
                        if hov || sel {
                            let pr = Rect::from_min_size(pos2(rect.max.x - 34.0, rect.min.y + 8.0), vec2(26.0, 26.0));
                            let pr_resp = ui.interact(pr, ui.id().with(("skin-edit", &e.id)), Sense::click());
                            ui.painter().rect_filled(pr, CornerRadius::same(8), if pr_resp.hovered() { col_card_hover() } else { Color32::from_black_alpha(110) });
                            ui.painter().text(pr.center(), Align2::CENTER_CENTER, "✏", FontId::proportional(14.0), TEXT);
                            if pr_resp.clicked() {
                                edit = Some(e.id.clone());
                            }
                            if resp.clicked() && !pr_resp.hovered() {
                                select = Some(e.id.clone());
                            }
                        } else if resp.clicked() {
                            select = Some(e.id.clone());
                        }
                    }
                });
            });
            if add {
                self.open_new();
            }
            if let Some(id) = select {
                self.saved.selected = Some(id);
                self.save();
            }
            if let Some(id) = edit {
                self.saved.selected = Some(id.clone());
                self.save();
                self.open_edit(ctx, &id);
            }
        });
    }

    // ---------- edit / add dialog ----------

    pub fn dialog(&mut self, ctx: &Context, account: &auth::AccountSlot) {
        let Some(mut d) = self.draft.take() else { return };
        let signed = account.lock().unwrap().is_some();
        let mut open = true;
        let (mut save, mut cancel, mut delete) = (false, false, false);
        let title = if d.editing.is_some() { "Edit skin" } else { "Adding a skin" };
        let cape_tex = self.cape_for(&d.cape);
        let owned: Vec<(String, String)> = self.capes.iter().map(|c| (c.id.clone(), c.alias.clone())).collect();
        egui::Window::new(title).collapsible(false).resizable(false).anchor(Align2::CENTER_CENTER, [0.0, 0.0]).frame(egui::Frame::window(&ctx.global_style()).inner_margin(egui::Margin::same(22))).open(&mut open).show(ctx, |ui| {
            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = 22.0;
                let (rect, resp) = ui.allocate_exact_size(vec2(200.0, 300.0), Sense::drag());
                gradient_rrect(ui.painter(), rect, 14.0, Color32::from_rgb(34, 48, 66), Color32::from_rgb(15, 20, 27));
                match &d.tex {
                    Some(t) => skinview::draw_player(&ui.painter_at(rect), rect.shrink2(vec2(20.0, 18.0)), d.yaw, PITCH, d.slim, t, cape_tex.as_ref()),
                    None => {
                        ui.painter().text(rect.center(), Align2::CENTER_CENTER, "Choose a texture", FontId::proportional(14.0), MUTED);
                    }
                }
                if resp.dragged() {
                    d.yaw += resp.drag_delta().x * 0.012;
                } else if d.tex.is_some() {
                    d.yaw += ui.input(|i| i.stable_dt).min(0.1) * 0.5;
                    ctx.request_repaint_after(Duration::from_millis(33));
                }
                ui.vertical(|ui| {
                    ui.set_width(340.0);
                    ui.label(RichText::new("Name").strong());
                    ui.add(TextEdit::singleline(&mut d.name).desired_width(f32::INFINITY).hint_text("My skin"));
                    ui.label(RichText::new("Texture").strong());
                    if ui.button("⬆ Replace texture").clicked() {
                        if let Some(p) = rfd::FileDialog::new().add_filter("PNG skin", &["png"]).pick_file() {
                            match std::fs::read(&p) {
                                Ok(b) => match skinview::load_skin(ctx, "draft", &b) {
                                    Ok(t) => {
                                        if d.name.trim().is_empty() {
                                            d.name = p.file_stem().and_then(|s| s.to_str()).unwrap_or("Skin").to_string();
                                        }
                                        d.png = Some(b);
                                        d.tex = Some(t);
                                        d.replaced = true;
                                        d.err = None;
                                    }
                                    Err(e) => d.err = Some(e),
                                },
                                Err(e) => d.err = Some(e.to_string()),
                            }
                        }
                    }
                    if let Some(e) = &d.err {
                        ui.label(RichText::new(e).small().color(DANGER));
                    }
                    ui.label(RichText::new("Arm style").strong());
                    ui.horizontal(|ui| {
                        ui.selectable_value(&mut d.slim, false, "Wide");
                        ui.selectable_value(&mut d.slim, true, "Slim");
                    });
                    ui.label(RichText::new("Cape").strong());
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing = vec2(8.0, 8.0);
                        let (r, resp) = ui.allocate_exact_size(vec2(56.0, 80.0), Sense::click());
                        let sel = d.cape.is_none();
                        gradient_rrect(ui.painter(), r, 10.0, mix(col_card(), col_accent_dim(), if resp.hovered() || sel { 0.28 } else { 0.1 }), mix(col_card(), Color32::BLACK, 0.3));
                        ui.painter().rect_stroke(r, CornerRadius::same(10), Stroke::new(if sel { 2.0 } else { 1.0 }, if sel { col_accent() } else { col_card_hover() }), egui::StrokeKind::Inside);
                        ui.painter().text(r.center(), Align2::CENTER_CENTER, "No\ncape", FontId::proportional(13.0), MUTED);
                        if resp.clicked() {
                            d.cape = None;
                        }
                        for (id, alias) in &owned {
                            let Some(tx) = self.cape_tex.get(id) else { continue };
                            let (r, resp) = ui.allocate_exact_size(vec2(56.0, 80.0), Sense::click());
                            let sel = d.cape.as_deref() == Some(id.as_str());
                            gradient_rrect(ui.painter(), r, 10.0, mix(col_card(), col_accent_dim(), if resp.hovered() || sel { 0.28 } else { 0.1 }), mix(col_card(), Color32::BLACK, 0.3));
                            ui.painter().image(tx.id(), r.shrink(5.0), cape_uv(), Color32::WHITE);
                            ui.painter().rect_stroke(r, CornerRadius::same(10), Stroke::new(if sel { 2.0 } else { 1.0 }, if sel { col_accent() } else { col_card_hover() }), egui::StrokeKind::Inside);
                            if resp.on_hover_text(alias).clicked() {
                                d.cape = Some(id.clone());
                            }
                        }
                    });
                    if !signed {
                        ui.label(RichText::new("Sign in to use your capes.").small().color(MUTED));
                    } else if owned.is_empty() {
                        ui.label(RichText::new("No capes on this account.").small().color(MUTED));
                    }
                    ui.add_space(6.0);
                    ui.horizontal(|ui| {
                        let label = if d.editing.is_some() { "✔ Save" } else { "✔ Add skin" };
                        if ui.add_enabled(d.png.is_some(), Button::new(RichText::new(label).color(col_on_accent())).fill(col_accent())).clicked() {
                            save = true;
                        }
                        if ui.button("✖ Cancel").clicked() {
                            cancel = true;
                        }
                        if d.editing.is_some() && ui.button(RichText::new("🗑 Delete").color(DANGER)).clicked() {
                            delete = true;
                        }
                    });
                });
            });
        });
        if cancel || !open {
            return;
        }
        if delete {
            if let Some(id) = &d.editing {
                let _ = std::fs::remove_file(skin_path(id));
                self.tex.remove(id);
                self.saved.skins.retain(|e| &e.id != id);
                if self.saved.selected.as_ref() == Some(id) {
                    self.saved.selected = self.saved.skins.first().map(|e| e.id.clone());
                }
                self.save();
            }
            return;
        }
        if save {
            let Some(png) = d.png.clone() else {
                self.draft = Some(d);
                return;
            };
            let name = if d.name.trim().is_empty() { "Skin".to_string() } else { d.name.trim().to_string() };
            let _ = std::fs::create_dir_all(dir());
            match d.editing.clone() {
                Some(id) => {
                    if d.replaced {
                        if let Err(e) = std::fs::write(skin_path(&id), &png) {
                            self.msg = Some((false, format!("Could not save skin: {e}")));
                        }
                        self.tex.remove(&id);
                    }
                    if let Some(e) = self.saved.skins.iter_mut().find(|e| e.id == id) {
                        e.name = name;
                        e.slim = d.slim;
                        e.cape = d.cape.clone();
                    }
                    self.saved.selected = Some(id);
                }
                None => {
                    let id = new_id();
                    if let Err(e) = std::fs::write(skin_path(&id), &png) {
                        self.msg = Some((false, format!("Could not save skin: {e}")));
                        return;
                    }
                    self.saved.skins.push(Entry { id: id.clone(), name, slim: d.slim, cape: d.cape.clone() });
                    self.saved.selected = Some(id);
                }
            }
            self.save();
            return;
        }
        self.draft = Some(d);
    }
}
