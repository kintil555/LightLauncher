//! Seed map: a Chunkbase-style biome map of any seed for the matching Minecraft version (cubiomes),
//! with structures, spawn and the player's last position. Zooming in far tilts the camera into a 3D
//! view of the terrain around the centre. Also renders the "last location" thumbnails on instance cards.
use crate::blocks::{self, Surf, Tree, T};
use crate::nbt::{self, WorldInfo};
use crate::seedgen::{self, Gen, Structure};
use crate::store;
use crate::theme::{self, col_accent, col_bg, col_card, col_card_hover, MUTED, TEXT};
use eframe::egui::{
    self, epaint::Mesh, pos2, vec2, Align2, Color32, ColorImage, CornerRadius, FontId, Pos2, Rect, Sense, Shape, Stroke, TextureHandle,
    TextureId, TextureOptions, Ui,
};
use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::{Arc, Condvar, Mutex};
use std::time::Instant;

/// Cells per tile side.
const TILE: i32 = 128;
/// Blocks per cell of the cached zoom levels (cubiomes scales).
const SCALES: [i32; 4] = [4, 16, 64, 256];
/// Pixels per block where the tilted 3D view takes over.
const ZOOM_3D: f32 = 1.6;
const ZOOM_MIN: f32 = 1.0 / 160.0;
const ZOOM_MAX: f32 = 12.0;
/// Side of the 3D terrain patch in 1:4 cells (112 cells = 448 blocks around the centre).
const N3D: i32 = 112;
/// Side of a structure lookup tile in blocks.
const STILE: i32 = 2048;
const SEA: f32 = 63.0;

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
struct World {
    mc: i32,
    seed: i64,
    dim: i32,
}

#[derive(Clone, PartialEq, Eq, Hash)]
enum Job {
    Tile { w: World, scale: i32, tx: i32, tz: i32 },
    Structs { w: World, sx: i32, sz: i32 },
    Terrain { w: World, cx: i32, cz: i32, ver: String },
    Spawn { w: World },
}

enum Done {
    Tile { w: World, scale: i32, tx: i32, tz: i32, ids: Vec<i32> },
    Structs { w: World, sx: i32, sz: i32, list: Vec<(Structure, i32, i32)> },
    Terrain(Terrain),
    Spawn { w: World, pos: (i32, i32) },
}

struct Terrain {
    w: World,
    /// North-west corner in 1:4 cells.
    cx: i32,
    cz: i32,
    /// Heights in blocks; None when the dimension/version has no height model (flat patch).
    h: Option<Vec<f32>>,
    ids: Vec<i32>,
    /// Surface block kind and tint of every cell, for the textured 3D view.
    cells: Vec<blocks::Cell>,
}

impl Terrain {
    /// Bilinear height at block (x, z), None outside the patch.
    fn height_at(&self, x: f64, z: f64) -> Option<f32> {
        let h = self.h.as_ref()?;
        let fx = x / 4.0 - self.cx as f64 - 0.5;
        let fz = z / 4.0 - self.cz as f64 - 0.5;
        if fx < 0.0 || fz < 0.0 || fx >= (N3D - 1) as f64 || fz >= (N3D - 1) as f64 {
            return None;
        }
        let (ix, iz) = (fx as usize, fz as usize);
        let (tx, tz) = ((fx - ix as f64) as f32, (fz - iz as f64) as f32);
        let n = N3D as usize;
        let at = |x: usize, z: usize| h[z * n + x].max(SEA);
        let a = at(ix, iz) * (1.0 - tx) + at(ix + 1, iz) * tx;
        let b = at(ix, iz + 1) * (1.0 - tx) + at(ix + 1, iz + 1) * tx;
        Some(a * (1.0 - tz) + b * tz)
    }
}

// ---------- background workers ----------

struct Pool {
    queue: Mutex<VecDeque<Job>>,
    busy: Mutex<HashSet<Job>>,
    done: Mutex<Vec<Done>>,
    cv: Condvar,
    ctx: Mutex<Option<egui::Context>>,
}

impl Pool {
    fn start() -> Arc<Pool> {
        let pool = Arc::new(Pool {
            queue: Mutex::new(VecDeque::new()),
            busy: Mutex::new(HashSet::new()),
            done: Mutex::new(Vec::new()),
            cv: Condvar::new(),
            ctx: Mutex::new(None),
        });
        let n = std::thread::available_parallelism().map(|n| n.get()).unwrap_or(4).clamp(2, 6) - 1;
        for _ in 0..n {
            let p = pool.clone();
            std::thread::spawn(move || worker(p));
        }
        pool
    }

    /// Replaces the queue with what the current view still needs, nearest first.
    fn set_queue(&self, jobs: Vec<Job>) {
        let busy = self.busy.lock().unwrap().clone();
        let mut q = self.queue.lock().unwrap();
        q.clear();
        q.extend(jobs.into_iter().filter(|j| !busy.contains(j)));
        if !q.is_empty() {
            self.cv.notify_all();
        }
    }
}

fn worker(pool: Arc<Pool>) {
    let mut gens: HashMap<World, Gen> = HashMap::new();
    loop {
        let job = {
            let mut q = pool.queue.lock().unwrap();
            loop {
                if let Some(j) = q.pop_front() {
                    break j;
                }
                q = pool.cv.wait(q).unwrap();
            }
        };
        pool.busy.lock().unwrap().insert(job.clone());
        let w = match &job {
            Job::Tile { w, .. } | Job::Structs { w, .. } | Job::Terrain { w, .. } | Job::Spawn { w } => *w,
        };
        if !gens.contains_key(&w) {
            if gens.len() >= 4 {
                gens.clear();
            }
            match Gen::new(w.mc, w.seed, w.dim) {
                Some(g) => {
                    gens.insert(w, g);
                }
                None => {
                    pool.busy.lock().unwrap().remove(&job);
                    continue;
                }
            }
        }
        let g = &gens[&w];
        // a panic inside the generator must not kill the worker or leave the job marked busy forever
        let out = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| match &job {
            &Job::Tile { w, scale, tx, tz } => g.biomes(scale, tx * TILE, tz * TILE, TILE, TILE).map(|ids| Done::Tile { w, scale, tx, tz, ids }),
            &Job::Structs { w, sx, sz } => {
                let (x0, z0) = (sx * STILE, sz * STILE);
                let mut list = Vec::new();
                for s in Structure::ALL.iter().filter(|s| s.dim() == w.dim) {
                    for (x, z) in g.structures(*s, x0, z0, x0 + STILE - 1, z0 + STILE - 1) {
                        list.push((*s, x, z));
                    }
                }
                Some(Done::Structs { w, sx, sz, list })
            }
            Job::Terrain { w, cx, cz, ver } => {
                let (w, cx, cz) = (*w, *cx, *cz);
                let ids = g.biomes(4, cx, cz, N3D, N3D).unwrap_or_else(|| vec![0; (N3D * N3D) as usize]);
                let real = if w.dim == seedgen::OVERWORLD && seedgen::has_heights(w.mc) { real_heights(ver, w.seed, cx, cz) } else { None };
                let h = real.or_else(|| if w.dim == seedgen::NETHER { None } else { g.heights(cx, cz, N3D, N3D) });
                let mut known: HashMap<i32, blocks::Cell> = HashMap::new();
                let cells = ids.iter().map(|&id| *known.entry(id).or_insert_with(|| blocks::classify(&seedgen::biome_name(w.mc, id), w.dim))).collect();
                Some(Done::Terrain(Terrain { w, cx, cz, h, ids, cells }))
            }
            &Job::Spawn { w } => Some(Done::Spawn { w, pos: if w.dim == seedgen::OVERWORLD { g.spawn() } else { (0, 0) } }),
        }))
        .unwrap_or(None);
        if let Some(o) = out {
            pool.done.lock().unwrap().push(o);
        }
        pool.busy.lock().unwrap().remove(&job);
        if let Some(c) = pool.ctx.lock().unwrap().as_ref() {
            c.request_repaint();
        }
    }
}

// ---------- real world generation ----------

/// Client jar of `version` ("" = newest release): the launcher's own copy, else downloaded once into `cache/`.
fn jar_for(version: &str) -> Result<std::path::PathBuf, String> {
    if version.is_empty() {
        return blocks::latest_jar();
    }
    let own = store::jar_path(version);
    if own.is_file() {
        return Ok(own);
    }
    let dir = store::root().join("cache");
    let jar = dir.join(format!("client-{version}.jar"));
    if jar.is_file() {
        return Ok(jar);
    }
    let entry = crate::mojang::fetch_manifest()?.into_iter().find(|e| e.id == version).ok_or("version not in manifest")?;
    blocks::download_jar(&entry, &jar)?;
    Ok(jar)
}

/// Surface heights from the version's own density functions; None when anything is missing (cubiomes is used).
fn real_heights(version: &str, seed: i64, cx: i32, cz: i32) -> Option<Vec<f32>> {
    let jar = jar_for(version).ok()?;
    let wg = crate::worldgen::for_jar(&jar, seed).ok()?;
    Some(wg.heights(cx, cz, N3D as usize, N3D as usize))
}

// ---------- helpers ----------

fn biome_color(id: i32) -> Color32 {
    let [r, g, b] = seedgen::biome_rgb(id);
    Color32::from_rgb(r, g, b)
}

fn tile_image(ids: &[i32], side: usize) -> ColorImage {
    let mut rgb = Vec::with_capacity(ids.len() * 3);
    for &id in ids {
        rgb.extend_from_slice(&seedgen::biome_rgb(id));
    }
    ColorImage::from_rgb([side, side], &rgb)
}

fn shade(c: Color32, k: f32) -> Color32 {
    let f = |v: u8| (v as f32 * k).clamp(0.0, 255.0) as u8;
    Color32::from_rgb(f(c.r()), f(c.g()), f(c.b()))
}

fn dim_label(d: i32) -> &'static str {
    match d {
        seedgen::NETHER => "Nether",
        seedgen::END => "End",
        _ => "Overworld",
    }
}

/// Camera for the current frame: maps world blocks to screen points.
#[derive(Clone, Copy)]
struct Cam {
    c: Pos2,
    cx: f64,
    cz: f64,
    zoom: f32,
    /// Plane height the map tiles lie on (terrain height at the centre).
    h0: f32,
    sy: f32,
    cy: f32,
    sp: f32,
    cp: f32,
    tilt: f32,
    dist: f32,
}

impl Cam {
    fn new(rect: Rect, cx: f64, cz: f64, zoom: f32, yaw: f32, tilt: f32, h0: f32) -> Cam {
        let pitch = (90.0 - 40.0 * tilt).to_radians();
        Cam {
            c: rect.center() + vec2(0.0, rect.height() * 0.12 * tilt),
            cx,
            cz,
            zoom,
            h0,
            sy: yaw.sin(),
            cy: yaw.cos(),
            sp: pitch.sin(),
            cp: pitch.cos(),
            tilt,
            dist: rect.height().max(200.0) * 1.4 / zoom,
        }
    }

    /// Screen position and depth (larger = closer to the camera) of a world point.
    fn proj(&self, x: f64, h: f32, z: f64) -> (Pos2, f32) {
        let dx = (x - self.cx) as f32;
        let dz = (z - self.cz) as f32;
        let dy = h - self.h0;
        let rx = dx * self.cy - dz * self.sy;
        let rz = dx * self.sy + dz * self.cy;
        let sy = rz * self.sp - dy * self.cp;
        let depth = rz * self.cp + dy * self.sp;
        let f = 1.0 / (1.0 - self.tilt * depth / self.dist).max(0.25);
        (self.c + vec2(rx, sy) * self.zoom * f, depth)
    }

    /// Block coordinates under a screen point on the map plane (exact when flat, approximate when tilted).
    fn unproj(&self, p: Pos2) -> (f64, f64) {
        let d = (p - self.c) / self.zoom;
        let rx = d.x;
        let rz = d.y / self.sp.max(0.2);
        let dx = rx * self.cy + rz * self.sy;
        let dz = -rx * self.sy + rz * self.cy;
        (self.cx + dx as f64, self.cz + dz as f64)
    }

    fn flat(&self) -> bool {
        self.tilt < 0.001 && self.sy.abs() < 1e-4 && self.cy > 0.0
    }
}

/// Draws a textured map quad lying on the plane, subdivided when tilted so perspective looks right.
fn plane_quad(mesh: &mut Mesh, cam: &Cam, x0: f64, z0: f64, x1: f64, z1: f64, uv: Rect, tint: Color32) {
    let n = if cam.flat() { 1 } else { 4 };
    let base = mesh.vertices.len() as u32;
    for j in 0..=n {
        for i in 0..=n {
            let (fx, fz) = (i as f64 / n as f64, j as f64 / n as f64);
            let (p, _) = cam.proj(x0 + (x1 - x0) * fx, cam.h0, z0 + (z1 - z0) * fz);
            let t = pos2(uv.min.x + uv.width() * fx as f32, uv.min.y + uv.height() * fz as f32);
            mesh.vertices.push(egui::epaint::Vertex { pos: p, uv: t, color: tint });
        }
    }
    let row = n + 1;
    for j in 0..n {
        for i in 0..n {
            let a = base + (j * row + i) as u32;
            mesh.add_triangle(a, a + 1, a + row as u32 + 1);
            mesh.add_triangle(a, a + row as u32 + 1, a + row as u32);
        }
    }
}

struct Tile {
    tex: TextureHandle,
    ids: Vec<i32>,
    used: u64,
}

type TileKey = (World, i32, i32, i32);

// ---------- seed map page ----------

pub struct SeedMap {
    pub seed_text: String,
    /// Minecraft version id the map follows ("" = newest supported).
    pub version: String,
    dim: i32,
    cx: f64,
    cz: f64,
    zoom: f32,
    yaw: f32,
    show_structs: bool,
    /// Player position and dimension of the loaded world.
    marker: Option<([f64; 3], i32)>,
    source: String,
    pool: Arc<Pool>,
    tiles: HashMap<TileKey, Tile>,
    structs: HashMap<(World, i32, i32), Vec<(Structure, i32, i32)>>,
    terrain: Option<Terrain>,
    atlas: blocks::Atlas,
    spawn: HashMap<World, (i32, i32)>,
    frame: u64,
    goto_x: String,
    goto_z: String,
    pick_inst: Option<String>,
    worlds: Vec<WorldInfo>,
    /// Show the embedded WKD World Explorer instead of the native map.
    wkd_on: bool,
    wkd_url: String,
}

impl Default for SeedMap {
    fn default() -> Self {
        SeedMap {
            seed_text: String::new(),
            version: String::new(),
            dim: seedgen::OVERWORLD,
            cx: 0.0,
            cz: 0.0,
            zoom: 0.25,
            yaw: 0.0,
            show_structs: true,
            marker: None,
            source: String::new(),
            pool: Pool::start(),
            tiles: HashMap::new(),
            structs: HashMap::new(),
            terrain: None,
            atlas: Default::default(),
            spawn: HashMap::new(),
            frame: 0,
            goto_x: String::new(),
            goto_z: String::new(),
            pick_inst: None,
            worlds: Vec::new(),
            wkd_on: false,
            wkd_url: String::new(),
        }
    }
}

impl SeedMap {
    fn world(&self) -> World {
        let mc = if self.version.is_empty() { seedgen::newest() } else { seedgen::mc_for(&self.version) };
        World { mc, seed: seedgen::seed_from_text(&self.seed_text), dim: self.dim }
    }

    /// Opens a world save: its seed, the version that saved it (or the instance's), and the player's position.
    pub fn open_world(&mut self, w: &WorldInfo, instance_version: &str) {
        if let Some(seed) = w.seed {
            self.seed_text = seed.to_string();
        }
        self.version = w.version.clone().unwrap_or_else(|| instance_version.to_string());
        self.marker = w.player;
        self.source = w.name.clone();
        match w.player {
            Some((p, d)) => {
                self.dim = d;
                self.cx = p[0];
                self.cz = p[2];
                self.zoom = 0.5;
            }
            None => {
                self.dim = seedgen::OVERWORLD;
                self.cx = 0.0;
                self.cz = 0.0;
            }
        }
    }

    fn apply_done(&mut self, ctx: &egui::Context) {
        let done: Vec<Done> = std::mem::take(&mut *self.pool.done.lock().unwrap());
        for d in done {
            match d {
                Done::Tile { w, scale, tx, tz, ids } => {
                    let tex = ctx.load_texture(format!("seedtile-{}-{}-{scale}-{tx}-{tz}", w.seed, w.dim), tile_image(&ids, TILE as usize), TextureOptions::NEAREST);
                    self.tiles.insert((w, scale, tx, tz), Tile { tex, ids, used: self.frame });
                }
                Done::Structs { w, sx, sz, list } => {
                    self.structs.insert((w, sx, sz), list);
                }
                Done::Terrain(t) => {
                    if t.w == self.world() {
                        self.terrain = Some(t);
                    }
                }
                Done::Spawn { w, pos } => {
                    self.spawn.insert(w, pos);
                }
            }
        }
        // keep texture memory bounded
        if self.tiles.len() > 600 {
            let mut v: Vec<(TileKey, u64)> = self.tiles.iter().map(|(k, t)| (*k, t.used)).collect();
            v.sort_by_key(|(_, u)| *u);
            for (k, _) in v.into_iter().take(200) {
                self.tiles.remove(&k);
            }
        }
        if self.structs.len() > 400 {
            self.structs.clear();
        }
    }

    pub fn ui(&mut self, ui: &mut Ui, ctx: &egui::Context, instances: &[store::Instance], versions: &[String]) {
        *self.pool.ctx.lock().unwrap() = Some(ctx.clone());
        self.frame += 1;
        self.apply_done(ctx);
        self.controls(ui, instances, versions);
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            if crate::player::inline_supported() {
                if ui.checkbox(&mut self.wkd_on, "WKD 3D viewer (accurate worldgen)").changed() && !self.wkd_on && crate::player::inline_active().as_deref() == Some("wkd") {
                    crate::player::inline_stop();
                }
            } else if ui.button("Open in WKD").clicked() {
                store::open_url(&self.wkd_link());
            }
            ui.hyperlink_to("Powered by wkd.gg", Self::WKD_HOME);
        });
        ui.add_space(6.0);
        let h = (ui.available_height() - 96.0).max(260.0);
        let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), h), Sense::click_and_drag());
        if self.wkd_on && crate::player::inline_supported() {
            self.wkd(ui, rect);
        } else {
            self.map(ui, ctx, rect, &resp);
        }
    }

    const WKD_HOME: &'static str = "https://wkd.gg/minecraft/world-explorer/";

    /// World Explorer link for the current seed, version and centre.
    fn wkd_link(&self) -> String {
        let mut u = format!("{}?seed={}&x={}&z={}", Self::WKD_HOME, seedgen::seed_from_text(&self.seed_text), self.cx.round() as i64, self.cz.round() as i64);
        if !self.version.is_empty() {
            u.push_str(&format!("&version={}", self.version));
        }
        u
    }

    /// Embedded wkd.gg World Explorer (WebView2 child that follows `rect`).
    fn wkd(&mut self, ui: &mut Ui, rect: Rect) {
        let url = self.wkd_link();
        if self.wkd_url != url || crate::player::inline_active().as_deref() != Some("wkd") {
            crate::player::inline_stop();
            crate::player::inline_play("wkd", None, &url);
            self.wkd_url = url;
        }
        ui.painter().rect_filled(rect, CornerRadius::same(8), col_card());
        ui.painter().text(rect.center(), Align2::CENTER_CENTER, "Loading WKD World Explorer…", FontId::proportional(14.0), MUTED);
        crate::player::inline_place("wkd", rect);
    }

    fn controls(&mut self, ui: &mut Ui, instances: &[store::Instance], versions: &[String]) {
        ui.horizontal(|ui| {
            ui.heading("Seed Map");
            if !self.source.is_empty() {
                ui.label(RichTextExt::muted(format!("  •  {}", self.source)));
            }
        });
        ui.add_space(8.0);
        let mut load: Option<usize> = None;
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = vec2(10.0, 8.0);
            ui.label("Seed");
            if ui.add(egui::TextEdit::singleline(&mut self.seed_text).hint_text("number or text").desired_width(190.0)).changed() {
                self.source.clear();
                self.marker = None;
            }
            let shown = if self.version.is_empty() { "Latest".to_string() } else { self.version.clone() };
            egui::ComboBox::from_id_salt("seedmap_version").selected_text(shown).height(320.0).show_ui(ui, |ui| {
                ui.selectable_value(&mut self.version, String::new(), "Latest");
                for v in versions {
                    ui.selectable_value(&mut self.version, v.clone(), v.as_str());
                }
            });
            for d in [seedgen::OVERWORLD, seedgen::NETHER, seedgen::END] {
                if ui.selectable_label(self.dim == d, dim_label(d)).clicked() {
                    self.dim = d;
                }
            }
            ui.separator();
            let inst_name = self
                .pick_inst
                .as_ref()
                .and_then(|id| instances.iter().find(|i| &i.id == id))
                .map(|i| i.name.clone())
                .unwrap_or_else(|| "From instance…".into());
            let mut picked = None;
            egui::ComboBox::from_id_salt("seedmap_inst").selected_text(inst_name).show_ui(ui, |ui| {
                for i in instances {
                    if ui.selectable_label(self.pick_inst.as_deref() == Some(i.id.as_str()), i.name.as_str()).clicked() {
                        picked = Some(i.id.clone());
                    }
                }
            });
            if let Some(id) = picked {
                self.worlds = nbt::instance_worlds(&store::instance_dir(&id));
                self.pick_inst = Some(id);
            }
            if self.pick_inst.is_some() {
                egui::ComboBox::from_id_salt("seedmap_world").selected_text(if self.worlds.is_empty() { "No worlds" } else { "World…" }).show_ui(ui, |ui| {
                    for (i, w) in self.worlds.iter().enumerate() {
                        let ver = w.version.clone().unwrap_or_default();
                        if ui.selectable_label(false, format!("{}  {}", w.name, ver)).clicked() {
                            load = Some(i);
                        }
                    }
                });
            }
            ui.separator();
            ui.checkbox(&mut self.show_structs, "Structures");
        });
        if let Some(i) = load {
            let w = self.worlds[i].clone();
            let iv = self.pick_inst.as_ref().and_then(|id| instances.iter().find(|x| &x.id == id)).map(|x| x.version.clone()).unwrap_or_default();
            self.open_world(&w, &iv);
        }
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing = vec2(8.0, 6.0);
            ui.label("X");
            ui.add(egui::TextEdit::singleline(&mut self.goto_x).desired_width(80.0));
            ui.label("Z");
            ui.add(egui::TextEdit::singleline(&mut self.goto_z).desired_width(80.0));
            if theme::button(ui, "Go", theme::BtnKind::Soft, true, vec2(0.0, 26.0), 13.0).clicked() {
                if let (Ok(x), Ok(z)) = (self.goto_x.trim().parse::<f64>(), self.goto_z.trim().parse::<f64>()) {
                    self.cx = x;
                    self.cz = z;
                }
            }
            if theme::button(ui, "Spawn", theme::BtnKind::Soft, true, vec2(0.0, 26.0), 13.0).clicked() {
                let w = self.world();
                let (x, z) = self.spawn.get(&World { dim: seedgen::OVERWORLD, ..w }).copied().unwrap_or((0, 0));
                self.dim = seedgen::OVERWORLD;
                self.cx = x as f64;
                self.cz = z as f64;
            }
            if let Some((p, d)) = self.marker {
                if theme::button(ui, "Player", theme::BtnKind::Soft, true, vec2(0.0, 26.0), 13.0).clicked() {
                    self.dim = d;
                    self.cx = p[0];
                    self.cz = p[2];
                }
            }
            ui.label(RichTextExt::muted(format!(
                "  {}  •  scroll to zoom, drag to move{}",
                dim_label(self.dim),
                if self.zoom >= ZOOM_3D { ", right-drag to rotate" } else { ", zoom in for 3D" }
            )));
        });
    }

    fn map(&mut self, ui: &mut Ui, ctx: &egui::Context, rect: Rect, resp: &egui::Response) {
        let w = self.world();
        // ----- input -----
        let tilt_target = if self.zoom >= ZOOM_3D { 1.0 } else { 0.0 };
        let tilt = ctx.animate_value_with_time(resp.id.with("tilt"), tilt_target, 0.45);
        if tilt_target == 0.0 {
            self.yaw *= 0.8;
            if self.yaw.abs() < 0.002 {
                self.yaw = 0.0;
            } else {
                ctx.request_repaint();
            }
        }
        let h0_target = self.terrain.as_ref().filter(|t| t.w == w).and_then(|t| t.height_at(self.cx, self.cz)).unwrap_or(SEA);
        let h0 = ctx.animate_value_with_time(resp.id.with("h0"), h0_target, 0.3);
        let cam = Cam::new(rect, self.cx, self.cz, self.zoom, self.yaw, tilt, h0);
        if resp.dragged_by(egui::PointerButton::Secondary) && tilt > 0.5 {
            self.yaw += resp.drag_delta().x * 0.008;
        } else if resp.dragged() {
            let d = resp.drag_delta() / self.zoom;
            let dz = d.y / cam.sp.max(0.3);
            self.cx -= (d.x * cam.cy + dz * cam.sy) as f64;
            self.cz -= (-d.x * cam.sy + dz * cam.cy) as f64;
        }
        if resp.hovered() {
            let (scroll, pinch) = ui.input(|i| (i.smooth_scroll_delta().y, i.zoom_delta()));
            let f = (scroll * 0.0025).exp() * pinch;
            if (f - 1.0).abs() > 1e-4 {
                let old = self.zoom;
                self.zoom = (self.zoom * f).clamp(ZOOM_MIN, ZOOM_MAX);
                // keep the point under the cursor fixed while the map is flat
                if let (Some(p), true) = (resp.hover_pos(), tilt < 0.05) {
                    let (bx, bz) = cam.unproj(p);
                    let k = (old / self.zoom) as f64;
                    self.cx = bx + (self.cx - bx) * k;
                    self.cz = bz + (self.cz - bz) * k;
                }
            }
        }
        if resp.double_clicked() {
            self.zoom = (self.zoom * 2.0).min(ZOOM_MAX);
        }
        let cam = Cam::new(rect, self.cx, self.cz, self.zoom, self.yaw, tilt, h0);

        // ----- background -----
        let p = ui.painter().with_clip_rect(rect);
        let rr = CornerRadius::same(14);
        p.rect_filled(rect, rr, col_bg());

        // ----- visible area & jobs -----
        let corners = [rect.left_top(), rect.right_top(), rect.right_bottom(), rect.left_bottom()];
        let pts: Vec<(f64, f64)> = corners.iter().map(|c| cam.unproj(*c)).collect();
        let grow = 1.0 + 1.2 * tilt as f64;
        let (mut x0, mut x1, mut z0, mut z1) = (f64::MAX, f64::MIN, f64::MAX, f64::MIN);
        for (x, z) in &pts {
            let (x, z) = (self.cx + (x - self.cx) * grow, self.cz + (z - self.cz) * grow);
            x0 = x0.min(x);
            x1 = x1.max(x);
            z0 = z0.min(z);
            z1 = z1.max(z);
        }
        let bpp = 1.0 / self.zoom;
        let mut si = SCALES.iter().position(|s| *s as f32 >= bpp * 0.75).unwrap_or(SCALES.len() - 1);
        let tiles_for = |s: i32| {
            let span = (s * TILE) as f64;
            ((x0 / span).floor() as i32, (x1 / span).floor() as i32, (z0 / span).floor() as i32, (z1 / span).floor() as i32)
        };
        while si + 1 < SCALES.len() {
            let (a, b, c, d) = tiles_for(SCALES[si]);
            if ((b - a + 1) * (d - c + 1)) as usize <= 140 {
                break;
            }
            si += 1;
        }
        let scale = SCALES[si];
        let (tx0, tx1, tz0, tz1) = tiles_for(scale);
        let mut jobs: Vec<(f64, Job)> = Vec::new();
        let span = (scale * TILE) as f64;
        let mut mesh_by_tex: HashMap<TextureId, Mesh> = HashMap::new();
        let dim_tint = Color32::from_gray((255.0 * (1.0 - 0.25 * tilt)) as u8);
        for tz in tz0..=tz1 {
            for tx in tx0..=tx1 {
                let (bx0, bz0) = (tx as f64 * span, tz as f64 * span);
                let key = (w, scale, tx, tz);
                let found = if let Some(t) = self.tiles.get_mut(&key) {
                    t.used = self.frame;
                    Some((t.tex.id(), Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0))))
                } else {
                    let d = (bx0 + span / 2.0 - self.cx).hypot(bz0 + span / 2.0 - self.cz);
                    jobs.push((d, Job::Tile { w, scale, tx, tz }));
                    // coarser tile as a placeholder
                    SCALES[si + 1..].iter().find_map(|&s2| {
                        let k = s2 / scale;
                        let t = self.tiles.get(&(w, s2, tx.div_euclid(k), tz.div_euclid(k)))?;
                        let (ox, oz) = (tx.rem_euclid(k) as f32 / k as f32, tz.rem_euclid(k) as f32 / k as f32);
                        Some((t.tex.id(), Rect::from_min_size(pos2(ox, oz), vec2(1.0 / k as f32, 1.0 / k as f32))))
                    })
                };
                if let Some((tex, uv)) = found {
                    let m = mesh_by_tex.entry(tex).or_insert_with(|| Mesh::with_texture(tex));
                    plane_quad(m, &cam, bx0, bz0, bx0 + span, bz0 + span, uv, dim_tint);
                }
            }
        }
        for (_, m) in mesh_by_tex {
            p.add(Shape::mesh(m));
        }

        // ----- 3D terrain around the centre -----
        if tilt_target > 0.0 || tilt > 0.0 {
            let want = ((self.cx / 4.0).floor() as i32 - N3D / 2, (self.cz / 4.0).floor() as i32 - N3D / 2);
            let ok = self.terrain.as_ref().map(|t| t.w == w && (t.cx - want.0).abs() < 12 && (t.cz - want.1).abs() < 12).unwrap_or(false);
            if !ok && tilt_target > 0.0 {
                let snap = |v: i32| v.div_euclid(8) * 8;
                jobs.push((-1.0, Job::Terrain { w, cx: snap(want.0), cz: snap(want.1), ver: self.version.clone() }));
            }
            if tilt > 0.01 {
                if let Some(t) = self.terrain.as_ref().filter(|t| t.w == w) {
                    match self.atlas.tex(ctx) {
                        Some(tex) => {
                            for m in block_mesh(t, &cam, tilt, tex, rect) {
                                p.add(Shape::mesh(m));
                            }
                        }
                        None => {
                            p.add(Shape::mesh(terrain_mesh(t, &cam, tilt)));
                        }
                    }
                }
            }
        }

        // ----- structures, spawn, player -----
        if !self.spawn.contains_key(&World { dim: seedgen::OVERWORLD, ..w }) {
            jobs.push((-2.0, Job::Spawn { w: World { dim: seedgen::OVERWORLD, ..w } }));
        }
        let height_at = |x: f64, z: f64| -> f32 {
            if tilt <= 0.0 {
                return h0;
            }
            self.terrain.as_ref().filter(|t| t.w == w).and_then(|t| t.height_at(x, z)).map(|h| h0 + (h - h0) * tilt).unwrap_or(h0)
        };
        let hover = resp.hover_pos();
        let mut tip: Option<(Pos2, String)> = None;
        if self.show_structs && bpp <= 24.0 {
            let (sx0, sx1) = ((x0 / STILE as f64).floor() as i32, (x1 / STILE as f64).floor() as i32);
            let (sz0, sz1) = ((z0 / STILE as f64).floor() as i32, (z1 / STILE as f64).floor() as i32);
            if ((sx1 - sx0 + 1) * (sz1 - sz0 + 1)) <= 64 {
                for sz in sz0..=sz1 {
                    for sx in sx0..=sx1 {
                        match self.structs.get(&(w, sx, sz)) {
                            Some(list) => {
                                for (s, x, z) in list {
                                    let (sp, _) = cam.proj(*x as f64, height_at(*x as f64, *z as f64), *z as f64);
                                    if !rect.expand(12.0).contains(sp) {
                                        continue;
                                    }
                                    let [r, g, b] = s.color();
                                    let col = Color32::from_rgb(r, g, b);
                                    p.circle_filled(sp, 10.0, Color32::from_black_alpha(170));
                                    p.circle_stroke(sp, 10.0, Stroke::new(1.5, col));
                                    p.text(sp, Align2::CENTER_CENTER, s.glyph(), FontId::proportional(11.0), col);
                                    if hover.map(|h| h.distance(sp) < 11.0).unwrap_or(false) {
                                        tip = Some((sp, format!("{}  ({x}, {z})", s.label())));
                                    }
                                }
                            }
                            None => {
                                let d = ((sx as f64 + 0.5) * STILE as f64 - self.cx).hypot((sz as f64 + 0.5) * STILE as f64 - self.cz);
                                jobs.push((d * 0.5, Job::Structs { w, sx, sz }));
                            }
                        }
                    }
                }
            }
        }
        if w.dim == seedgen::OVERWORLD {
            if let Some(&(x, z)) = self.spawn.get(&w) {
                let (sp, _) = cam.proj(x as f64, height_at(x as f64, z as f64), z as f64);
                p.circle_filled(sp, 9.0, Color32::from_rgb(255, 214, 102));
                p.text(sp, Align2::CENTER_CENTER, "★", FontId::proportional(12.0), Color32::BLACK);
                if hover.map(|h| h.distance(sp) < 10.0).unwrap_or(false) {
                    tip = Some((sp, format!("World spawn  ({x}, {z})")));
                }
            }
        }
        if let Some((pp, d)) = self.marker.filter(|(_, d)| *d == w.dim) {
            let _ = d;
            let hy = if tilt > 0.0 { h0 + (pp[1] as f32 - h0) * tilt } else { h0 };
            let (sp, _) = cam.proj(pp[0], hy, pp[2]);
            player_marker(&p, sp, col_accent());
            if hover.map(|h| h.distance(sp) < 12.0).unwrap_or(false) {
                tip = Some((sp, format!("Last position  ({:.0}, {:.0}, {:.0})", pp[0], pp[1], pp[2])));
            }
        }

        // ----- overlays -----
        p.rect_stroke(rect, rr, Stroke::new(1.0, col_card_hover()), egui::StrokeKind::Inside);
        let mut info = format!("Seed {}  •  {}  •  {}", w.seed, if self.version.is_empty() { "Latest" } else { &self.version }, dim_label(w.dim));
        if let (Some(hp), true) = (hover, tilt < 0.05) {
            let (bx, bz) = cam.unproj(hp);
            info.push_str(&format!("  •  X {:.0}  Z {:.0}", bx, bz));
            let (tx, tz) = ((bx / span).floor() as i32, (bz / span).floor() as i32);
            if let Some(t) = self.tiles.get(&(w, scale, tx, tz)) {
                let ix = ((bx - tx as f64 * span) / scale as f64) as usize;
                let iz = ((bz - tz as f64 * span) / scale as f64) as usize;
                if let Some(id) = t.ids.get(iz.min(TILE as usize - 1) * TILE as usize + ix.min(TILE as usize - 1)) {
                    info.push_str(&format!("  •  {}", seedgen::biome_name(w.mc, *id)));
                }
            }
        }
        let g = p.layout_no_wrap(info, FontId::proportional(12.5), TEXT);
        let bar = Rect::from_min_size(rect.left_bottom() + vec2(12.0, -12.0 - g.size().y - 12.0), g.size() + vec2(20.0, 12.0));
        p.rect_filled(bar, CornerRadius::same(8), Color32::from_black_alpha(170));
        p.galley(bar.min + vec2(10.0, 6.0), g, TEXT);
        if tilt > 0.02 {
            let t = p.layout_no_wrap("3D".into(), FontId::proportional(12.0), Color32::WHITE);
            let r = Rect::from_min_size(rect.right_top() + vec2(-12.0 - t.size().x - 16.0, 12.0), t.size() + vec2(16.0, 8.0));
            p.rect_filled(r, CornerRadius::same(6), col_accent().gamma_multiply(0.85 * tilt));
            p.galley(r.min + vec2(8.0, 4.0), t, Color32::WHITE);
            if let Some(msg) = self.atlas.status() {
                let g = p.layout_no_wrap(msg, FontId::proportional(11.5), MUTED);
                p.galley(pos2(rect.right() - 12.0 - g.size().x, r.max.y + 6.0), g, MUTED);
            }
        }
        if let Some((at, text)) = tip {
            let g = p.layout_no_wrap(text, FontId::proportional(12.5), TEXT);
            let r = Rect::from_min_size(at + vec2(14.0, -g.size().y - 18.0), g.size() + vec2(16.0, 10.0));
            p.rect_filled(r, CornerRadius::same(6), col_card());
            p.rect_stroke(r, CornerRadius::same(6), Stroke::new(1.0, col_card_hover()), egui::StrokeKind::Inside);
            p.galley(r.min + vec2(8.0, 5.0), g, TEXT);
        }
        if resp.hovered() {
            ctx.set_cursor_icon(if resp.dragged() { egui::CursorIcon::Grabbing } else { egui::CursorIcon::Grab });
        }

        jobs.sort_by(|a, b| a.0.total_cmp(&b.0));
        let pending = !jobs.is_empty();
        self.pool.set_queue(jobs.into_iter().map(|(_, j)| j).collect());
        if pending {
            ctx.request_repaint_after(std::time::Duration::from_millis(120));
        }
    }
}

fn player_marker(p: &egui::Painter, at: Pos2, col: Color32) {
    for i in 1..=4 {
        p.circle_filled(at, 8.0 + i as f32 * 3.0, col.gamma_multiply(0.08));
    }
    p.circle_filled(at, 8.0, Color32::WHITE);
    p.circle_filled(at, 5.5, col);
}

/// Shaded, perspective-projected height mesh of the patch; quads sorted far-to-near (painter's algorithm)
/// and faded out towards the edges so it blends into the flat map.
fn terrain_mesh(t: &Terrain, cam: &Cam, tilt: f32) -> Mesh {
    let n = N3D as usize;
    let flat = vec![SEA; n * n];
    let hs = t.h.as_ref().unwrap_or(&flat);
    let ht = |x: usize, z: usize| -> f32 {
        let h = hs[z * n + x].max(SEA - 1.0);
        cam.h0 + (h - cam.h0) * tilt
    };
    let light = {
        let l = [-0.45f32, 0.8, -0.4];
        let m = (l[0] * l[0] + l[1] * l[1] + l[2] * l[2]).sqrt();
        [l[0] / m, l[1] / m, l[2] / m]
    };
    let half = (n as f32 - 1.0) / 2.0;
    let mut quads: Vec<(f32, [Pos2; 4], Color32)> = Vec::with_capacity((n - 1) * (n - 1));
    for z in 0..n - 1 {
        for x in 0..n - 1 {
            let corner = |dx: usize, dz: usize| {
                let (xx, zz) = (x + dx, z + dz);
                let bx = (t.cx + xx as i32) as f64 * 4.0 + 2.0;
                let bz = (t.cz + zz as i32) as f64 * 4.0 + 2.0;
                cam.proj(bx, ht(xx, zz), bz)
            };
            let (a, da) = corner(0, 0);
            let (b, db) = corner(1, 0);
            let (c, dc) = corner(1, 1);
            let (d, dd) = corner(0, 1);
            let gx = (ht(x + 1, z) - ht(x, z) + ht(x + 1, z + 1) - ht(x, z + 1)) / 8.0;
            let gz = (ht(x, z + 1) - ht(x, z) + ht(x + 1, z + 1) - ht(x + 1, z)) / 8.0;
            let nm = (gx * gx + 1.0 + gz * gz).sqrt();
            let dot = (-gx * light[0] + light[1] - gz * light[2]) / nm;
            let mut col = biome_color(t.ids[z * n + x]);
            let raw = hs[z * n + x];
            if raw < SEA - 1.0 && t.h.is_some() {
                // under water: deeper is darker blue
                col = mix(col, Color32::from_rgb(30, 70, 160), ((SEA - raw) / 40.0).clamp(0.2, 0.8));
            }
            let lit = shade(col, 0.45 + 0.75 * dot.max(0.0));
            // edge fade
            let (fx, fz) = ((x as f32 - half).abs() / half, (z as f32 - half).abs() / half);
            let e = fx.max(fz);
            let alpha = (1.0 - ((e - 0.72) / 0.28).clamp(0.0, 1.0)) * tilt.min(1.0);
            if alpha <= 0.01 {
                continue;
            }
            let col = Color32::from_rgba_unmultiplied(lit.r(), lit.g(), lit.b(), (alpha * 255.0) as u8);
            quads.push(((da + db + dc + dd) / 4.0, [a, b, c, d], col));
        }
    }
    quads.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut m = Mesh::default();
    for (_, q, col) in quads {
        let i = m.vertices.len() as u32;
        for p in q {
            m.colored_vertex(p, col);
        }
        m.add_triangle(i, i + 1, i + 2);
        m.add_triangle(i, i + 2, i + 3);
    }
    m
}

// ---------- textured block terrain (3D view) ----------

struct Col {
    top: i32,
    water: bool,
    raw: f32,
    surf: Surf,
    rgb: [u8; 3],
    tree: Tree,
    dens: f32,
}

impl Terrain {
    /// Surface column at block (bx, bz): terrain height (bilinear, whole blocks), surface kind and tint.
    /// None outside the patch or over the void.
    fn column(&self, bx: f64, bz: f64) -> Option<Col> {
        let n = N3D as usize;
        let (ix, iz) = ((bx / 4.0).floor() as i32 - self.cx, (bz / 4.0).floor() as i32 - self.cz);
        if ix < 0 || iz < 0 || ix >= N3D || iz >= N3D {
            return None;
        }
        let cell = *self.cells.get(iz as usize * n + ix as usize)?;
        if cell.s == Surf::Void {
            return None;
        }
        let dim = self.w.dim;
        let raw = match &self.h {
            Some(h) => {
                let fx = (bx / 4.0 - self.cx as f64 - 0.5).clamp(0.0, (N3D - 2) as f64);
                let fz = (bz / 4.0 - self.cz as f64 - 0.5).clamp(0.0, (N3D - 2) as f64);
                let (x0, z0) = (fx as usize, fz as usize);
                let (tx, tz) = ((fx - x0 as f64) as f32, (fz - z0 as f64) as f32);
                let at = |x: usize, z: usize| h[z * n + x];
                let a = at(x0, z0) * (1.0 - tx) + at(x0 + 1, z0) * tx;
                let b = at(x0, z0 + 1) * (1.0 - tx) + at(x0 + 1, z0 + 1) * tx;
                let v = a * (1.0 - tz) + b * tz;
                if dim == seedgen::END { v.max(1.0) } else { v }
            }
            None => SEA + 1.0,
        };
        let overworld = dim == seedgen::OVERWORLD;
        let water = overworld && (raw < SEA || (self.h.is_none() && matches!(cell.s, Surf::Water | Surf::Ice)));
        let mut surf = cell.s;
        let mut rgb = cell.rgb;
        if water {
            if !matches!(surf, Surf::Water | Surf::Ice) {
                surf = Surf::Water;
                rgb = [0x3F, 0x76, 0xE4];
            }
        } else if surf == Surf::Water {
            surf = Surf::Sand;
        } else if surf == Surf::Ice {
            surf = Surf::Snow;
        }
        let top = if water { SEA as i32 } else { raw.floor() as i32 };
        if !water {
            // altitude: bare rock and snow caps above the tree line
            surf = match surf {
                Surf::Grass if top > 165 => Surf::Snow,
                Surf::Grass if top > 135 => Surf::Stone,
                Surf::Stone if top > 155 => Surf::Snow,
                s => s,
            };
        }
        Some(Col { top, water, raw, surf, rgb, tree: cell.tree, dens: cell.dens })
    }
}

struct Quad {
    key: f32,
    p: [Pos2; 4],
    uv: [Pos2; 4],
    c: Color32,
}

fn hash2(x: i32, z: i32) -> f32 {
    let mut h = (x as u32).wrapping_mul(0x9E37_79B1) ^ (z as u32).wrapping_mul(0x85EB_CA77);
    h ^= h >> 15;
    h = h.wrapping_mul(0x2C1B_3C6D);
    h ^= h >> 12;
    (h & 0xFFFF) as f32 / 65535.0
}

/// Real block terrain with the vanilla block textures: columns of whole blocks (top face plus the visible side
/// faces, textured from the block atlas) in three levels of detail around the view centre: single blocks nearby,
/// 4×4-block columns (tile repeated 2×2) further out and 8×8 columns at the rim. Painter's algorithm by ground
/// distance, faded out at the edge of the patch so it blends into the flat map.
fn block_mesh(t: &Terrain, cam: &Cam, tilt: f32, tex: TextureId, clip: Rect) -> Vec<Mesh> {
    // (column size in blocks, top tiles per side, half size of the square in blocks, grid alignment)
    // The nearest level also grows real block trees, the second one a leaf blob per tree.
    const LODS: [(i32, i32, i32, i32); 3] = [(1, 1, 48, 4), (4, 2, 128, 8), (8, 1, 224, 8)];
    let ht = |y: f32| cam.h0 + (y - cam.h0) * tilt;
    let (pcx, pcz) = ((t.cx * 4 + N3D * 2) as f64, (t.cz * 4 + N3D * 2) as f64);
    let half = (N3D * 2) as f32;
    let fade = |bx: f64, bz: f64| {
        let e = ((bx - pcx).abs().max((bz - pcz).abs()) as f32) / half;
        (1.0 - ((e - 0.72) / 0.28).clamp(0.0, 1.0)) * tilt.min(1.0)
    };
    let view = (cam.sy, cam.cy);
    // trees stand well above their ground column, so keep columns whose trunk top may still be on screen
    let clip = clip.expand(150.0);
    let mut quads: Vec<Quad> = Vec::with_capacity(40_000);

    let mut inner: Option<(i32, i32, i32)> = None;
    for (lod, &(size, reps, rad, align)) in LODS.iter().enumerate() {
        let origin = |c: f64| ((c - rad as f64) / align as f64).floor() as i32 * align;
        let (ax, az, side) = (origin(cam.cx), origin(cam.cz), rad * 2);
        let mut gz = az;
        while gz < az + side {
            let mut gx = ax;
            while gx < ax + side {
                let covered = inner.map(|(ix, iz, s)| gx >= ix && gx < ix + s && gz >= iz && gz < iz + s).unwrap_or(false);
                if !covered {
                    emit_column(&mut quads, t, cam, tilt, &ht, &fade, view, clip, gx, gz, size, reps, lod);
                }
                gx += size;
            }
            gz += size;
        }
        inner = Some((ax, az, side));
    }

    quads.sort_by(|a, b| a.key.total_cmp(&b.key));
    // split into meshes below the 16-bit index limit (painter's order is kept across the chunks)
    let mut out: Vec<Mesh> = Vec::with_capacity(quads.len() / 12_000 + 1);
    for chunk in quads.chunks(12_000) {
        let mut m = Mesh::with_texture(tex);
        m.vertices.reserve(chunk.len() * 4);
        m.indices.reserve(chunk.len() * 6);
        for q in chunk {
            let i = m.vertices.len() as u32;
            for k in 0..4 {
                m.vertices.push(egui::epaint::Vertex { pos: q.p[k], uv: q.uv[k], color: q.c });
            }
            m.add_triangle(i, i + 1, i + 2);
            m.add_triangle(i, i + 2, i + 3);
        }
        out.push(m);
    }
    out
}

/// One textured face from four world-space corners (x, y, z), shaded by `shade`.
#[allow(clippy::too_many_arguments)]
fn push_face(quads: &mut Vec<Quad>, cam: &Cam, ht: &dyn Fn(f32) -> f32, key: f32, alpha: u8, tile: T, tint: [u8; 3], shade: f32, pts: [(f64, f32, f64); 4]) {
    let f = |v: u8| (v as f32 * shade).clamp(0.0, 255.0) as u8;
    let c = Color32::from_rgba_unmultiplied(f(tint[0]), f(tint[1]), f(tint[2]), alpha);
    let uv = blocks::uv(tile);
    let p = [0usize, 1, 2, 3].map(|i| cam.proj(pts[i].0, ht(pts[i].1), pts[i].2).0);
    quads.push(Quad { key, p, uv: [uv.min, pos2(uv.max.x, uv.min.y), uv.max, pos2(uv.min.x, uv.max.y)], c });
}

/// Axis-aligned box `b = [x0, z0, x1, z1]` from `y0` to `y1`: the top face and the sides turned towards the camera.
/// `open` = which faces exist: top, +x, -x, +z, -z.
#[allow(clippy::too_many_arguments)]
fn cuboid(
    quads: &mut Vec<Quad>,
    cam: &Cam,
    ht: &dyn Fn(f32) -> f32,
    view: (f32, f32),
    key: f32,
    alpha: u8,
    b: [f64; 4],
    y0: f32,
    y1: f32,
    top: (T, [u8; 3]),
    side: (T, [u8; 3]),
    open: [bool; 5],
) {
    let [x0, z0, x1, z1] = b;
    if open[0] {
        push_face(quads, cam, ht, key, alpha, top.0, top.1, 1.0, [(x0, y1, z0), (x1, y1, z0), (x1, y1, z1), (x0, y1, z1)]);
    }
    let dirs = [(1.0f32, 0.0f32), (-1.0, 0.0), (0.0, 1.0), (0.0, -1.0)];
    for (i, (nx, nz)) in dirs.into_iter().enumerate() {
        if !open[i + 1] || nx * view.0 + nz * view.1 <= 0.0 {
            continue;
        }
        let shade = if nx != 0.0 { 0.62 } else { 0.8 };
        let pts = if nx > 0.0 {
            [(x1, y1, z0), (x1, y1, z1), (x1, y0, z1), (x1, y0, z0)]
        } else if nx < 0.0 {
            [(x0, y1, z1), (x0, y1, z0), (x0, y0, z0), (x0, y0, z1)]
        } else if nz > 0.0 {
            [(x1, y1, z1), (x0, y1, z1), (x0, y0, z1), (x1, y0, z1)]
        } else {
            [(x0, y1, z0), (x1, y1, z0), (x1, y0, z0), (x0, y0, z0)]
        };
        push_face(quads, cam, ht, key, alpha, side.0, side.1, shade, pts);
    }
}

/// Surface column that may carry a tree: land, a tree biome, below the tree line.
fn treeable(col: &Col) -> bool {
    !col.water && col.tree != Tree::None && col.top <= 150 && matches!(col.surf, Surf::Grass | Surf::Podzol | Surf::Snow | Surf::Mud | Surf::PaleMoss)
}

/// A tree of real blocks (log column + leaf layers, snow on exposed leaf tops in snowy biomes) standing on the
/// column at (gx, gz). Only faces not hidden by a neighbouring tree block are emitted.
#[allow(clippy::too_many_arguments)]
fn emit_tree(quads: &mut Vec<Quad>, cam: &Cam, ht: &dyn Fn(f32) -> f32, view: (f32, f32), alpha: u8, col: &Col, gx: i32, gz: i32) {
    let tree = col.tree;
    let h = tree.trunk(hash2(gz.wrapping_sub(31), gx.wrapping_add(57)));
    let mut blocks_list: Vec<(i32, i32, i32, bool)> = Vec::with_capacity(96);
    let mut set: HashSet<(i32, i32, i32)> = HashSet::with_capacity(128);
    for dy in 1..=h {
        blocks_list.push((0, dy, 0, true));
        set.insert((0, dy, 0));
    }
    for (dy, rad, cut) in tree.canopy(h) {
        for dx in -rad..=rad {
            for dz in -rad..=rad {
                if cut && dx.abs() == rad && dz.abs() == rad {
                    continue;
                }
                if dx == 0 && dz == 0 && dy <= h {
                    continue;
                }
                if set.insert((dx, dy, dz)) {
                    blocks_list.push((dx, dy, dz, false));
                }
            }
        }
    }
    let snowy = col.surf == Surf::Snow;
    let (log_side, log_top) = tree.log();
    let leaves = tree.leaves();
    let ltint = tree.leaf_tint(col.rgb);
    let white = [255u8, 255, 255];
    let base = col.top as f32;
    for &(dx, dy, dz, is_log) in &blocks_list {
        let (x, z) = ((gx + dx) as f64, (gz + dz) as f64);
        let y0 = base + (dy - 1) as f32;
        let key = cam.proj(x + 0.5, cam.h0, z + 0.5).1 + 0.3 + dy as f32 * 0.02;
        let open = [
            !set.contains(&(dx, dy + 1, dz)),
            !set.contains(&(dx + 1, dy, dz)),
            !set.contains(&(dx - 1, dy, dz)),
            !set.contains(&(dx, dy, dz + 1)),
            !set.contains(&(dx, dy, dz - 1)),
        ];
        let (top, side) = if is_log {
            ((log_top, white), (log_side, white))
        } else if snowy {
            ((T::Snow, white), (leaves, ltint))
        } else {
            ((leaves, ltint), (leaves, ltint))
        };
        cuboid(quads, cam, ht, view, key, alpha, [x, z, x + 1.0, z + 1.0], y0, y0 + 1.0, top, side, open);
    }
}

/// Distant tree: a short trunk under a 3×3 leaf blob (snow-capped in snowy biomes) on a 4×4 column.
#[allow(clippy::too_many_arguments)]
fn emit_blob(quads: &mut Vec<Quad>, cam: &Cam, ht: &dyn Fn(f32) -> f32, view: (f32, f32), alpha: u8, key: f32, col: &Col, gx: i32, gz: i32) {
    let tree = col.tree;
    let h = tree.trunk(hash2(gz.wrapping_sub(31), gx.wrapping_add(57)));
    let (log_side, log_top) = tree.log();
    let white = [255u8, 255, 255];
    let ltint = tree.leaf_tint(col.rgb);
    let base = col.top as f32;
    let (x, z) = (gx as f64, gz as f64);
    let all = [true; 5];
    cuboid(quads, cam, ht, view, key + 0.2, alpha, [x + 1.5, z + 1.5, x + 2.5, z + 2.5], base, base + (h - 2).max(1) as f32, (log_top, white), (log_side, white), all);
    let top = if col.surf == Surf::Snow { (T::Snow, white) } else { (tree.leaves(), ltint) };
    cuboid(quads, cam, ht, view, key + 0.3, alpha, [x + 0.5, z + 0.5, x + 3.5, z + 3.5], base + (h - 2).max(1) as f32, base + (h + 1) as f32, top, (tree.leaves(), ltint), all);
}

#[allow(clippy::too_many_arguments)]
fn emit_column(
    quads: &mut Vec<Quad>,
    t: &Terrain,
    cam: &Cam,
    _tilt: f32,
    ht: &dyn Fn(f32) -> f32,
    fade: &dyn Fn(f64, f64) -> f32,
    view: (f32, f32),
    clip: Rect,
    gx: i32,
    gz: i32,
    size: i32,
    reps: i32,
    lod: usize,
) {
    let (x0, z0) = (gx as f64, gz as f64);
    let (x1, z1) = (x0 + size as f64, z0 + size as f64);
    let (mx, mz) = (x0 + size as f64 / 2.0, z0 + size as f64 / 2.0);
    let Some(col) = t.column(mx, mz) else {
        return;
    };
    let a = fade(mx, mz);
    if a <= 0.01 {
        return;
    }
    if !clip.expand(size as f32 * cam.zoom * 2.0).contains(cam.proj(mx, ht(col.top as f32), mz).0) {
        return;
    }
    let key = cam.proj(mx, cam.h0, mz).1;
    let alpha = (a * 255.0) as u8;
    let col_of = |tint: [u8; 3], k: f32| {
        let f = |v: u8| (v as f32 * k).clamp(0.0, 255.0) as u8;
        Color32::from_rgba_unmultiplied(f(tint[0]), f(tint[1]), f(tint[2]), alpha)
    };
    let jitter = if lod < 2 { 0.94 + 0.12 * hash2(gx, gz) } else { 1.0 };
    let tint = if col.surf.tinted() { col.rgb } else { [255, 255, 255] };
    let y = col.top as f32;

    // top face, the tile repeated `reps` × `reps` times
    {
        let mut k = jitter;
        if col.water {
            k *= 1.0 - ((SEA - col.raw) / 48.0).clamp(0.0, 0.55);
        }
        let c = col_of(tint, k);
        let uv = blocks::uv(col.surf.top());
        let n = reps as usize;
        let mut pts: Vec<Pos2> = Vec::with_capacity((n + 1) * (n + 1));
        for j in 0..=n {
            for i in 0..=n {
                let (fx, fz) = (i as f64 / n as f64, j as f64 / n as f64);
                pts.push(cam.proj(x0 + (x1 - x0) * fx, ht(y), z0 + (z1 - z0) * fz).0);
            }
        }
        let row = n + 1;
        for j in 0..n {
            for i in 0..n {
                let p = [pts[j * row + i], pts[j * row + i + 1], pts[(j + 1) * row + i + 1], pts[(j + 1) * row + i]];
                let u = [uv.min, pos2(uv.max.x, uv.min.y), uv.max, pos2(uv.min.x, uv.max.y)];
                quads.push(Quad { key, p, uv: u, c });
            }
        }
    }

    // trees: real blocks on single-block columns, a leaf blob per 4×4 column further out
    if treeable(&col) {
        if size == 1 && hash2(gx ^ 0x5bd1, gz.wrapping_add(0x2f)) < col.dens {
            emit_tree(quads, cam, ht, view, alpha, &col, gx, gz);
        } else if size == 4 && lod == 1 && hash2(gx ^ 0x3a7, gz.wrapping_add(0x1d)) < (col.dens * 6.0).min(0.85) {
            emit_blob(quads, cam, ht, view, alpha, key, &col, gx, gz);
        }
    }

    // side faces that look towards the camera and drop to a lower neighbour
    if col.water {
        return;
    }
    let rh = (size / 2).max(1);
    let max_rows = if size == 1 { 6 } else { 4 };
    for (nx, nz) in [(1.0f32, 0.0f32), (-1.0, 0.0), (0.0, 1.0), (0.0, -1.0)] {
        if nx * view.0 + nz * view.1 <= 0.0 {
            continue;
        }
        let nt = t.column(mx + nx as f64 * size as f64, mz + nz as f64 * size as f64).map(|c| c.top).unwrap_or(col.top);
        let dh = col.top - nt;
        if dh <= 0 {
            continue;
        }
        let rows = ((dh + rh - 1) / rh).min(max_rows);
        let shade = if nx != 0.0 { 0.62 } else { 0.8 } * jitter;
        for r in 0..rows {
            let y_hi = col.top - r * rh;
            let y_lo = if r == rows - 1 { nt } else { y_hi - rh };
            let tile = if r * rh >= 4 { T::Stone } else { col.surf.side(r, y_hi) };
            let corner = |xx: f64, yy: i32, zz: f64| cam.proj(xx, ht(yy as f32), zz).0;
            let p = if nx > 0.0 {
                [corner(x1, y_hi, z0), corner(x1, y_hi, z1), corner(x1, y_lo, z1), corner(x1, y_lo, z0)]
            } else if nx < 0.0 {
                [corner(x0, y_hi, z1), corner(x0, y_hi, z0), corner(x0, y_lo, z0), corner(x0, y_lo, z1)]
            } else if nz > 0.0 {
                [corner(x1, y_hi, z1), corner(x0, y_hi, z1), corner(x0, y_lo, z1), corner(x1, y_lo, z1)]
            } else {
                [corner(x0, y_hi, z0), corner(x1, y_hi, z0), corner(x1, y_lo, z0), corner(x0, y_lo, z0)]
            };
            let mut push = |tile: T, c: Color32| {
                let uv = blocks::uv(tile);
                quads.push(Quad { key, p, uv: [uv.min, pos2(uv.max.x, uv.min.y), uv.max, pos2(uv.min.x, uv.max.y)], c });
            };
            push(tile, col_of([255, 255, 255], shade));
            if r == 0 && col.surf.side_overlay() {
                push(T::GrassOverlay, col_of(col.rgb, shade));
            }
        }
    }
}

fn mix(a: Color32, b: Color32, t: f32) -> Color32 {
    let f = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t) as u8;
    Color32::from_rgb(f(a.r(), b.r()), f(a.g(), b.g()), f(a.b(), b.b()))
}

/// Small helper so labels match the launcher's muted text.
struct RichTextExt;
impl RichTextExt {
    fn muted(s: String) -> egui::RichText {
        egui::RichText::new(s).color(MUTED)
    }
}

// ---------- instance card thumbnails ----------

const THUMB_W: usize = 200;
const THUMB_H: usize = 84;
/// Blocks per thumbnail pixel.
const THUMB_SCALE: i32 = 4;

struct ThumbOut {
    stamp: i64,
    img: Option<ColorImage>,
    label: String,
}

#[derive(Default)]
struct Thumb {
    checked: Option<Instant>,
    stamp: i64,
    tex: Option<TextureHandle>,
    label: String,
    pending: Option<Arc<Mutex<Option<ThumbOut>>>>,
}

/// Map thumbnails of each instance's most recently played world, centred on the player's last position.
#[derive(Default)]
pub struct Thumbs {
    map: HashMap<String, Thumb>,
}

fn render_thumb(inst_dir: std::path::PathBuf, inst_version: String, old_stamp: i64) -> ThumbOut {
    let Some(w) = nbt::instance_worlds(&inst_dir).into_iter().next() else {
        return ThumbOut { stamp: -1, img: None, label: String::new() };
    };
    if w.last_played == old_stamp {
        return ThumbOut { stamp: old_stamp, img: None, label: String::new() };
    }
    let label = match w.player {
        Some((p, d)) => format!("{} • {:.0}, {:.0}, {:.0}{}", w.name, p[0], p[1], p[2], if d != 0 { format!(" ({})", dim_label(d)) } else { String::new() }),
        None => w.name.clone(),
    };
    let Some(seed) = w.seed else {
        return ThumbOut { stamp: w.last_played, img: None, label };
    };
    let ver = w.version.clone().unwrap_or(inst_version);
    let mc = seedgen::mc_for(&ver);
    let (pos, dim) = w.player.map(|(p, d)| ((p[0], p[2]), d)).unwrap_or(((0.0, 0.0), 0));
    let Some(g) = Gen::new(mc, seed, dim) else {
        return ThumbOut { stamp: w.last_played, img: None, label };
    };
    let (cx, cz) = if w.player.is_none() && dim == 0 {
        let s = g.spawn();
        (s.0 as f64, s.1 as f64)
    } else {
        pos
    };
    let x = (cx / THUMB_SCALE as f64).floor() as i32 - THUMB_W as i32 / 2;
    let z = (cz / THUMB_SCALE as f64).floor() as i32 - THUMB_H as i32 / 2;
    let Some(ids) = g.biomes(THUMB_SCALE, x, z, THUMB_W as i32, THUMB_H as i32) else {
        return ThumbOut { stamp: w.last_played, img: None, label };
    };
    // light hill shading where the version has a height model
    let hs = if dim == 0 && seedgen::has_heights(mc) { g.heights(x, z, THUMB_W as i32, THUMB_H as i32) } else { None };
    let mut rgb = Vec::with_capacity(ids.len() * 3);
    for j in 0..THUMB_H {
        for i in 0..THUMB_W {
            let mut c = biome_color(ids[j * THUMB_W + i]);
            if let Some(h) = &hs {
                let at = |i: usize, j: usize| h[j.min(THUMB_H - 1) * THUMB_W + i.min(THUMB_W - 1)].max(SEA);
                let d = at(i, j) - at(i + 1, j + 1);
                c = shade(c, (1.0 + d * 0.05).clamp(0.7, 1.25));
            }
            rgb.extend_from_slice(&[c.r(), c.g(), c.b()]);
        }
    }
    ThumbOut { stamp: w.last_played, img: Some(ColorImage::from_rgb([THUMB_W, THUMB_H], &rgb)), label }
}

impl Thumbs {
    /// Paints the thumbnail of an instance into `rect` (top part of its card). Returns false when the
    /// instance has no played world yet, so the card can draw its normal artwork instead.
    pub fn paint(&mut self, ui: &Ui, rect: Rect, inst: &store::Instance, radius: u8) -> bool {
        let ctx = ui.ctx().clone();
        let t = self.map.entry(inst.id.clone()).or_default();
        if let Some(slot) = t.pending.clone() {
            let taken = slot.lock().map(|mut g| g.take()).unwrap_or(None);
            if let Some(out) = taken {
                if out.stamp != t.stamp || out.img.is_some() {
                    t.stamp = out.stamp;
                    t.label = out.label;
                    t.tex = out.img.map(|img| ctx.load_texture(format!("thumb-{}", inst.id), img, TextureOptions::NEAREST));
                }
                t.pending = None;
            }
        }
        let stale = t.checked.map(|c| c.elapsed().as_secs() >= 20).unwrap_or(true);
        if stale && t.pending.is_none() {
            t.checked = Some(Instant::now());
            let slot = Arc::new(Mutex::new(None));
            t.pending = Some(slot.clone());
            let (dir, ver, old) = (store::instance_dir(&inst.id), inst.version.clone(), t.stamp);
            std::thread::spawn(move || {
                let out = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| render_thumb(dir, ver, old)))
                    .unwrap_or(ThumbOut { stamp: old, img: None, label: String::new() });
                *slot.lock().unwrap() = Some(out);
                ctx.request_repaint();
            });
        }
        let Some(tex) = &t.tex else {
            return false;
        };
        let p = ui.painter();
        let r = radius;
        let cr = CornerRadius { nw: r, ne: r, sw: 0, se: 0 };
        // crop the texture to the rect's aspect ratio
        let (ta, ra) = (THUMB_W as f32 / THUMB_H as f32, rect.width() / rect.height());
        let uv = if ra > ta {
            let h = ta / ra;
            Rect::from_min_max(pos2(0.0, 0.5 - h / 2.0), pos2(1.0, 0.5 + h / 2.0))
        } else {
            let w = ra / ta;
            Rect::from_min_max(pos2(0.5 - w / 2.0, 0.0), pos2(0.5 + w / 2.0, 1.0))
        };
        p.add(egui::epaint::RectShape::filled(rect, cr, Color32::WHITE).with_texture(tex.id(), uv));
        // fade into the card body
        let mut m = Mesh::default();
        let (a, b) = (Color32::TRANSPARENT, col_card().gamma_multiply(0.9));
        let fr = Rect::from_min_max(pos2(rect.left(), rect.bottom() - 26.0), rect.max);
        for (pos, c) in [(fr.left_top(), a), (fr.right_top(), a), (fr.right_bottom(), b), (fr.left_bottom(), b)] {
            m.colored_vertex(pos, c);
        }
        m.add_triangle(0, 1, 2);
        m.add_triangle(0, 2, 3);
        p.add(Shape::mesh(m));
        player_marker(p, rect.center(), col_accent());
        if !t.label.is_empty() {
            let g = p.layout_no_wrap(t.label.clone(), FontId::proportional(11.0), Color32::WHITE);
            let lr = Rect::from_min_size(rect.left_top() + vec2(8.0, 8.0), g.size() + vec2(12.0, 6.0));
            if lr.right() < rect.right() - 4.0 {
                p.rect_filled(lr, CornerRadius::same(6), Color32::from_black_alpha(160));
                p.galley(lr.min + vec2(6.0, 3.0), g, Color32::WHITE);
            }
        }
        true
    }
}
