//! Central config for credentials: Microsoft OAuth client ID and CurseForge API key.
//!
//! Lookup order (first non-empty wins):
//!   1. env var            `LIGHTLAUNCHER_CLIENT_ID` / `LIGHTLAUNCHER_CF_KEY`
//!   2. user config        `<data dir>/LightLauncher/config.json`   (written by the in-app fields)
//!   3. portable config    `lightlauncher.config.json` next to the executable or in the working dir
//!   4. legacy files       `client_id.txt` / `curseforge_key.txt` in the data dir
//!   5. constants `MICROSOFT_CLIENT_ID` / `CURSEFORGE_API_KEY` below (last fallback)
//!   4b. build-time default `LIGHTLAUNCHER_DEFAULT_CLIENT_ID` / `LIGHTLAUNCHER_DEFAULT_CF_KEY`
//!      (set while running `cargo build`, embedded in the binary like the Modrinth App does)
use crate::store;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

// ---- Fill these in yourself (like `MICROSOFT_CLIENT_ID` in Modrinth's minecraft_auth.rs) ----
/// Azure "Application (client) ID" (GUID) approved by Mojang. Empty = not set.
pub const MICROSOFT_CLIENT_ID: &str = "00000000402b5328";
/// CurseForge API key from https://console.curseforge.com. Empty = not set.
pub const CURSEFORGE_API_KEY: &str = "$2a$10$.4F3jIbmUyXZPWC/svOhxe8RzDCGevs4.qHN0boRL7tbGd6lOBu1m";
// Don't commit real values if the repo is public; use env / config.json / build-time vars instead.
// -------------------------------------------------------------------------------------------

pub const ENV_CLIENT_ID: &str = "LIGHTLAUNCHER_CLIENT_ID";
pub const ENV_CF_KEY: &str = "LIGHTLAUNCHER_CF_KEY";
pub const PORTABLE_NAME: &str = "lightlauncher.config.json";

const BUILD_CLIENT_ID: Option<&str> = option_env!("LIGHTLAUNCHER_DEFAULT_CLIENT_ID");
const BUILD_CF_KEY: Option<&str> = option_env!("LIGHTLAUNCHER_DEFAULT_CF_KEY");

#[derive(Serialize, Deserialize, Default, Clone)]
pub struct Config {
    /// Azure "Application (client) ID" approved by Mojang (aka.ms/mce-reviewappid).
    #[serde(default)]
    pub microsoft_client_id: String,
    /// Free key from https://console.curseforge.com (only for CurseForge packs).
    #[serde(default)]
    pub curseforge_api_key: String,
}

/// `<data dir>/LightLauncher/config.json`
pub fn user_path() -> PathBuf {
    store::root().join("config.json")
}

/// Portable config candidates: next to the executable, then the working directory.
fn portable_paths() -> Vec<PathBuf> {
    let mut v = Vec::new();
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            v.push(dir.join(PORTABLE_NAME));
        }
    }
    v.push(PathBuf::from(PORTABLE_NAME));
    v
}

fn read(p: &PathBuf) -> Option<Config> {
    std::fs::read_to_string(p).ok().and_then(|s| serde_json::from_str(&s).ok())
}

fn clean(s: &str) -> Option<String> {
    let t = s.trim();
    (!t.is_empty()).then(|| t.to_string())
}

fn env(name: &str) -> Option<String> {
    std::env::var(name).ok().and_then(|v| clean(&v))
}

fn legacy(name: &str) -> Option<String> {
    std::fs::read_to_string(store::root().join(name)).ok().and_then(|s| clean(&s))
}

fn resolve(
    env_name: &str,
    pick: fn(&Config) -> &String,
    legacy_name: &str,
    build: Option<&str>,
    constant: &str,
) -> String {
    if let Some(v) = env(env_name) {
        return v;
    }
    if let Some(v) = read(&user_path()).and_then(|c| clean(pick(&c))) {
        return v;
    }
    for p in portable_paths() {
        if let Some(v) = read(&p).and_then(|c| clean(pick(&c))) {
            return v;
        }
    }
    if let Some(v) = legacy(legacy_name) {
        return v;
    }
    build.and_then(clean).or_else(|| clean(constant)).unwrap_or_default()
}

pub fn client_id() -> String {
    resolve(ENV_CLIENT_ID, |c| &c.microsoft_client_id, "client_id.txt", BUILD_CLIENT_ID, MICROSOFT_CLIENT_ID)
}

pub fn curseforge_key() -> String {
    resolve(ENV_CF_KEY, |c| &c.curseforge_api_key, "curseforge_key.txt", BUILD_CF_KEY, CURSEFORGE_API_KEY)
}

pub fn client_id_from_env() -> bool {
    env(ENV_CLIENT_ID).is_some()
}

pub fn curseforge_key_from_env() -> bool {
    env(ENV_CF_KEY).is_some()
}

fn update(f: impl FnOnce(&mut Config)) {
    let mut c = read(&user_path()).unwrap_or_default();
    f(&mut c);
    let _ = std::fs::create_dir_all(store::root());
    if let Ok(s) = serde_json::to_string_pretty(&c) {
        let _ = std::fs::write(user_path(), s);
    }
}

pub fn save_client_id(id: &str) {
    update(|c| c.microsoft_client_id = id.trim().to_string());
}

pub fn save_curseforge_key(k: &str) {
    update(|c| c.curseforge_api_key = k.trim().to_string());
}

/// Creates an empty `config.json` on first run so the user can find and edit it.
pub fn ensure_file() {
    if !user_path().exists() {
        update(|c| {
            c.microsoft_client_id = legacy("client_id.txt").unwrap_or_default();
            c.curseforge_api_key = legacy("curseforge_key.txt").unwrap_or_default();
        });
    }
}

/// Azure application (client) IDs are GUIDs: 8-4-4-4-12 hex digits.
pub fn is_valid_client_id(id: &str) -> bool {
    let parts: Vec<&str> = id.trim().split('-').collect();
    let lens = [8, 4, 4, 4, 12];
    parts.len() == 5
        && parts.iter().zip(lens).all(|(p, n)| p.len() == n && p.chars().all(|c| c.is_ascii_hexdigit()))
}
