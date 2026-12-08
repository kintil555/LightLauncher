//! Instance card thumbnail: biome map (cubiomes) of the most recently played world, centred on the
//! player's last position (port of `render_thumb` from the egui seed map).
use crate::{nbt, seedgen};
use serde::Serialize;
use std::path::Path;

pub const W: usize = 200;
pub const H: usize = 84;
/// Blocks per thumbnail pixel.
const SCALE: i32 = 4;
const SEA: f32 = 63.0;

#[derive(Serialize, Clone)]
pub struct Thumb {
    /// `LastPlayed` of the world; the UI redraws only when it changes.
    pub stamp: i64,
    pub label: String,
    pub width: usize,
    pub height: usize,
    /// `width * height * 3` bytes, base64. Empty when the world has no readable seed.
    pub rgb: String,
}

fn dim_name(d: i32) -> &'static str {
    match d {
        seedgen::NETHER => "Nether",
        seedgen::END => "End",
        _ => "Overworld",
    }
}

fn shade(c: [u8; 3], k: f32) -> [u8; 3] {
    c.map(|v| (f32::from(v) * k).clamp(0.0, 255.0) as u8)
}

fn label(w: &nbt::WorldInfo) -> String {
    match w.player {
        Some((p, d)) => {
            let dim = if d != 0 { format!(" ({})", dim_name(d)) } else { String::new() };
            format!("{} • {:.0}, {:.0}, {:.0}{dim}", w.name, p[0], p[1], p[2])
        }
        None => w.name.clone(),
    }
}

/// Top-down biome map of a world, `width * height * 3` RGB bytes.
pub struct WorldMap {
    pub rgb: Vec<u8>,
    /// World spawn, set when the map is centred on it (no player position saved).
    pub spawn: Option<(i32, i32)>,
}

/// Biome map centred on the player (or spawn). `None` when the world has no readable seed.
pub fn world_map(w: &nbt::WorldInfo, instance_version: &str, width: usize, height: usize) -> Option<WorldMap> {
    let seed = w.seed?;
    let mc = seedgen::mc_for(w.version.as_deref().unwrap_or(instance_version));
    let (pos, dim) = w.player.map(|(p, d)| ((p[0], p[2]), d)).unwrap_or(((0.0, 0.0), 0));
    let g = seedgen::Gen::new(mc, seed, dim)?;
    let spawn = (w.player.is_none() && dim == 0).then(|| g.spawn());
    let (cx, cz) = spawn.map(|s| (f64::from(s.0), f64::from(s.1))).unwrap_or(pos);
    let x = (cx / f64::from(SCALE)).floor() as i32 - width as i32 / 2;
    let z = (cz / f64::from(SCALE)).floor() as i32 - height as i32 / 2;
    let ids = g.biomes(SCALE, x, z, width as i32, height as i32)?;
    // light hill shading where the version has a height model
    let heights = if dim == 0 && seedgen::has_heights(mc) { g.heights(x, z, width as i32, height as i32) } else { None };
    let mut rgb = Vec::with_capacity(width * height * 3);
    for j in 0..height {
        for i in 0..width {
            let mut c = seedgen::biome_rgb(ids[j * width + i]);
            if let Some(h) = &heights {
                let at = |i: usize, j: usize| h[j.min(height - 1) * width + i.min(width - 1)].max(SEA);
                let d = at(i, j) - at(i + 1, j + 1);
                c = shade(c, (1.0 + d * 0.05).clamp(0.7, 1.25));
            }
            rgb.extend_from_slice(&c);
        }
    }
    Some(WorldMap { rgb, spawn })
}

/// `None` when the instance has no world yet.
pub fn render(instance_dir: &Path, instance_version: &str) -> Option<Thumb> {
    let w = nbt::instance_worlds(instance_dir).into_iter().next()?;
    let mut out = Thumb { stamp: w.last_played, label: label(&w), width: W, height: H, rgb: String::new() };
    let Some(map) = world_map(&w, instance_version, W, H) else { return Some(out) };
    if let Some(s) = map.spawn {
        out.label = format!("{} • spawn {}, {}", w.name, s.0, s.1);
    }
    use base64::Engine;
    out.rgb = base64::engine::general_purpose::STANDARD.encode(map.rgb);
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn no_world_no_thumb() {
        assert!(render(&std::env::temp_dir().join("ll_thumb_missing"), "1.21.1").is_none());
    }

    #[test]
    fn seeded_world_renders_pixels() {
        // level.dat { Data: { RandomSeed: 42L, LastPlayed: 7L } }
        fn name(b: &mut Vec<u8>, tag: u8, n: &str) {
            b.push(tag);
            b.extend((n.len() as u16).to_be_bytes());
            b.extend(n.as_bytes());
        }
        let mut b = Vec::new();
        name(&mut b, 10, "");
        name(&mut b, 10, "Data");
        name(&mut b, 4, "RandomSeed");
        b.extend(42i64.to_be_bytes());
        name(&mut b, 4, "LastPlayed");
        b.extend(7i64.to_be_bytes());
        b.extend([0, 0]);
        let dir = std::env::temp_dir().join(format!("ll_thumb_{}", std::process::id()));
        std::fs::create_dir_all(dir.join("saves").join("w")).unwrap();
        std::fs::write(dir.join("saves").join("w").join("level.dat"), &b).unwrap();
        let t = render(&dir, "1.20.1").unwrap();
        assert_eq!(t.stamp, 7);
        assert!(t.label.contains("spawn"));
        assert_eq!(t.rgb.len(), (W * H * 3).div_ceil(3) * 4);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
