use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

fn d_java() -> String {
    "java".into()
}
fn d_loader() -> String {
    "vanilla".into()
}
fn d_ram() -> u32 {
    2048
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Instance {
    pub id: String,
    pub name: String,
    pub version: String,
    pub kind: String,
    #[serde(default = "d_loader")]
    pub loader: String,
    #[serde(default)]
    pub loader_version: String,
    #[serde(default)]
    pub modpack_id: String,
    #[serde(default)]
    pub modpack_version: String,
    #[serde(default = "d_ram")]
    pub max_ram: u32,
    #[serde(default = "d_java")]
    pub java: String,
}

pub fn root() -> PathBuf {
    dirs::data_dir().unwrap_or_else(|| PathBuf::from(".")).join("LightLauncher")
}
pub fn instance_dir(id: &str) -> PathBuf {
    root().join("instances").join(id)
}
pub fn versions_dir() -> PathBuf {
    root().join("versions")
}
pub fn jar_path(version: &str) -> PathBuf {
    versions_dir().join(version).join(format!("{version}.jar"))
}
fn file() -> PathBuf {
    root().join("instances.json")
}

pub fn load() -> Vec<Instance> {
    std::fs::read_to_string(file())
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}

pub fn save(list: &[Instance]) {
    let _ = std::fs::create_dir_all(root());
    if let Ok(s) = serde_json::to_string_pretty(list) {
        let _ = std::fs::write(file(), s);
    }
}

pub fn new_id(name: &str) -> String {
    let slug: String = name
        .to_lowercase()
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
        .collect();
    let t = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    format!("{slug}-{t}")
}

fn list_dir(dir: PathBuf, dirs_only: bool) -> Vec<String> {
    let mut out: Vec<String> = std::fs::read_dir(dir)
        .map(|rd| {
            rd.flatten()
                .filter(|e| e.path().is_dir() == dirs_only)
                .filter_map(|e| e.file_name().into_string().ok())
                .collect()
        })
        .unwrap_or_default();
    out.sort_by_key(|s| s.to_lowercase());
    out
}

pub fn mods(id: &str) -> Vec<String> {
    list_dir(instance_dir(id).join("mods"), false)
}
pub fn worlds(id: &str) -> Vec<String> {
    list_dir(instance_dir(id).join("saves"), true)
}

pub fn open_folder(p: &Path) {
    let _ = std::fs::create_dir_all(p);
    let cmd = if cfg!(target_os = "windows") {
        "explorer"
    } else if cfg!(target_os = "macos") {
        "open"
    } else {
        "xdg-open"
    };
    let _ = std::process::Command::new(cmd).arg(p).spawn();
}

pub fn client_id() -> String {
    if let Ok(v) = std::env::var("LIGHTLAUNCHER_CLIENT_ID") {
        return v.trim().to_string();
    }
    std::fs::read_to_string(root().join("client_id.txt")).map(|s| s.trim().to_string()).unwrap_or_default()
}

pub fn curseforge_key() -> String {
    if let Ok(v) = std::env::var("LIGHTLAUNCHER_CF_KEY") {
        return v.trim().to_string();
    }
    std::fs::read_to_string(root().join("curseforge_key.txt")).map(|s| s.trim().to_string()).unwrap_or_default()
}

pub fn save_curseforge_key(k: &str) {
    let _ = std::fs::create_dir_all(root());
    let _ = std::fs::write(root().join("curseforge_key.txt"), k.trim());
}

pub fn client_id_from_env() -> bool {
    std::env::var_os("LIGHTLAUNCHER_CLIENT_ID").is_some()
}

pub fn save_client_id(id: &str) {
    let _ = std::fs::create_dir_all(root());
    let _ = std::fs::write(root().join("client_id.txt"), id.trim());
}

/// Java executable for an instance: explicit path, else JAVA_HOME, else PATH.
pub fn resolve_java(java: &str) -> String {
    if java != "java" {
        return java.to_string();
    }
    std::env::var("JAVA_HOME")
        .map(|h| format!("{h}/bin/java"))
        .unwrap_or_else(|_| "java".into())
}

pub fn open_url(url: &str) {
    let _ = if cfg!(target_os = "windows") {
        std::process::Command::new("cmd").args(["/C", "start", "", url]).spawn()
    } else if cfg!(target_os = "macos") {
        std::process::Command::new("open").arg(url).spawn()
    } else {
        std::process::Command::new("xdg-open").arg(url).spawn()
    };
}
