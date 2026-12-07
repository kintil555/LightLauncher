//! Reads name / description / icon from installed mods (fabric, quilt, forge, neoforge),
//! resource packs and shader packs (zip files or plain folders).
use serde_json::Value;
use std::fs::File;
use std::io::Read;
use std::path::{Path, PathBuf};

#[derive(Clone, Default)]
pub struct Meta {
    pub name: String,
    pub desc: String,
}

enum Src {
    Zip(zip::ZipArchive<File>),
    Dir(PathBuf),
}

impl Src {
    fn open(p: &Path) -> Option<Src> {
        if p.is_dir() {
            Some(Src::Dir(p.to_path_buf()))
        } else {
            zip::ZipArchive::new(File::open(p).ok()?).ok().map(Src::Zip)
        }
    }

    fn read(&mut self, name: &str) -> Option<Vec<u8>> {
        let name = name.trim_start_matches('/');
        let mut buf = Vec::new();
        match self {
            Src::Zip(z) => {
                let f = z.by_name(name).ok()?;
                f.take(4_000_000).read_to_end(&mut buf).ok()?;
            }
            Src::Dir(d) => {
                if name.contains("..") {
                    return None;
                }
                File::open(d.join(name)).ok()?.take(4_000_000).read_to_end(&mut buf).ok()?;
            }
        }
        Some(buf)
    }

    fn has(&mut self, name: &str) -> bool {
        match self {
            Src::Zip(z) => z.by_name(name).is_ok(),
            Src::Dir(d) => d.join(name).exists(),
        }
    }
}

fn clean(s: &str) -> String {
    let mut out = String::new();
    let mut skip = false;
    for c in s.chars() {
        if skip {
            skip = false;
            continue;
        }
        if c == '§' {
            skip = true;
            continue;
        }
        out.push(c);
    }
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn stem(p: &Path) -> String {
    p.file_stem().and_then(|s| s.to_str()).unwrap_or("?").to_string()
}

/// Value of `key = "..."` / `'...'` / `'''...'''` in a mods.toml (first match outside comments).
fn toml_str(src: &str, key: &str) -> Option<String> {
    let mut off = 0usize;
    for line in src.split_inclusive('\n') {
        let t = line.trim_start();
        let start = off;
        off += line.len();
        if !t.starts_with(key) {
            continue;
        }
        let rest = t[key.len()..].trim_start();
        let Some(rest) = rest.strip_prefix('=') else { continue };
        let rest = rest.trim_start();
        // position of `rest` inside `src`
        let rest_at = start + (line.len() - rest.len());
        let tail = &src[rest_at..];
        for q in ["'''", "\"\"\""] {
            if let Some(body) = tail.strip_prefix(q) {
                return body.find(q).map(|e| body[..e].to_string());
            }
        }
        for q in ['"', '\''] {
            if let Some(body) = tail.strip_prefix(q) {
                return body.find(q).map(|e| body[..e].to_string());
            }
        }
    }
    None
}

fn json_icon(v: &Value) -> Option<String> {
    match v {
        Value::String(s) => Some(s.clone()),
        Value::Object(m) => m
            .iter()
            .filter_map(|(k, v)| Some((k.parse::<u32>().unwrap_or(0), v.as_str()?.to_string())))
            .max_by_key(|(k, _)| *k)
            .map(|(_, v)| v),
        _ => None,
    }
}

fn mcmeta_desc(v: &Value) -> String {
    match v {
        Value::String(s) => s.clone(),
        Value::Object(_) => {
            let mut s = v["text"].as_str().unwrap_or("").to_string();
            if let Some(extra) = v["extra"].as_array() {
                for e in extra {
                    s.push_str(&mcmeta_desc(e));
                }
            }
            s
        }
        Value::Array(a) => a.iter().map(mcmeta_desc).collect::<Vec<_>>().join(""),
        _ => String::new(),
    }
}

fn parse(src: &mut Src, path: &Path, kind: &str) -> (Meta, Option<String>) {
    let mut meta = Meta { name: stem(path), desc: String::new() };
    let mut icon: Option<String> = None;
    let text = |b: Vec<u8>| String::from_utf8_lossy(&b).trim_start_matches('\u{feff}').to_string();

    if let Some(j) = src.read("fabric.mod.json").and_then(|b| serde_json::from_str::<Value>(&text(b)).ok()) {
        if let Some(n) = j["name"].as_str() {
            meta.name = n.to_string();
        }
        meta.desc = j["description"].as_str().unwrap_or("").to_string();
        icon = json_icon(&j["icon"]);
    } else if let Some(j) = src.read("quilt.mod.json").and_then(|b| serde_json::from_str::<Value>(&text(b)).ok()) {
        let m = &j["quilt_loader"]["metadata"];
        if let Some(n) = m["name"].as_str() {
            meta.name = n.to_string();
        }
        meta.desc = m["description"].as_str().unwrap_or("").to_string();
        icon = json_icon(&m["icon"]);
    } else if let Some(t) = src
        .read("META-INF/neoforge.mods.toml")
        .or_else(|| src.read("META-INF/mods.toml"))
        .map(text)
    {
        if let Some(n) = toml_str(&t, "displayName") {
            meta.name = n;
        }
        meta.desc = toml_str(&t, "description").unwrap_or_default();
        icon = toml_str(&t, "logoFile");
    } else if let Some(j) = src.read("pack.mcmeta").and_then(|b| serde_json::from_str::<Value>(&text(b)).ok()) {
        meta.desc = mcmeta_desc(&j["pack"]["description"]);
        icon = Some("pack.png".into());
    }
    if meta.desc.is_empty() && kind == "shaderpacks" {
        meta.desc = "Shader pack".into();
    }
    if icon.is_none() && src.has("pack.png") {
        icon = Some("pack.png".into());
    }
    meta.name = clean(&meta.name);
    meta.desc = clean(&meta.desc);
    if meta.name.is_empty() {
        meta.name = stem(path);
    }
    (meta, icon)
}

/// `kind` is the instance sub folder: "mods", "resourcepacks" or "shaderpacks".
pub fn read(path: &Path, kind: &str) -> Meta {
    match Src::open(path) {
        Some(mut s) => parse(&mut s, path, kind).0,
        None => Meta { name: stem(path), desc: String::new() },
    }
}

pub fn icon_bytes(path: &Path, kind: &str) -> Result<Vec<u8>, String> {
    let mut s = Src::open(path).ok_or("cannot open")?;
    let (_, icon) = parse(&mut s, path, kind);
    let icon = icon.ok_or("no icon")?;
    s.read(&icon).ok_or_else(|| "icon missing".to_string())
}
