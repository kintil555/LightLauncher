//! Central config for credentials: Microsoft OAuth client ID and CurseForge API key.
//!
//! Lookup order (first non-empty wins):
//!   1. env var            `EMERALDLAUNCHER_CLIENT_ID` / `EMERALDLAUNCHER_CF_KEY`
//!   2. user config        `<data dir>/EmeraldLauncher/config.json`   (written by the in-app fields)
//!   3. portable config    `emeraldlauncher.config.json` next to the executable or in the working dir
//!   4. legacy files       `client_id.txt` / `curseforge_key.txt` in the data dir
//!   5. constants `MICROSOFT_CLIENT_ID` / `CURSEFORGE_API_KEY` below (last fallback)
//!   4b. build-time default `EMERALDLAUNCHER_DEFAULT_CLIENT_ID` / `EMERALDLAUNCHER_DEFAULT_CF_KEY`
//!      (set while running `cargo build`, embedded in the binary like the Modrinth App does)
use crate::store;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

// ---- Fill these in yourself (like `MICROSOFT_CLIENT_ID` in Modrinth's minecraft_auth.rs) ----
/// Azure "Application (client) ID" (GUID) approved by Mojang. Empty = not set.
pub const MICROSOFT_CLIENT_ID: &str = "00000000402b5328";
/// CurseForge API key from https://console.curseforge.com. Empty = not set.
pub const CURSEFORGE_API_KEY: &str = "$2a$10$.4F3jIbmUyXZPWC/svOhxe8RzDCGevs4.qHN0boRL7tbGd6lOBu1m";
/// Discord application ID (not a secret) from https://discord.com/developers/applications.
/// Empty = Rich Presence is off.
pub const DISCORD_APP_ID: &str = "1579833340721107046";
// Don't commit real values if the repo is public; use env / config.json / build-time vars instead.
// -------------------------------------------------------------------------------------------

pub const ENV_CLIENT_ID: &str = "EMERALDLAUNCHER_CLIENT_ID";
pub const ENV_CF_KEY: &str = "EMERALDLAUNCHER_CF_KEY";
pub const PORTABLE_NAME: &str = "emeraldlauncher.config.json";
/// Name used before the rename to EmeraldLauncher; still read so old setups keep working.
const LEGACY_PORTABLE_NAME: &str = "lightlauncher.config.json";

const BUILD_CLIENT_ID: Option<&str> = match option_env!("EMERALDLAUNCHER_DEFAULT_CLIENT_ID") {
    Some(v) => Some(v),
    None => option_env!("LIGHTLAUNCHER_DEFAULT_CLIENT_ID"),
};
const BUILD_CF_KEY: Option<&str> = match option_env!("EMERALDLAUNCHER_DEFAULT_CF_KEY") {
    Some(v) => Some(v),
    None => option_env!("LIGHTLAUNCHER_DEFAULT_CF_KEY"),
};

const BUILD_REDIRECT_URI: Option<&str> = match option_env!("EMERALDLAUNCHER_REDIRECT_URI") {
    Some(v) => Some(v),
    None => option_env!("LIGHTLAUNCHER_REDIRECT_URI"),
};
const BUILD_OAUTH_SCOPE: Option<&str> = match option_env!("EMERALDLAUNCHER_OAUTH_SCOPE") {
    Some(v) => Some(v),
    None => option_env!("LIGHTLAUNCHER_OAUTH_SCOPE"),
};
const BUILD_AUTH_URL: Option<&str> = match option_env!("EMERALDLAUNCHER_AUTH_URL") {
    Some(v) => Some(v),
    None => option_env!("LIGHTLAUNCHER_AUTH_URL"),
};
const BUILD_TOKEN_URL: Option<&str> = match option_env!("EMERALDLAUNCHER_TOKEN_URL") {
    Some(v) => Some(v),
    None => option_env!("LIGHTLAUNCHER_TOKEN_URL"),
};

const BUILD_DISCORD_APP_ID: Option<&str> = option_env!("EMERALDLAUNCHER_DISCORD_APP_ID");

/// Build-time `EMERALDLAUNCHER_DISCORD_APP_ID`, else the constant above.
pub fn discord_app_id() -> String {
    BUILD_DISCORD_APP_ID.filter(|v| !v.trim().is_empty()).unwrap_or(DISCORD_APP_ID).trim().to_string()
}

pub const DEFAULT_SCOPE: &str = "XboxLive.signin offline_access";
pub const DEFAULT_AUTH_URL: &str = "https://login.microsoftonline.com/consumers/oauth2/v2.0/authorize";
pub const DEFAULT_TOKEN_URL: &str = "https://login.microsoftonline.com/consumers/oauth2/v2.0/token";
pub const DEFAULT_DEVICE_URL: &str = "https://login.microsoftonline.com/consumers/oauth2/v2.0/devicecode";

#[derive(Serialize, Deserialize, Default, Clone)]
pub struct Config {
    /// Azure "Application (client) ID" approved by Mojang (aka.ms/mce-reviewappid).
    #[serde(default)]
    pub microsoft_client_id: String,
    /// Free key from https://console.curseforge.com (only for CurseForge packs).
    #[serde(default)]
    pub curseforge_api_key: String,
    /// Loopback redirect for browser sign-in, e.g. `http://localhost:8080/callback`.
    /// Empty = `http://localhost` with a random free port (must be registered on the Azure app).
    #[serde(default)]
    pub redirect_uri: String,
    /// OAuth scope. Empty = `XboxLive.signin offline_access`.
    #[serde(default)]
    pub oauth_scope: String,
    /// Authorization endpoint. Empty = Microsoft consumers v2.0 `/authorize`.
    #[serde(default)]
    pub auth_url: String,
    /// Token endpoint. Empty = Microsoft consumers v2.0 `/token`.
    #[serde(default)]
    pub token_url: String,
}

/// `<data dir>/EmeraldLauncher/config.json`
pub fn user_path() -> PathBuf {
    store::root().join("config.json")
}

/// Portable config candidates: next to the executable, then the working directory.
fn portable_paths() -> Vec<PathBuf> {
    let mut v = Vec::new();
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            v.push(dir.join(PORTABLE_NAME));
            v.push(dir.join(LEGACY_PORTABLE_NAME));
        }
    }
    v.push(PathBuf::from(PORTABLE_NAME));
    v.push(PathBuf::from(LEGACY_PORTABLE_NAME));
    v
}

fn read(p: &PathBuf) -> Option<Config> {
    std::fs::read_to_string(p).ok().and_then(|s| serde_json::from_str(&s).ok())
}

fn clean(s: &str) -> Option<String> {
    let t = s.trim();
    (!t.is_empty()).then(|| t.to_string())
}

/// Reads `EMERALDLAUNCHER_*`, falling back to the pre-rename `LIGHTLAUNCHER_*` name.
fn env(name: &str) -> Option<String> {
    let legacy = name.replacen("EMERALDLAUNCHER", "LIGHTLAUNCHER", 1);
    [name, legacy.as_str()].iter().find_map(|n| std::env::var(n).ok().and_then(|v| clean(&v)))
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

/// The key compiled into the app (build-time secret, else the constant). Used as a fallback when a key set through
/// env / config.json / a stale `curseforge_key.txt` is rejected by CurseForge (401/403), so a bad override never
/// turns CurseForge off.
pub fn builtin_curseforge_key() -> String {
    BUILD_CF_KEY.and_then(clean).or_else(|| clean(CURSEFORGE_API_KEY)).unwrap_or_default()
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

/// Resolved OAuth endpoints and options (config.json > portable > build-time > default).
#[derive(Clone, Debug)]
pub struct OAuth {
    pub redirect_uri: String,
    pub scope: String,
    pub auth_url: String,
    pub token_url: String,
    pub device_url: String,
}

fn field(pick: fn(&Config) -> &String, build: Option<&str>, default: &str) -> String {
    if let Some(v) = read(&user_path()).and_then(|c| clean(pick(&c))) {
        return v;
    }
    for p in portable_paths() {
        if let Some(v) = read(&p).and_then(|c| clean(pick(&c))) {
            return v;
        }
    }
    build.and_then(clean).unwrap_or_else(|| default.to_string())
}

pub fn oauth() -> OAuth {
    let token_url = field(|c| &c.token_url, BUILD_TOKEN_URL, DEFAULT_TOKEN_URL);
    // The device code endpoint sits next to the token endpoint.
    let device_url = match token_url.strip_suffix("/token") {
        Some(base) => format!("{base}/devicecode"),
        None => DEFAULT_DEVICE_URL.to_string(),
    };
    OAuth {
        redirect_uri: field(|c| &c.redirect_uri, BUILD_REDIRECT_URI, ""),
        scope: field(|c| &c.oauth_scope, BUILD_OAUTH_SCOPE, DEFAULT_SCOPE),
        auth_url: field(|c| &c.auth_url, BUILD_AUTH_URL, DEFAULT_AUTH_URL),
        token_url,
        device_url,
    }
}

/// Parsed loopback redirect URI.
#[derive(Debug, PartialEq)]
pub struct Redirect {
    pub host: String,
    /// 0 = pick a free port.
    pub port: u16,
    /// As written (may be empty); compare with [`Redirect::path_matches`].
    pub path: String,
}

impl Redirect {
    pub fn path_matches(&self, request_path: &str) -> bool {
        let norm = |p: &str| if p.is_empty() { "/".to_string() } else { p.to_string() };
        norm(&self.path) == norm(request_path)
    }

    pub fn uri(&self, port: u16) -> String {
        format!("http://{}:{}{}", self.host, port, self.path)
    }
}

/// Accepts `http://localhost[:port][/path]` or `http://127.0.0.1[:port][/path]`; empty = default.
pub fn parse_redirect(s: &str) -> Result<Redirect, String> {
    let s = s.trim();
    if s.is_empty() {
        return Ok(Redirect { host: "localhost".into(), port: 0, path: String::new() });
    }
    let rest = s
        .strip_prefix("http://")
        .ok_or("redirect_uri must start with http:// (loopback only)")?;
    let (authority, path) = match rest.find('/') {
        Some(i) => (&rest[..i], rest[i..].to_string()),
        None => (rest, String::new()),
    };
    let (host, port) = match authority.split_once(':') {
        Some((h, p)) => (h, p.parse::<u16>().map_err(|_| "redirect_uri has an invalid port")?),
        None => (authority, 0),
    };
    if host != "localhost" && host != "127.0.0.1" {
        return Err("redirect_uri host must be localhost or 127.0.0.1".into());
    }
    if path.contains('?') || path.contains('#') {
        return Err("redirect_uri must not contain a query or fragment".into());
    }
    Ok(Redirect { host: host.into(), port, path })
}

/// Creates an empty `config.json` on first run so the user can find and edit it.
pub fn ensure_file() {
    if let Ok(raw) = std::fs::read_to_string(user_path()) {
        // Older file without the newer fields: rewrite once so they show up for editing.
        if !raw.contains("token_url") {
            update(|_| {});
        }
        return;
    }
    {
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn redirect_parsing() {
        assert_eq!(parse_redirect("").unwrap(), Redirect { host: "localhost".into(), port: 0, path: String::new() });
        let r = parse_redirect("http://localhost:8080/callback").unwrap();
        assert_eq!((r.host.as_str(), r.port, r.path.as_str()), ("localhost", 8080, "/callback"));
        assert_eq!(r.uri(8080), "http://localhost:8080/callback");
        assert!(r.path_matches("/callback") && !r.path_matches("/favicon.ico"));
        let d = parse_redirect("http://127.0.0.1").unwrap();
        assert!(d.path_matches("/") && d.path_matches(""));
        assert_eq!(d.uri(5555), "http://127.0.0.1:5555");
        assert!(parse_redirect("https://localhost/cb").is_err());
        assert!(parse_redirect("http://example.com/cb").is_err());
        assert!(parse_redirect("http://localhost:abc").is_err());
        assert!(parse_redirect("http://localhost/cb?x=1").is_err());
    }

    #[test]
    fn client_id_format() {
        assert!(is_valid_client_id("9c1f1f43-58d5-4b7a-af0d-4e487f073441"));
        assert!(!is_valid_client_id("00000000402b5328"));
        assert!(!is_valid_client_id(""));
    }
}
