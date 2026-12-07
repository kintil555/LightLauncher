//! Minecraft Java world generation (biomes, approximate surface height, structures, spawn) through the
//! vendored cubiomes C library (`vendor/cubiomes`, shim in `vendor/lb_seed.c`).
use std::os::raw::{c_int, c_uchar};
use std::sync::OnceLock;

#[repr(C)]
struct LbGen {
    _p: [u8; 0],
}

extern "C" {
    fn lb_new(mc: c_int, flags: u32, seed: u64, dim: c_int) -> *mut LbGen;
    fn lb_free(g: *mut LbGen);
    fn lb_biomes(g: *mut LbGen, scale: c_int, x: c_int, z: c_int, w: c_int, h: c_int, y: c_int, out: *mut c_int) -> c_int;
    fn lb_heights(g: *mut LbGen, x: c_int, z: c_int, w: c_int, h: c_int, y: *mut f32, ids: *mut c_int) -> c_int;
    fn lb_region_chunks(stype: c_int, mc: c_int, dim: c_int) -> c_int;
    fn lb_structure(g: *mut LbGen, stype: c_int, rx: c_int, rz: c_int, x: *mut c_int, z: *mut c_int) -> c_int;
    fn lb_spawn(g: *mut LbGen, x: *mut c_int, z: *mut c_int);
    fn lb_colors(out: *mut c_uchar);
    fn lb_mc(major: c_int, minor: c_int, patch: c_int) -> c_int;
    fn lb_mc_newest() -> c_int;
    fn lb_mc_118() -> c_int;
    fn lb_biome_name(mc: c_int, id: c_int) -> *const std::os::raw::c_char;
}

pub const OVERWORLD: i32 = 0;
pub const NETHER: i32 = -1;
pub const END: i32 = 1;

/// One generator for one (version, seed, dimension). Not shared between threads; each worker makes its own.
pub struct Gen {
    ptr: *mut LbGen,
    pub mc: i32,
    pub dim: i32,
}

// The C generator is plain data owned by this value; moving it to another thread is fine.
unsafe impl Send for Gen {}

impl Drop for Gen {
    fn drop(&mut self) {
        unsafe { lb_free(self.ptr) }
    }
}

impl Gen {
    pub fn new(mc: i32, seed: i64, dim: i32) -> Option<Gen> {
        let ptr = unsafe { lb_new(mc, 0, seed as u64, dim) };
        (!ptr.is_null()).then_some(Gen { ptr, mc, dim })
    }

    /// Biome ids of a `w`×`h` cell area at `scale` blocks per cell; index `x + z*w`.
    pub fn biomes(&self, scale: i32, x: i32, z: i32, w: i32, h: i32) -> Option<Vec<i32>> {
        let mut out = vec![0i32; (w * h) as usize];
        let y = if scale == 1 { 64 } else { 16 };
        let err = unsafe { lb_biomes(self.ptr, scale, x, z, w, h, y, out.as_mut_ptr()) };
        (err == 0).then_some(out)
    }

    /// Approximate surface height in blocks of a `w`×`h` area at 1:4 scale (x, z in 4-block cells).
    pub fn heights(&self, x: i32, z: i32, w: i32, h: i32) -> Option<Vec<f32>> {
        let mut y = vec![0f32; (w * h) as usize];
        let err = unsafe { lb_heights(self.ptr, x, z, w, h, y.as_mut_ptr(), std::ptr::null_mut()) };
        // Nether returns 127 ("not supported"), End before 1.9 returns 1.
        (err == 0).then_some(y)
    }

    /// Block positions of viable structures of `kind` whose regions overlap the block area.
    pub fn structures(&self, kind: Structure, x0: i32, z0: i32, x1: i32, z1: i32) -> Vec<(i32, i32)> {
        let chunks = unsafe { lb_region_chunks(kind as c_int, self.mc, self.dim) };
        if chunks <= 0 {
            return Vec::new();
        }
        let size = chunks * 16;
        let mut out = Vec::new();
        for rz in z0.div_euclid(size)..=z1.div_euclid(size) {
            for rx in x0.div_euclid(size)..=x1.div_euclid(size) {
                let (mut x, mut z) = (0, 0);
                if unsafe { lb_structure(self.ptr, kind as c_int, rx, rz, &mut x, &mut z) } != 0 && x >= x0 && x <= x1 && z >= z0 && z <= z1 {
                    out.push((x, z));
                }
            }
        }
        out
    }

    /// World spawn (overworld only).
    pub fn spawn(&self) -> (i32, i32) {
        let (mut x, mut z) = (0, 0);
        unsafe { lb_spawn(self.ptr, &mut x, &mut z) };
        (x, z)
    }
}

/// Structure types (values are cubiomes' `StructureType`).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Structure {
    DesertPyramid = 1,
    JungleTemple = 2,
    SwampHut = 3,
    Igloo = 4,
    Village = 5,
    Monument = 8,
    Mansion = 9,
    Outpost = 10,
    AncientCity = 13,
    Fortress = 18,
    Bastion = 19,
    EndCity = 20,
    TrailRuins = 23,
    TrialChambers = 24,
}

impl Structure {
    pub const ALL: [Structure; 14] = [
        Structure::Village,
        Structure::DesertPyramid,
        Structure::JungleTemple,
        Structure::SwampHut,
        Structure::Igloo,
        Structure::Outpost,
        Structure::Monument,
        Structure::Mansion,
        Structure::AncientCity,
        Structure::TrailRuins,
        Structure::TrialChambers,
        Structure::Fortress,
        Structure::Bastion,
        Structure::EndCity,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Structure::DesertPyramid => "Desert temple",
            Structure::JungleTemple => "Jungle temple",
            Structure::SwampHut => "Witch hut",
            Structure::Igloo => "Igloo",
            Structure::Village => "Village",
            Structure::Monument => "Ocean monument",
            Structure::Mansion => "Woodland mansion",
            Structure::Outpost => "Pillager outpost",
            Structure::AncientCity => "Ancient city",
            Structure::Fortress => "Nether fortress",
            Structure::Bastion => "Bastion",
            Structure::EndCity => "End city",
            Structure::TrailRuins => "Trail ruins",
            Structure::TrialChambers => "Trial chambers",
        }
    }

    /// Short glyph drawn on the map.
    pub fn glyph(self) -> &'static str {
        match self {
            Structure::Village => "🏠",
            Structure::Mansion => "🏰",
            Structure::Monument => "🔱",
            Structure::Fortress | Structure::Bastion => "🔥",
            Structure::EndCity => "🗼",
            Structure::AncientCity => "💀",
            Structure::Outpost => "⚔",
            _ => "◆",
        }
    }

    pub fn color(self) -> [u8; 3] {
        match self {
            Structure::Village => [255, 214, 102],
            Structure::Mansion => [170, 110, 60],
            Structure::Monument => [80, 220, 230],
            Structure::Outpost => [200, 200, 200],
            Structure::AncientCity => [40, 200, 190],
            Structure::Fortress | Structure::Bastion => [255, 110, 70],
            Structure::EndCity => [220, 170, 255],
            Structure::TrialChambers => [230, 140, 60],
            _ => [255, 255, 255],
        }
    }

    /// Which dimension the structure lives in.
    pub fn dim(self) -> i32 {
        match self {
            Structure::Fortress | Structure::Bastion => NETHER,
            Structure::EndCity => END,
            _ => OVERWORLD,
        }
    }
}

/// RGB of a biome id (cubiomes' AMIDST-like palette).
pub fn biome_rgb(id: i32) -> [u8; 3] {
    static COLORS: OnceLock<Vec<u8>> = OnceLock::new();
    let c = COLORS.get_or_init(|| {
        let mut v = vec![0u8; 256 * 3];
        unsafe { lb_colors(v.as_mut_ptr()) };
        v
    });
    if !(0..256).contains(&id) {
        return [0, 0, 0];
    }
    let i = id as usize * 3;
    [c[i], c[i + 1], c[i + 2]]
}

/// Biome resource name (e.g. "plains") for display.
pub fn biome_name(mc: i32, id: i32) -> String {
    let p = unsafe { lb_biome_name(mc, id) };
    if p.is_null() {
        return format!("biome {id}");
    }
    unsafe { std::ffi::CStr::from_ptr(p) }.to_string_lossy().replace('_', " ")
}

pub fn newest() -> i32 {
    unsafe { lb_mc_newest() }
}

/// True when the version uses 1.18+ ("caves & cliffs") terrain with a usable height approximation.
pub fn has_heights(mc: i32) -> bool {
    mc >= unsafe { lb_mc_118() }
}

/// Maps any Minecraft Java version id ("1.20.4", "1.21.4-pre1", "b1.7.3", "24w14a", "26.1") to a cubiomes
/// version. Unknown or newer-than-supported versions use the newest generator.
pub fn mc_for(version: &str) -> i32 {
    let v = version.trim().to_lowercase();
    // snapshots: YYwWWx → the release of that year
    if let Some((yy, _)) = v.split_once('w') {
        if let Ok(y) = yy.parse::<i32>() {
            let (minor, patch) = match y {
                ..=18 => (13, 0),
                19 => (14, 0),
                20 => (16, 5),
                21 => (18, 0),
                22 => (19, 2),
                23 => (20, 0),
                24 => (21, 3),
                _ => return newest(),
            };
            return unsafe { lb_mc(1, minor, patch) };
        }
    }
    let beta = v.starts_with('b') || v.starts_with('a') || v.starts_with("rd-") || v.starts_with('c');
    let core: String = v.trim_start_matches(|c: char| !c.is_ascii_digit()).chars().take_while(|c| c.is_ascii_digit() || *c == '.').collect();
    let mut it = core.split('.').map(|p| p.parse::<i32>().unwrap_or(0));
    let (a, b, c) = (it.next().unwrap_or(0), it.next().unwrap_or(0), it.next().unwrap_or(0));
    if beta {
        // b1.7.3 → (0, 7); alpha/classic → beta 1.7 terrain (closest available)
        let minor = if v.starts_with('b') { b } else { 7 };
        return unsafe { lb_mc(0, minor, c) };
    }
    if a == 0 {
        return newest();
    }
    unsafe { lb_mc(a, b, c) }
}

/// Java's `String.hashCode`, used by Minecraft for non-numeric seed text.
pub fn seed_from_text(s: &str) -> i64 {
    let t = s.trim();
    if t.is_empty() {
        return 0;
    }
    if let Ok(n) = t.parse::<i64>() {
        return n;
    }
    let mut h: i32 = 0;
    for u in t.encode_utf16() {
        h = h.wrapping_mul(31).wrapping_add(u as i32);
    }
    h as i64
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_seed() {
        assert_eq!(seed_from_text("123"), 123);
        assert_eq!(seed_from_text("-5"), -5);
        // "a".hashCode() == 97
        assert_eq!(seed_from_text("a"), 97);
    }
}
