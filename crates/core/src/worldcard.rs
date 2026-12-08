//! WorldCard: one file that is a PNG picture of a world and, at the same time, a ZIP of that world.
//! Layout and rules are specified in `docs/WORLDCARD.md`.
//!
//! `PNG signature | IHDR | IDAT.. | mcWd { ZIP archive } | IEND`
//!
//! The archive sits in a private ancillary chunk, so image viewers skip it. Its offsets are
//! absolute file offsets, and its archive comment covers the bytes that follow it (chunk CRC and
//! IEND), so ZIP tools read the same file without repair.
use crate::{nbt, thumb};
use std::fs::File;
use std::io::{BufReader, BufWriter, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipWriter};

pub const CHUNK: [u8; 4] = *b"mcWd";
/// Largest data length the PNG specification allows for one chunk.
const MAX_CHUNK: u64 = (1 << 31) - 1;
const IEND: [u8; 12] = [0, 0, 0, 0, b'I', b'E', b'N', b'D', 0xAE, 0x42, 0x60, 0x82];
/// Bytes after the archive: chunk CRC + IEND.
const TAIL: usize = 4 + IEND.len();

const MAP_W: usize = 320;
const MAP_H: usize = 180;
/// Card pixels per map pixel.
const ZOOM: usize = 2;
const CARD_W: usize = MAP_W * ZOOM;
const CARD_H: usize = MAP_H * ZOOM;
const ICON: usize = 128;

fn err(e: impl std::fmt::Display) -> String {
    e.to_string()
}

/// RGB canvas of `CARD_W * CARD_H`.
struct Canvas(Vec<u8>);

impl Canvas {
    fn set(&mut self, x: usize, y: usize, c: [u8; 3]) {
        if x < CARD_W && y < CARD_H {
            let i = (y * CARD_W + x) * 3;
            self.0[i..i + 3].copy_from_slice(&c);
        }
    }

    fn fill(&mut self, x: usize, y: usize, w: usize, h: usize, c: [u8; 3]) {
        for j in y..y + h {
            for i in x..x + w {
                self.set(i, j, c);
            }
        }
    }
}

/// The world's `icon.png` as (width, height, RGBA).
fn icon(world: &Path) -> Option<(usize, usize, Vec<u8>)> {
    let file = File::open(world.join("icon.png")).ok()?;
    let mut dec = png::Decoder::new_with_limits(BufReader::new(file), png::Limits { bytes: 4 << 20 });
    dec.set_transformations(png::Transformations::normalize_to_color8());
    let mut reader = dec.read_info().ok()?;
    let mut buf = vec![0; reader.output_buffer_size().filter(|n| *n <= 4 << 20)?];
    let info = reader.next_frame(&mut buf).ok()?;
    let step = info.color_type.samples();
    let rgba = buf[..info.buffer_size()]
        .chunks_exact(step)
        .flat_map(|p| match step {
            1 => [p[0], p[0], p[0], 255],
            2 => [p[0], p[0], p[0], p[1]],
            3 => [p[0], p[1], p[2], 255],
            _ => [p[0], p[1], p[2], p[3]],
        })
        .collect();
    Some((info.width as usize, info.height as usize, rgba))
}

/// Thumbnail: biome map around the player, plus the in-game world icon.
fn card(world: &Path, instance_version: &str) -> Canvas {
    let mut c = Canvas(vec![0; CARD_W * CARD_H * 3]);
    let map = nbt::world_info(world).and_then(|w| thumb::world_map(&w, instance_version, MAP_W, MAP_H));
    match &map {
        Some(m) => {
            for (i, p) in m.rgb.chunks_exact(3).enumerate() {
                c.fill(i % MAP_W * ZOOM, i / MAP_W * ZOOM, ZOOM, ZOOM, [p[0], p[1], p[2]]);
            }
            // marker: player (or spawn) position
            c.fill(CARD_W / 2 - 6, CARD_H / 2 - 6, 12, 12, [255, 255, 255]);
            c.fill(CARD_W / 2 - 4, CARD_H / 2 - 4, 8, 8, [16, 185, 129]);
        }
        // no seed: dark emerald checkerboard
        None => {
            for y in (0..CARD_H).step_by(40) {
                for x in (0..CARD_W).step_by(40) {
                    let k = if (x + y) / 40 % 2 == 0 { [18, 48, 38] } else { [22, 58, 46] };
                    c.fill(x, y, 40, 40, k);
                }
            }
        }
    }
    if let Some((w, h, rgba)) = icon(world) {
        // bottom-left over a map, centred when there is no map
        let (ox, oy) = if map.is_some() { (16, CARD_H - ICON - 16) } else { ((CARD_W - ICON) / 2, (CARD_H - ICON) / 2) };
        c.fill(ox - 4, oy - 4, ICON + 8, ICON + 8, [255, 255, 255]);
        for y in 0..ICON {
            for x in 0..ICON {
                let i = (y * h / ICON * w + x * w / ICON) * 4;
                let a = u16::from(rgba[i + 3]);
                let px = [0, 1, 2].map(|k| ((u16::from(rgba[i + k]) * a + 255 * (255 - a)) / 255) as u8);
                c.set(ox + x, oy + y, px);
            }
        }
    }
    c
}

/// The card as PNG bytes without the closing IEND chunk.
fn png_head(c: &Canvas) -> Result<Vec<u8>, String> {
    let mut out = Vec::new();
    let mut enc = png::Encoder::new(&mut out, CARD_W as u32, CARD_H as u32);
    enc.set_color(png::ColorType::Rgb);
    enc.set_depth(png::BitDepth::Eight);
    let mut w = enc.write_header().map_err(err)?;
    w.write_image_data(&c.0).map_err(err)?;
    w.finish().map_err(err)?;
    if !out.ends_with(&IEND) {
        return Err("PNG encoder did not end with IEND".into());
    }
    out.truncate(out.len() - IEND.len());
    Ok(out)
}

/// Files and folders of the world as (path on disk, name in the archive, is folder).
fn walk(dir: &Path, prefix: &str, out: &mut Vec<(PathBuf, String, bool)>) -> Result<(), String> {
    let mut entries: Vec<_> = std::fs::read_dir(dir).map_err(err)?.collect::<Result<_, _>>().map_err(err)?;
    entries.sort_by_key(|e| e.file_name());
    for e in entries {
        let raw = e.file_name();
        let name = raw.to_str().ok_or_else(|| format!("File name is not valid Unicode: {}", e.path().display()))?;
        let kind = e.file_type().map_err(err)?;
        let path = format!("{prefix}/{name}");
        // symlinks could pull files from outside the world; session.lock is held by a running game
        if kind.is_symlink() || name == "session.lock" {
            continue;
        }
        if kind.is_dir() {
            out.push((e.path(), path.clone(), true));
            walk(&e.path(), &path, out)?;
        } else {
            out.push((e.path(), path, false));
        }
    }
    Ok(())
}

fn write_card(world: &Path, root: &str, head: &[u8], file: File) -> Result<(), String> {
    let mut entries = Vec::new();
    walk(world, root, &mut entries)?;
    let mut out = BufWriter::new(file);
    out.write_all(head).map_err(err)?;
    out.write_all(&[0; 4]).map_err(err)?; // chunk length, patched below
    out.write_all(&CHUNK).map_err(err)?;
    let start = head.len() as u64 + 8;

    // The writer starts at `start`, so every offset it records is a real file offset.
    let mut zip = ZipWriter::new(out);
    zip.set_raw_comment(Box::new([0u8; TAIL]));
    for (path, name, is_dir) in entries {
        if is_dir {
            zip.add_directory(name, SimpleFileOptions::default()).map_err(err)?;
            continue;
        }
        // .dat (gzip) and .png are already compressed. Region files (.mca/.mcc/.mcr) are not stored:
        // their chunks are zlib data, but every chunk is padded to 4 KiB sectors and the padding
        // deflates to almost nothing, so Deflate shrinks them a lot.
        let packed = [".dat", ".dat_old", ".png"].iter().any(|x| name.ends_with(x));
        let opts = if packed {
            SimpleFileOptions::default().compression_method(CompressionMethod::Stored)
        } else {
            SimpleFileOptions::default().compression_method(CompressionMethod::Deflated).compression_level(Some(9))
        };
        zip.start_file(name, opts).map_err(err)?;
        std::io::copy(&mut File::open(&path).map_err(|e| format!("{}: {e}", path.display()))?, &mut zip).map_err(err)?;
    }
    let mut out = zip.finish().map_err(err)?;
    out.flush().map_err(err)?;
    let mut file = out.into_inner().map_err(err)?;

    // Drop the comment placeholder: the CRC and IEND written next become the comment.
    let end = file.stream_position().map_err(err)? - TAIL as u64;
    file.set_len(end).map_err(err)?;
    let len = u32::try_from(end - start).ok().filter(|n| u64::from(*n) <= MAX_CHUNK).ok_or("World is larger than 2 GB, which does not fit in a PNG")?;
    file.seek(SeekFrom::Start(head.len() as u64)).map_err(err)?;
    file.write_all(&len.to_be_bytes()).map_err(err)?;
    // CRC covers chunk type + data
    let mut crc = flate2::Crc::new();
    let mut buf = vec![0; 64 * 1024];
    loop {
        let n = file.read(&mut buf).map_err(err)?;
        if n == 0 {
            break;
        }
        crc.update(&buf[..n]);
    }
    file.write_all(&crc.sum().to_be_bytes()).map_err(err)?;
    file.write_all(&IEND).map_err(err)?;
    file.sync_all().map_err(err)
}

/// Exports the world folder `world` to the WorldCard `dest`. `dest` is only replaced on success.
pub fn export(world: &Path, instance_version: &str, dest: &Path) -> Result<(), String> {
    if !world.join("level.dat").is_file() {
        return Err("Not a world folder (level.dat is missing)".into());
    }
    let root = world.file_name().and_then(|n| n.to_str()).ok_or("World folder name is not valid Unicode")?;
    let parent = dest.parent().filter(|p| !p.as_os_str().is_empty()).unwrap_or(Path::new("."));
    if parent.canonicalize().map_err(err)?.starts_with(world.canonicalize().map_err(err)?) {
        return Err("Save the file outside the world folder".into());
    }
    let head = png_head(&card(world, instance_version))?;
    let mut part = dest.as_os_str().to_owned();
    part.push(".part");
    let part = PathBuf::from(part);
    let file = std::fs::OpenOptions::new().read(true).write(true).create(true).truncate(true).open(&part).map_err(err)?;
    let result = write_card(world, root, &head, file).and_then(|()| std::fs::rename(&part, dest).map_err(err));
    if result.is_err() {
        let _ = std::fs::remove_file(&part);
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp(tag: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("ll_card_{tag}_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    /// level.dat { Data: { RandomSeed: 42L } }
    fn level() -> Vec<u8> {
        let mut b = vec![10, 0, 0, 10, 0, 4];
        b.extend(b"Data");
        b.extend([4, 0, 10]);
        b.extend(b"RandomSeed");
        b.extend(42i64.to_be_bytes());
        b.extend([0, 0]);
        b
    }

    /// Walks the chunk list, checking every CRC.
    fn chunks(b: &[u8]) -> Vec<[u8; 4]> {
        assert_eq!(&b[..8], b"\x89PNG\r\n\x1a\n");
        let (mut i, mut out) = (8, Vec::new());
        while i < b.len() {
            let n = u32::from_be_bytes(b[i..i + 4].try_into().unwrap()) as usize;
            let mut crc = flate2::Crc::new();
            crc.update(&b[i + 4..i + 8 + n]);
            assert_eq!(crc.sum().to_be_bytes(), b[i + 8 + n..i + 12 + n]);
            out.push(b[i + 4..i + 8].try_into().unwrap());
            i += 12 + n;
        }
        out
    }

    #[test]
    fn card_is_png_and_zip() {
        let dir = temp("ok");
        let world = dir.join("My World");
        std::fs::create_dir_all(world.join("region")).unwrap();
        std::fs::create_dir_all(world.join("datapacks")).unwrap();
        std::fs::write(world.join("level.dat"), level()).unwrap();
        std::fs::write(world.join("session.lock"), b"x").unwrap();
        let region: Vec<u8> = (0..100_000u32).map(|i| (i % 251) as u8).collect();
        std::fs::write(world.join("region").join("r.0.0.mca"), &region).unwrap();
        let dest = dir.join("card.png");
        export(&world, "1.20.1", &dest).unwrap();

        let bytes = std::fs::read(&dest).unwrap();
        let c = chunks(&bytes);
        assert_eq!(c.first(), Some(b"IHDR"));
        assert_eq!(&c[c.len() - 2..], &[CHUNK, *b"IEND"]);
        let mut r = png::Decoder::new(std::io::Cursor::new(&bytes)).read_info().unwrap();
        let mut px = vec![0; r.output_buffer_size().unwrap()];
        let info = r.next_frame(&mut px).unwrap();
        assert_eq!((info.width, info.height), (640, 360));

        let mut zip = zip::ZipArchive::new(std::io::Cursor::new(&bytes)).unwrap();
        let mut got = Vec::new();
        zip.by_name("My World/region/r.0.0.mca").unwrap().read_to_end(&mut got).unwrap();
        assert_eq!(got, region);
        assert!(zip.by_name("My World/level.dat").is_ok());
        assert!(zip.by_name("My World/datapacks/").is_ok());
        assert!(zip.by_name("My World/session.lock").is_err());
        assert!(!dir.join("card.png.part").exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn rejects_bad_input_and_keeps_existing_file() {
        let dir = temp("bad");
        let world = dir.join("w");
        std::fs::create_dir_all(&world).unwrap();
        let dest = dir.join("card.png");
        std::fs::write(&dest, b"old").unwrap();
        assert!(export(&world, "1.20.1", &dest).is_err()); // no level.dat
        std::fs::write(world.join("level.dat"), level()).unwrap();
        assert!(export(&world, "1.20.1", &world.join("inside.png")).is_err());
        assert_eq!(std::fs::read(&dest).unwrap(), b"old");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
