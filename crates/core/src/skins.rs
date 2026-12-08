//! Saved skin presets + Mojang skin API (UI-free; ported from the egui skins tab).
use crate::store;
use base64::Engine;
use serde::{Deserialize, Serialize};
use std::io::{Read, Write};
use std::time::Duration;

const PROFILE_URL: &str = "https://api.minecraftservices.com/minecraft/profile";
const SKINS_URL: &str = "https://api.minecraftservices.com/minecraft/profile/skins";
const CAPE_URL: &str = "https://api.minecraftservices.com/minecraft/profile/capes/active";

#[derive(Serialize, Deserialize, Clone)]
pub struct Entry {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub slim: bool,
    /// Mojang cape id (must be owned by the signed-in account to be applied)
    #[serde(default)]
    pub cape: Option<String>,
}

#[derive(Serialize, Deserialize, Default, Clone)]
pub struct Saved {
    #[serde(default)]
    pub selected: Option<String>,
    #[serde(default)]
    pub skins: Vec<Entry>,
    /// Account UUIDs whose current skin was already auto-imported
    #[serde(default)]
    pub imported: Vec<String>,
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
fn b64(b: &[u8]) -> String {
    base64::engine::general_purpose::STANDARD.encode(b)
}

pub fn load() -> Saved {
    let mut s: Saved = std::fs::read_to_string(index_path()).ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default();
    let ok = s.selected.as_ref().map(|id| s.skins.iter().any(|e| &e.id == id)).unwrap_or(false);
    if !ok {
        s.selected = s.skins.first().map(|e| e.id.clone());
    }
    s
}

fn save(s: &Saved) -> Result<(), String> {
    std::fs::create_dir_all(dir()).map_err(|e| e.to_string())?;
    let j = serde_json::to_string_pretty(s).map_err(|e| e.to_string())?;
    std::fs::write(index_path(), j).map_err(|e| format!("Could not save skins: {e}"))
}

/// Skin texture as a `data:` URL.
pub fn skin_data_url(id: &str) -> Result<String, String> {
    let b = std::fs::read(skin_path(id)).map_err(|e| format!("Skin file missing: {e}"))?;
    Ok(format!("data:image/png;base64,{}", b64(&b)))
}

fn check_png(png: &[u8]) -> Result<(), String> {
    // 64x64 (modern) or 64x32 (legacy) PNG
    if png.len() < 24 || &png[..8] != b"\x89PNG\r\n\x1a\n" {
        return Err("Not a PNG file".into());
    }
    let w = u32::from_be_bytes([png[16], png[17], png[18], png[19]]);
    let h = u32::from_be_bytes([png[20], png[21], png[22], png[23]]);
    if w != 64 || !(h == 64 || h == 32) {
        return Err(format!("Skin must be 64x64 or 64x32 pixels (this one is {w}x{h})"));
    }
    Ok(())
}

/// Adds (`id` = None) or updates a preset. `png_b64` = new texture (base64, no prefix), required when adding.
pub fn upsert(id: Option<String>, name: String, slim: bool, cape: Option<String>, png_b64: Option<String>) -> Result<Saved, String> {
    let mut s = load();
    let png = match png_b64 {
        Some(p) => {
            let b = base64::engine::general_purpose::STANDARD.decode(p.trim()).map_err(|e| e.to_string())?;
            check_png(&b)?;
            Some(b)
        }
        None => None,
    };
    let name = if name.trim().is_empty() { "Skin".to_string() } else { name.trim().to_string() };
    match id {
        Some(id) => {
            let e = s.skins.iter_mut().find(|e| e.id == id).ok_or("Skin not found")?;
            e.name = name;
            e.slim = slim;
            e.cape = cape;
            if let Some(b) = png {
                std::fs::create_dir_all(dir()).map_err(|e| e.to_string())?;
                std::fs::write(skin_path(&id), b).map_err(|e| e.to_string())?;
            }
        }
        None => {
            let b = png.ok_or("Choose a texture first")?;
            let id = new_id();
            std::fs::create_dir_all(dir()).map_err(|e| e.to_string())?;
            std::fs::write(skin_path(&id), b).map_err(|e| format!("Could not save skin: {e}"))?;
            s.skins.push(Entry { id: id.clone(), name, slim, cape });
            s.selected = Some(id);
        }
    }
    save(&s)?;
    Ok(s)
}

pub fn delete(id: &str) -> Result<Saved, String> {
    let mut s = load();
    s.skins.retain(|e| e.id != id);
    let _ = std::fs::remove_file(skin_path(id));
    if s.selected.as_deref() == Some(id) {
        s.selected = s.skins.first().map(|e| e.id.clone());
    }
    save(&s)?;
    Ok(s)
}

pub fn select(id: &str) -> Result<Saved, String> {
    let mut s = load();
    if s.skins.iter().any(|e| e.id == id) {
        s.selected = Some(id.to_string());
        save(&s)?;
    }
    Ok(s)
}

// ---------- Mojang API ----------

fn agent() -> ureq::Agent {
    ureq::AgentBuilder::new().user_agent("EmeraldLauncher").timeout(Duration::from_secs(25)).build()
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

#[derive(Serialize)]
pub struct Cape {
    pub id: String,
    pub alias: String,
    pub active: bool,
    pub png: String,
}

#[derive(Serialize)]
pub struct Profile {
    /// `data:` URL of the account's current skin
    pub skin: Option<String>,
    pub slim: bool,
    pub capes: Vec<Cape>,
}

pub fn fetch_profile(token: &str) -> Result<Profile, String> {
    let r = agent().get(PROFILE_URL).set("Authorization", &format!("Bearer {token}")).call().map_err(err_text)?;
    let j: serde_json::Value = r.into_json().map_err(|e| e.to_string())?;
    let (mut skin, mut slim) = (None, false);
    if let Some(arr) = j["skins"].as_array() {
        if let Some(s) = arr.iter().find(|s| s["state"] == "ACTIVE").or(arr.first()) {
            if let Some(u) = s["url"].as_str() {
                slim = s["variant"].as_str().map(|v| v.eq_ignore_ascii_case("slim")).unwrap_or(false);
                skin = get_bytes(u).ok().map(|b| format!("data:image/png;base64,{}", b64(&b)));
            }
        }
    }
    let mut capes = Vec::new();
    for c in j["capes"].as_array().into_iter().flatten() {
        let (Some(id), Some(url)) = (c["id"].as_str(), c["url"].as_str()) else { continue };
        if let Ok(png) = get_bytes(url) {
            capes.push(Cape {
                id: id.to_string(),
                alias: c["alias"].as_str().unwrap_or("Cape").to_string(),
                active: c["state"] == "ACTIVE",
                png: format!("data:image/png;base64,{}", b64(&png)),
            });
        }
    }
    Ok(Profile { skin, slim, capes })
}

/// Saves the account's current skin as a preset (once per account uuid when `uuid` is given).
pub fn import_data_url(name: &str, data_url: &str, slim: bool, cape: Option<String>, uuid: Option<String>) -> Result<Saved, String> {
    let b = data_url.split_once(',').map(|x| x.1).ok_or("Bad skin data")?;
    upsert(None, name.to_string(), slim, cape, Some(b.to_string()))?;
    let mut s = load();
    if let Some(u) = uuid {
        if !s.imported.contains(&u) {
            s.imported.push(u);
        }
    }
    save(&s)?;
    Ok(s)
}

/// Remembers that this account's skin was looked at, without importing it.
pub fn mark_imported(uuid: &str) -> Result<Saved, String> {
    let mut s = load();
    if !s.imported.iter().any(|u| u == uuid) {
        s.imported.push(uuid.to_string());
        save(&s)?;
    }
    Ok(s)
}

fn upload_skin(token: &str, png: &[u8], slim: bool) -> Result<(), String> {
    let b = "----EmeraldLauncherBoundary7MA4YWxkTrZu0gW";
    let mut body: Vec<u8> = Vec::with_capacity(png.len() + 400);
    let variant = if slim { "slim" } else { "classic" };
    write!(body, "--{b}\r\nContent-Disposition: form-data; name=\"variant\"\r\n\r\n{variant}\r\n").map_err(|e| e.to_string())?;
    write!(body, "--{b}\r\nContent-Disposition: form-data; name=\"file\"; filename=\"skin.png\"\r\nContent-Type: image/png\r\n\r\n").map_err(|e| e.to_string())?;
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

/// Uploads the preset to the account; the cape is only set when `owned_capes` contains it.
pub fn apply(token: &str, id: &str, owned_capes: &[String]) -> Result<(), String> {
    let s = load();
    let e = s.skins.iter().find(|e| e.id == id).cloned().ok_or("Skin not found")?;
    let png = std::fs::read(skin_path(id)).map_err(|_| "Skin file missing".to_string())?;
    let cape = e.cape.clone().filter(|c| owned_capes.contains(c));
    upload_skin(token, &png, e.slim)?;
    set_cape(token, cape.as_deref())
}
