//! Block textures for the 3D seed map.
//!
//! The vanilla block atlas (`assets/minecraft/atlases/blocks.json`) is a `directory` source: every PNG in
//! `textures/block/` becomes a sprite, animated ones are vertical strips of square frames. We do the same for
//! the few blocks the terrain needs: read them from the newest installed client jar (downloading the newest
//! release jar when none is installed), take the first frame of each and pack them into one small atlas.
//! Grass, foliage-like and water textures are grayscale in the jar and tinted per biome through vertex colour.
use crate::store;
use eframe::egui::{pos2, ColorImage, Context, Rect, TextureHandle, TextureId, TextureOptions};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

pub const TILE_PX: usize = 16;
const COLS: usize = 8;

macro_rules! tiles {
    ($($id:ident = $name:literal),* $(,)?) => {
        #[allow(dead_code)]
        #[derive(Clone, Copy, PartialEq, Eq, Debug)]
        #[repr(u8)]
        pub enum T { $($id),* }
        /// File names (without `.png`) in `assets/minecraft/textures/block/`, in tile order.
        pub const NAMES: &[&str] = &[$($name),*];
    };
}

tiles! {
    GrassTop = "grass_block_top",
    GrassSide = "grass_block_side",
    GrassOverlay = "grass_block_side_overlay",
    GrassSnow = "grass_block_snow",
    Dirt = "dirt",
    Stone = "stone",
    Sand = "sand",
    RedSand = "red_sand",
    Sandstone = "sandstone",
    Gravel = "gravel",
    Snow = "snow",
    MyceliumTop = "mycelium_top",
    MyceliumSide = "mycelium_side",
    PodzolTop = "podzol_top",
    PodzolSide = "podzol_side",
    Terracotta = "terracotta",
    RedTerracotta = "red_terracotta",
    OrangeTerracotta = "orange_terracotta",
    YellowTerracotta = "yellow_terracotta",
    WhiteTerracotta = "white_terracotta",
    BrownTerracotta = "brown_terracotta",
    Netherrack = "netherrack",
    CrimsonTop = "crimson_nylium",
    CrimsonSide = "crimson_nylium_side",
    WarpedTop = "warped_nylium",
    WarpedSide = "warped_nylium_side",
    SoulSand = "soul_sand",
    BasaltTop = "basalt_top",
    BasaltSide = "basalt_side",
    EndStone = "end_stone",
    Water = "water_still",
    Ice = "ice",
    Mud = "mud",
    PaleMoss = "pale_moss_block",
    OakLog = "oak_log",
    OakLogTop = "oak_log_top",
    OakLeaves = "oak_leaves",
    BirchLog = "birch_log",
    BirchLogTop = "birch_log_top",
    BirchLeaves = "birch_leaves",
    SpruceLog = "spruce_log",
    SpruceLogTop = "spruce_log_top",
    SpruceLeaves = "spruce_leaves",
    JungleLog = "jungle_log",
    JungleLogTop = "jungle_log_top",
    JungleLeaves = "jungle_leaves",
    AcaciaLog = "acacia_log",
    AcaciaLogTop = "acacia_log_top",
    AcaciaLeaves = "acacia_leaves",
    DarkOakLog = "dark_oak_log",
    DarkOakLogTop = "dark_oak_log_top",
    DarkOakLeaves = "dark_oak_leaves",
    CherryLog = "cherry_log",
    CherryLogTop = "cherry_log_top",
    CherryLeaves = "cherry_leaves",
    MangroveLog = "mangrove_log",
    MangroveLogTop = "mangrove_log_top",
    MangroveLeaves = "mangrove_leaves",
}

const ROWS: usize = (NAMES.len() + COLS - 1) / COLS;

/// UV rectangle of a tile, inset by a fraction of a texel so nearest sampling never bleeds into a neighbour.
pub fn uv(t: T) -> Rect {
    let i = t as usize;
    let (c, r) = (i % COLS, i / COLS);
    let (w, h) = ((COLS * TILE_PX) as f32, (ROWS * TILE_PX) as f32);
    let e = 0.02;
    Rect::from_min_max(
        pos2((c * TILE_PX) as f32 + e, (r * TILE_PX) as f32 + e),
        pos2(((c + 1) * TILE_PX) as f32 - e, ((r + 1) * TILE_PX) as f32 - e),
    )
    .transform_uv(w, h)
}

trait UvExt {
    fn transform_uv(self, w: f32, h: f32) -> Rect;
}
impl UvExt for Rect {
    fn transform_uv(self, w: f32, h: f32) -> Rect {
        Rect::from_min_max(pos2(self.min.x / w, self.min.y / h), pos2(self.max.x / w, self.max.y / h))
    }
}

// ---------- surface classification ----------

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Surf {
    Grass,
    Snow,
    Sand,
    RedSand,
    Badlands,
    Stone,
    Gravel,
    Mycelium,
    Podzol,
    Mud,
    PaleMoss,
    Water,
    Ice,
    Netherrack,
    Crimson,
    Warped,
    SoulSand,
    Basalt,
    EndStone,
    Void,
}

/// What the surface of one 1:4 biome cell looks like: block kind and the tint of grass or water.
#[derive(Clone, Copy, Debug)]
pub struct Cell {
    pub s: Surf,
    pub rgb: [u8; 3],
    /// Tree species of the biome and how likely a surface block carries a tree (0 = none).
    pub tree: Tree,
    pub dens: f32,
}

/// Tree species drawn in the 3D view (blocks of the vanilla log and leaves textures).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Tree {
    None,
    Oak,
    Birch,
    Spruce,
    Jungle,
    Acacia,
    DarkOak,
    Cherry,
    Mangrove,
}

impl Tree {
    /// (side, top) textures of the log.
    pub fn log(self) -> (T, T) {
        match self {
            Tree::Birch => (T::BirchLog, T::BirchLogTop),
            Tree::Spruce => (T::SpruceLog, T::SpruceLogTop),
            Tree::Jungle => (T::JungleLog, T::JungleLogTop),
            Tree::Acacia => (T::AcaciaLog, T::AcaciaLogTop),
            Tree::DarkOak => (T::DarkOakLog, T::DarkOakLogTop),
            Tree::Cherry => (T::CherryLog, T::CherryLogTop),
            Tree::Mangrove => (T::MangroveLog, T::MangroveLogTop),
            Tree::Oak | Tree::None => (T::OakLog, T::OakLogTop),
        }
    }

    pub fn leaves(self) -> T {
        match self {
            Tree::Birch => T::BirchLeaves,
            Tree::Spruce => T::SpruceLeaves,
            Tree::Jungle => T::JungleLeaves,
            Tree::Acacia => T::AcaciaLeaves,
            Tree::DarkOak => T::DarkOakLeaves,
            Tree::Cherry => T::CherryLeaves,
            Tree::Mangrove => T::MangroveLeaves,
            Tree::Oak | Tree::None => T::OakLeaves,
        }
    }

    /// Leaf tint: birch and spruce have fixed colours, cherry is untinted, the rest follow the biome foliage.
    pub fn leaf_tint(self, ground: [u8; 3]) -> [u8; 3] {
        match self {
            Tree::Birch => [0x80, 0xA7, 0x55],
            Tree::Spruce => [0x61, 0x99, 0x61],
            Tree::Cherry => WHITE,
            _ if ground == WHITE => [0x77, 0xAB, 0x2F],
            _ => [(ground[0] as f32 * 0.9) as u8, (ground[1] as f32 * 0.9) as u8, (ground[2] as f32 * 0.9) as u8],
        }
    }

    /// Trunk height in blocks from a random value in 0..=1.
    pub fn trunk(self, r: f32) -> i32 {
        let k = (r.clamp(0.0, 1.0) * 0.99) as f32;
        match self {
            Tree::Oak | Tree::None => 4 + (k * 3.0) as i32,
            Tree::Birch => 5 + (k * 3.0) as i32,
            Tree::Spruce => 6 + (k * 4.0) as i32,
            Tree::Jungle => 8 + (k * 5.0) as i32,
            Tree::Acacia | Tree::DarkOak | Tree::Cherry => 5 + (k * 3.0) as i32,
            Tree::Mangrove => 4 + (k * 3.0) as i32,
        }
    }

    /// Leaf layers as (height above the surface block, radius, cut the corners) for a trunk of `h` blocks.
    pub fn canopy(self, h: i32) -> Vec<(i32, i32, bool)> {
        match self {
            Tree::Oak | Tree::Birch | Tree::Mangrove | Tree::None => vec![(h - 2, 2, true), (h - 1, 2, true), (h, 1, false), (h + 1, 1, true)],
            Tree::Spruce => (2..=h + 1)
                .map(|dy| {
                    let r = ((h + 1 - dy + 1) / 2).min(2);
                    (dy, r, r >= 2)
                })
                .collect(),
            Tree::Jungle => vec![(h - 3, 3, true), (h - 2, 3, true), (h - 1, 2, false), (h, 2, true), (h + 1, 1, true)],
            Tree::Acacia => vec![(h, 3, true), (h + 1, 1, false)],
            Tree::DarkOak | Tree::Cherry => vec![(h - 2, 3, true), (h - 1, 3, true), (h, 2, false), (h + 1, 1, true)],
        }
    }
}

/// Tree species and density of a biome, from its resource name.
fn tree_for(name: &str, dim: i32) -> (Tree, f32) {
    if dim != crate::seedgen::OVERWORLD {
        return (Tree::None, 0.0);
    }
    let n = name.to_ascii_lowercase();
    let has = |s: &str| n.contains(s);
    if ["ocean", "river", "beach", "desert", "badlands", "mesa", "mushroom", "peaks", "jagged", "ice spikes", "stony shore", "void"].iter().any(|s| has(s)) {
        return (Tree::None, 0.0);
    }
    if has("dark forest") {
        (Tree::DarkOak, 0.10)
    } else if has("cherry") {
        (Tree::Cherry, 0.04)
    } else if has("birch") {
        (Tree::Birch, 0.07)
    } else if has("jungle") {
        (Tree::Jungle, 0.09)
    } else if has("mangrove") {
        (Tree::Mangrove, 0.05)
    } else if has("savanna") {
        (Tree::Acacia, 0.015)
    } else if has("taiga") || has("grove") || has("old growth") {
        (Tree::Spruce, 0.07)
    } else if has("swamp") {
        (Tree::Oak, 0.03)
    } else if has("forest") {
        (Tree::Oak, 0.07)
    } else {
        (Tree::None, 0.0)
    }
}

const WHITE: [u8; 3] = [255, 255, 255];

fn hex(c: u32) -> [u8; 3] {
    [(c >> 16) as u8, (c >> 8) as u8, c as u8]
}

/// Surface block of a biome, from its resource name (spaces instead of underscores, see `seedgen::biome_name`).
pub fn classify(name: &str, dim: i32) -> Cell {
    let mut cell = classify_surface(name, dim);
    let (tree, dens) = tree_for(name, dim);
    cell.tree = tree;
    cell.dens = dens;
    cell
}

fn classify_surface(name: &str, dim: i32) -> Cell {
    use crate::seedgen::{END, NETHER};
    let n = name.to_ascii_lowercase();
    let has = |s: &str| n.contains(s);
    let c = |s: Surf, rgb: [u8; 3]| Cell { s, rgb, tree: Tree::None, dens: 0.0 };
    if has("void") {
        return c(Surf::Void, WHITE);
    }
    if dim == NETHER {
        return c(
            if has("crimson") {
                Surf::Crimson
            } else if has("warped") {
                Surf::Warped
            } else if has("soul") {
                Surf::SoulSand
            } else if has("basalt") {
                Surf::Basalt
            } else {
                Surf::Netherrack
            },
            WHITE,
        );
    }
    if dim == END {
        return c(Surf::EndStone, WHITE);
    }
    if has("ocean") || has("river") {
        let w = if has("frozen") {
            hex(0x3938C9)
        } else if has("lukewarm") {
            hex(0x45ADF2)
        } else if has("warm") {
            hex(0x43D5EE)
        } else if has("cold") {
            hex(0x3D57D6)
        } else {
            hex(0x3F76E4)
        };
        return c(if has("frozen") { Surf::Ice } else { Surf::Water }, w);
    }
    if has("beach") {
        return c(if has("snowy") { Surf::Snow } else if has("stony") { Surf::Stone } else { Surf::Sand }, WHITE);
    }
    if has("stony shore") {
        return c(Surf::Stone, WHITE);
    }
    if has("desert") {
        return c(Surf::Sand, WHITE);
    }
    if has("badlands") || has("mesa") {
        return c(Surf::Badlands, WHITE);
    }
    if has("mushroom") {
        return c(Surf::Mycelium, WHITE);
    }
    if has("mangrove") {
        return c(Surf::Mud, WHITE);
    }
    if has("pale garden") {
        return c(Surf::PaleMoss, WHITE);
    }
    if has("snowy") || has("frozen") || has("ice spikes") || has("grove") || has("jagged") {
        return c(Surf::Snow, WHITE);
    }
    if has("stony peaks") || has("peaks") || has("windswept") || has("mountain") || (has("hills") && has("gravelly")) {
        return c(if has("gravelly") { Surf::Gravel } else { Surf::Stone }, WHITE);
    }
    if has("old growth") || has("giant") {
        return c(Surf::Podzol, WHITE);
    }
    let g = if has("swamp") {
        0x6A7039
    } else if has("cherry") {
        0xB6DB61
    } else if has("meadow") {
        0x83BB6D
    } else if has("dark forest") {
        0x507A32
    } else if has("birch") {
        0x88BB67
    } else if has("jungle") || has("bamboo") {
        0x59C93C
    } else if has("savanna") {
        0xBFB755
    } else if has("taiga") {
        0x86B783
    } else if has("forest") {
        0x79C05A
    } else if has("plains") {
        0x91BD59
    } else {
        0x8EB971
    };
    c(Surf::Grass, hex(g))
}

const BANDS: [T; 10] = [
    T::OrangeTerracotta,
    T::Terracotta,
    T::RedTerracotta,
    T::Terracotta,
    T::YellowTerracotta,
    T::Terracotta,
    T::WhiteTerracotta,
    T::Terracotta,
    T::BrownTerracotta,
    T::Terracotta,
];

impl Surf {
    /// Texture of the top face (tinted by the cell's colour for grass and water).
    pub fn top(self) -> T {
        match self {
            Surf::Grass => T::GrassTop,
            Surf::Snow => T::Snow,
            Surf::Sand => T::Sand,
            Surf::RedSand | Surf::Badlands => T::RedSand,
            Surf::Stone => T::Stone,
            Surf::Gravel => T::Gravel,
            Surf::Mycelium => T::MyceliumTop,
            Surf::Podzol => T::PodzolTop,
            Surf::Mud => T::Mud,
            Surf::PaleMoss => T::PaleMoss,
            Surf::Water => T::Water,
            Surf::Ice => T::Ice,
            Surf::Netherrack => T::Netherrack,
            Surf::Crimson => T::CrimsonTop,
            Surf::Warped => T::WarpedTop,
            Surf::SoulSand => T::SoulSand,
            Surf::Basalt => T::BasaltTop,
            Surf::EndStone => T::EndStone,
            Surf::Void => T::Stone,
        }
    }

    /// Whether the top texture is grayscale and takes the cell tint.
    pub fn tinted(self) -> bool {
        matches!(self, Surf::Grass | Surf::Water)
    }

    /// Side texture of block row `row` below the surface (0 = the surface block itself) at world height `y`.
    pub fn side(self, row: i32, y: i32) -> T {
        let first = row == 0;
        match self {
            Surf::Grass => {
                if first {
                    T::GrassSide
                } else {
                    T::Dirt
                }
            }
            Surf::Snow => {
                if first {
                    T::GrassSnow
                } else {
                    T::Dirt
                }
            }
            Surf::Sand => {
                if first {
                    T::Sand
                } else {
                    T::Sandstone
                }
            }
            Surf::RedSand | Surf::Badlands => BANDS[(y - row).rem_euclid(10) as usize],
            Surf::Stone | Surf::Void => T::Stone,
            Surf::Gravel => T::Gravel,
            Surf::Mycelium => {
                if first {
                    T::MyceliumSide
                } else {
                    T::Dirt
                }
            }
            Surf::Podzol => {
                if first {
                    T::PodzolSide
                } else {
                    T::Dirt
                }
            }
            Surf::Mud => T::Mud,
            Surf::PaleMoss => T::PaleMoss,
            Surf::Water => T::Water,
            Surf::Ice => T::Ice,
            Surf::Netherrack => T::Netherrack,
            Surf::Crimson => {
                if first {
                    T::CrimsonSide
                } else {
                    T::Netherrack
                }
            }
            Surf::Warped => {
                if first {
                    T::WarpedSide
                } else {
                    T::Netherrack
                }
            }
            Surf::SoulSand => T::SoulSand,
            Surf::Basalt => T::BasaltSide,
            Surf::EndStone => T::EndStone,
        }
    }

    /// Grass keeps its tinted overlay on the first side row.
    pub fn side_overlay(self) -> bool {
        self == Surf::Grass
    }
}

// ---------- atlas loading ----------

enum St {
    Idle,
    Busy(String),
    Ready(ColorImage),
    Failed(String),
}

/// The block atlas; built on a background thread the first time the 3D view asks for it.
pub struct Atlas {
    st: Arc<Mutex<St>>,
    tex: Option<TextureHandle>,
}

impl Default for Atlas {
    fn default() -> Self {
        Atlas { st: Arc::new(Mutex::new(St::Idle)), tex: None }
    }
}

impl Atlas {
    /// The atlas texture once it is ready; starts loading it on the first call.
    pub fn tex(&mut self, ctx: &Context) -> Option<TextureId> {
        if let Some(t) = &self.tex {
            return Some(t.id());
        }
        let mut g = self.st.lock().unwrap_or_else(|e| e.into_inner());
        match std::mem::replace(&mut *g, St::Idle) {
            St::Idle => {
                *g = St::Busy("Loading block textures…".into());
                let (st, ctx) = (self.st.clone(), ctx.clone());
                std::thread::spawn(move || {
                    let res = build(&st);
                    *st.lock().unwrap_or_else(|e| e.into_inner()) = match res {
                        Ok(img) => St::Ready(img),
                        Err(e) => St::Failed(e),
                    };
                    ctx.request_repaint();
                });
                None
            }
            St::Ready(img) => {
                let h = ctx.load_texture("block-atlas", img, TextureOptions::NEAREST);
                let id = h.id();
                self.tex = Some(h);
                Some(id)
            }
            other => {
                *g = other;
                None
            }
        }
    }

    /// Short status line while the atlas is not available (loading or why it failed).
    pub fn status(&self) -> Option<String> {
        if self.tex.is_some() {
            return None;
        }
        match &*self.st.lock().unwrap_or_else(|e| e.into_inner()) {
            St::Busy(m) => Some(m.clone()),
            St::Failed(e) => Some(format!("Block textures unavailable: {e}")),
            _ => None,
        }
    }
}

fn say(st: &Arc<Mutex<St>>, msg: &str) {
    *st.lock().unwrap_or_else(|e| e.into_inner()) = St::Busy(msg.to_string());
}

fn build(st: &Arc<Mutex<St>>) -> Result<ColorImage, String> {
    let jar = match newest_installed() {
        Some(j) => j,
        None => {
            say(st, "Downloading the newest Minecraft client for its block textures…");
            latest_jar()?
        }
    };
    build_image(&jar)
}

/// Newest release (`1.21.5`, `26.3`, …) with a client jar in the launcher's versions folder.
fn newest_installed() -> Option<PathBuf> {
    let mut best: Option<(Vec<u32>, PathBuf)> = None;
    for e in std::fs::read_dir(store::versions_dir()).ok()?.flatten() {
        let name = e.file_name().to_string_lossy().to_string();
        let Some(v) = name.split('.').map(|p| p.parse::<u32>().ok()).collect::<Option<Vec<u32>>>() else {
            continue;
        };
        let jar = store::jar_path(&name);
        if !jar.is_file() || best.as_ref().map(|b| v <= b.0).unwrap_or(false) {
            continue;
        }
        best = Some((v, jar));
    }
    best.map(|b| b.1)
}

/// Client jar of the newest release, downloaded into `<root>/cache/` on first use.
pub fn latest_jar() -> Result<PathBuf, String> {
    let entry = crate::mojang::fetch_manifest()?.into_iter().find(|e| e.kind == "release").ok_or("no release in manifest")?;
    let jar = store::root().join("cache").join(format!("client-{}.jar", entry.id));
    if !jar.is_file() {
        download_jar(&entry, &jar)?;
    }
    Ok(jar)
}

/// Downloads the client jar of a manifest entry to `jar` (atomic rename).
pub fn download_jar(entry: &crate::mojang::VersionEntry, jar: &Path) -> Result<(), String> {
    std::fs::create_dir_all(jar.parent().ok_or("bad path")?).map_err(|e| e.to_string())?;
    let text = ureq::get(&entry.url).call().map_err(|e| e.to_string())?.into_string().map_err(|e| e.to_string())?;
    let v: serde_json::Value = serde_json::from_str(&text).map_err(|e| e.to_string())?;
    let url = v["downloads"]["client"]["url"].as_str().ok_or("no client jar url")?;
    let resp = ureq::get(url).call().map_err(|e| e.to_string())?;
    let tmp = jar.with_extension("part");
    let mut file = std::fs::File::create(&tmp).map_err(|e| e.to_string())?;
    std::io::copy(&mut resp.into_reader(), &mut file).map_err(|e| e.to_string())?;
    drop(file);
    std::fs::rename(&tmp, jar).map_err(|e| e.to_string())
}

/// Packs the first frame of every needed block texture into a `COLS`-wide grid.
fn build_image(jar: &Path) -> Result<ColorImage, String> {
    let mut zip = zip::ZipArchive::new(std::fs::File::open(jar).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
    let (w, h) = (COLS * TILE_PX, ROWS * TILE_PX);
    let mut rgba = vec![0u8; w * h * 4];
    for px in rgba.chunks_exact_mut(4) {
        px.copy_from_slice(&[255, 0, 255, 255]); // missing texture
    }
    let mut found = 0;
    for (i, name) in NAMES.iter().enumerate() {
        let mut bytes = Vec::new();
        match zip.by_name(&format!("assets/minecraft/textures/block/{name}.png")) {
            Ok(mut f) => {
                if f.read_to_end(&mut bytes).is_err() {
                    continue;
                }
            }
            Err(_) => continue,
        }
        let Ok(img) = image::load_from_memory(&bytes) else {
            continue;
        };
        let img = img.to_rgba8();
        let side = img.width().min(img.height()).max(1);
        // animated textures are strips of square frames: keep the first one
        let frame = image::imageops::crop_imm(&img, 0, 0, side, side).to_image();
        let frame = if side as usize != TILE_PX {
            image::imageops::resize(&frame, TILE_PX as u32, TILE_PX as u32, image::imageops::FilterType::Nearest)
        } else {
            frame
        };
        let (ox, oy) = ((i % COLS) * TILE_PX, (i / COLS) * TILE_PX);
        for y in 0..TILE_PX {
            for x in 0..TILE_PX {
                let p = frame.get_pixel(x as u32, y as u32).0;
                let o = ((oy + y) * w + ox + x) * 4;
                rgba[o..o + 4].copy_from_slice(&p);
            }
        }
        found += 1;
    }
    if found == 0 {
        return Err("no block textures in the client jar".into());
    }
    Ok(ColorImage::from_rgba_unmultiplied([w, h], &rgba))
}
