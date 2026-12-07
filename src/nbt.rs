//! Minimal NBT reader (gzip / zlib / raw) and the bits of a Java world save the seed map needs:
//! seed, game version, last played time and the player's last position and dimension.
use std::io::Read;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone)]
pub enum Tag {
    Byte(i8),
    Short(i16),
    Int(i32),
    Long(i64),
    Float(f32),
    Double(f64),
    Str(String),
    List(Vec<Tag>),
    Compound(Vec<(String, Tag)>),
    /// Byte/int/long arrays: only the length is kept.
    Array(usize),
}

impl Tag {
    pub fn get(&self, key: &str) -> Option<&Tag> {
        match self {
            Tag::Compound(v) => v.iter().find(|(k, _)| k == key).map(|(_, t)| t),
            _ => None,
        }
    }
    pub fn path(&self, keys: &[&str]) -> Option<&Tag> {
        keys.iter().try_fold(self, |t, k| t.get(k))
    }
    pub fn as_i64(&self) -> Option<i64> {
        match *self {
            Tag::Byte(v) => Some(v as i64),
            Tag::Short(v) => Some(v as i64),
            Tag::Int(v) => Some(v as i64),
            Tag::Long(v) => Some(v),
            _ => None,
        }
    }
    pub fn as_f64(&self) -> Option<f64> {
        match *self {
            Tag::Float(v) => Some(v as f64),
            Tag::Double(v) => Some(v),
            _ => self.as_i64().map(|v| v as f64),
        }
    }
    pub fn as_str(&self) -> Option<&str> {
        match self {
            Tag::Str(s) => Some(s),
            _ => None,
        }
    }
    /// Depth-first search for the first tag called `key` that is a number.
    pub fn find_i64(&self, key: &str) -> Option<i64> {
        match self {
            Tag::Compound(v) => v
                .iter()
                .find_map(|(k, t)| if k == key { t.as_i64() } else { None })
                .or_else(|| v.iter().find_map(|(_, t)| t.find_i64(key))),
            Tag::List(v) => v.iter().find_map(|t| t.find_i64(key)),
            _ => None,
        }
    }
}

struct Reader<'a> {
    b: &'a [u8],
    i: usize,
    depth: u32,
}

impl Reader<'_> {
    fn take(&mut self, n: usize) -> Option<&[u8]> {
        let s = self.b.get(self.i..self.i.checked_add(n)?)?;
        self.i += n;
        Some(s)
    }
    fn u8(&mut self) -> Option<u8> {
        self.take(1).map(|s| s[0])
    }
    fn i16(&mut self) -> Option<i16> {
        self.take(2).map(|s| i16::from_be_bytes([s[0], s[1]]))
    }
    fn i32(&mut self) -> Option<i32> {
        self.take(4).map(|s| i32::from_be_bytes(s.try_into().unwrap()))
    }
    fn i64(&mut self) -> Option<i64> {
        self.take(8).map(|s| i64::from_be_bytes(s.try_into().unwrap()))
    }
    fn string(&mut self) -> Option<String> {
        let n = self.i16()? as u16 as usize;
        self.take(n).map(|s| String::from_utf8_lossy(s).into_owned())
    }
    fn len(&mut self) -> Option<usize> {
        let n = self.i32()?;
        (n >= 0).then_some(n as usize)
    }
    fn payload(&mut self, ty: u8) -> Option<Tag> {
        Some(match ty {
            1 => Tag::Byte(self.u8()? as i8),
            2 => Tag::Short(self.i16()?),
            3 => Tag::Int(self.i32()?),
            4 => Tag::Long(self.i64()?),
            5 => Tag::Float(f32::from_bits(self.i32()? as u32)),
            6 => Tag::Double(f64::from_bits(self.i64()? as u64)),
            7 => {
                let n = self.len()?;
                self.take(n)?;
                Tag::Array(n)
            }
            8 => Tag::Str(self.string()?),
            9 => {
                self.enter()?;
                let et = self.u8()?;
                let n = self.len()?;
                let mut v = Vec::with_capacity(n.min(4096));
                for _ in 0..n {
                    v.push(self.payload(et)?);
                }
                self.depth -= 1;
                Tag::List(v)
            }
            10 => {
                self.enter()?;
                let mut v = Vec::new();
                loop {
                    let t = self.u8()?;
                    if t == 0 {
                        break;
                    }
                    let k = self.string()?;
                    v.push((k, self.payload(t)?));
                }
                self.depth -= 1;
                Tag::Compound(v)
            }
            11 => {
                let n = self.len()?;
                self.take(n.checked_mul(4)?)?;
                Tag::Array(n)
            }
            12 => {
                let n = self.len()?;
                self.take(n.checked_mul(8)?)?;
                Tag::Array(n)
            }
            _ => return None,
        })
    }
    fn enter(&mut self) -> Option<()> {
        self.depth += 1;
        (self.depth <= 512).then_some(())
    }
}

/// Parses an NBT file (gzip, zlib or uncompressed) and returns its root compound.
pub fn read(path: &Path) -> Option<Tag> {
    let raw = std::fs::read(path).ok()?;
    let data = match raw.get(..2) {
        Some([0x1f, 0x8b]) => {
            let mut v = Vec::new();
            flate2::read::GzDecoder::new(&raw[..]).read_to_end(&mut v).ok()?;
            v
        }
        Some([0x78, _]) => {
            let mut v = Vec::new();
            flate2::read::ZlibDecoder::new(&raw[..]).read_to_end(&mut v).ok()?;
            v
        }
        _ => raw,
    };
    let mut r = Reader { b: &data, i: 0, depth: 0 };
    if r.u8()? != 10 {
        return None;
    }
    r.string()?;
    r.payload(10)
}

/// What the seed map needs from a world save.
#[derive(Clone, Debug, Default)]
pub struct WorldInfo {
    pub folder: PathBuf,
    pub name: String,
    pub seed: Option<i64>,
    /// Game version that last saved the world (e.g. "1.20.4"), when recorded.
    pub version: Option<String>,
    pub last_played: i64,
    /// Last player position (x, y, z) and dimension (0 overworld, -1 nether, 1 end).
    pub player: Option<([f64; 3], i32)>,
}

fn dim_of(t: Option<&Tag>) -> i32 {
    match t {
        Some(Tag::Str(s)) => {
            if s.ends_with("the_nether") {
                -1
            } else if s.ends_with("the_end") {
                1
            } else {
                0
            }
        }
        Some(t) => t.as_i64().map(|v| v.clamp(-1, 1) as i32).unwrap_or(0),
        None => 0,
    }
}

fn player_of(p: &Tag) -> Option<([f64; 3], i32)> {
    let Some(Tag::List(pos)) = p.get("Pos") else {
        return None;
    };
    if pos.len() < 3 {
        return None;
    }
    let xyz = [pos[0].as_f64()?, pos[1].as_f64()?, pos[2].as_f64()?];
    Some((xyz, dim_of(p.get("Dimension"))))
}

fn newest_dat(dirs: &[PathBuf]) -> Option<PathBuf> {
    dirs.iter()
        .filter_map(|d| std::fs::read_dir(d).ok())
        .flat_map(|rd| rd.flatten())
        .filter(|e| e.path().extension().map(|x| x == "dat").unwrap_or(false))
        .filter_map(|e| Some((e.metadata().ok()?.modified().ok()?, e.path())))
        .max_by_key(|(t, _)| *t)
        .map(|(_, p)| p)
}

/// Reads `level.dat` of a world folder (and per-player data when the level file has no player).
pub fn world_info(folder: &Path) -> Option<WorldInfo> {
    let root = read(&folder.join("level.dat")).or_else(|| read(&folder.join("level.dat_old")))?;
    let data = root.get("Data").unwrap_or(&root);
    let seed = data
        .path(&["WorldGenSettings", "seed"])
        .and_then(Tag::as_i64)
        .or_else(|| data.get("RandomSeed").and_then(Tag::as_i64))
        .or_else(|| {
            // Newer versions may keep generation settings in their own file under data/.
            let d = folder.join("data");
            [d.join("minecraft").join("world_gen_settings.dat"), d.join("world_gen_settings.dat")]
                .iter()
                .find_map(|p| read(p))
                .and_then(|t| t.find_i64("seed"))
        });
    let version = data.path(&["Version", "Name"]).and_then(Tag::as_str).map(str::to_string);
    let last_played = data.get("LastPlayed").and_then(Tag::as_i64).unwrap_or_else(|| {
        std::fs::metadata(folder.join("level.dat"))
            .and_then(|m| m.modified())
            .ok()
            .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
            .map(|d| d.as_millis() as i64)
            .unwrap_or(0)
    });
    let player = data.get("Player").and_then(player_of).or_else(|| {
        let dirs = [folder.join("playerdata"), folder.join("players").join("data"), folder.join("players")];
        newest_dat(&dirs).and_then(|p| read(&p)).and_then(|t| player_of(&t))
    });
    let name = data
        .get("LevelName")
        .and_then(Tag::as_str)
        .map(str::to_string)
        .unwrap_or_else(|| folder.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default());
    Some(WorldInfo { folder: folder.to_path_buf(), name, seed, version, last_played, player })
}

/// All worlds of an instance, most recently played first.
pub fn instance_worlds(instance_dir: &Path) -> Vec<WorldInfo> {
    let mut v: Vec<WorldInfo> = std::fs::read_dir(instance_dir.join("saves"))
        .map(|rd| rd.flatten().filter(|e| e.path().is_dir()).filter_map(|e| world_info(&e.path())).collect())
        .unwrap_or_default();
    v.sort_by_key(|w| std::cmp::Reverse(w.last_played));
    v
}

#[cfg(test)]
mod tests {
    use super::*;

    fn s(b: &mut Vec<u8>, x: &str) {
        b.extend((x.len() as u16).to_be_bytes());
        b.extend(x.as_bytes());
    }

    #[test]
    fn parse_level() {
        // { Data: { WorldGenSettings: { seed: 42L }, Player: { Pos: [1.5d, 64d, -3d] } } }
        let mut b = vec![10];
        s(&mut b, "");
        b.push(10);
        s(&mut b, "Data");
        b.push(10);
        s(&mut b, "WorldGenSettings");
        b.push(4);
        s(&mut b, "seed");
        b.extend(42i64.to_be_bytes());
        b.push(0);
        b.push(10);
        s(&mut b, "Player");
        b.push(9);
        s(&mut b, "Pos");
        b.push(6);
        b.extend(3i32.to_be_bytes());
        for d in [1.5f64, 64.0, -3.0] {
            b.extend(d.to_bits().to_be_bytes());
        }
        b.push(0);
        b.extend([0, 0]);
        let dir = std::env::temp_dir().join(format!("nbt_test_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("level.dat"), &b).unwrap();
        let w = world_info(&dir).unwrap();
        assert_eq!(w.seed, Some(42));
        assert_eq!(w.player.unwrap().0, [1.5, 64.0, -3.0]);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
