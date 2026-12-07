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

/// Per-instance launch options (Instance settings > Window / Java / Launch hooks). Flattened into the
/// instance JSON, so older instances.json files load with every option at its default.
#[derive(Serialize, Deserialize, Clone, Debug, Default)]
pub struct LaunchOpts {
    /// Extra JVM arguments, space separated (added after -Xmx).
    #[serde(default)]
    pub java_args: String,
    /// Environment variables, one `KEY=VALUE` per line.
    #[serde(default)]
    pub env_vars: String,
    #[serde(default)]
    pub fullscreen: bool,
    /// Game window size; 0 = game default.
    #[serde(default)]
    pub width: u32,
    #[serde(default)]
    pub height: u32,
    /// Shell command run before the game starts (a non-zero exit cancels the launch).
    #[serde(default)]
    pub pre_launch: String,
    /// Command prefix the java command is wrapped in (e.g. `gamemoderun`).
    #[serde(default)]
    pub wrapper: String,
    /// Shell command run after the game exits.
    #[serde(default)]
    pub post_exit: String,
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
    #[serde(default, flatten)]
    pub extra: LaunchOpts,
}

/// Recursively copies a folder (instance duplication).
pub fn copy_dir_all(src: &Path, dst: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(dst)?;
    for e in std::fs::read_dir(src)? {
        let e = e?;
        let to = dst.join(e.file_name());
        if e.file_type()?.is_dir() {
            copy_dir_all(&e.path(), &to)?;
        } else {
            std::fs::copy(e.path(), to)?;
        }
    }
    Ok(())
}

/// Default app data folder (used when no custom location is set).
pub fn default_root() -> PathBuf {
    brand_dir(dirs::data_dir())
}

/// `<base>/EmeraldLauncher`. A folder left by the old LightLauncher name is renamed in place on first run
/// so existing instances, accounts and settings carry over.
fn brand_dir(base: Option<PathBuf>) -> PathBuf {
    let base = base.unwrap_or_else(|| PathBuf::from("."));
    let (new, old) = (base.join("EmeraldLauncher"), base.join("LightLauncher"));
    if !new.exists() && old.is_dir() {
        let _ = std::fs::rename(&old, &new);
    }
    new
}

/// Pointer file that survives moving the data folder: `<config dir>/EmeraldLauncher/location.json`.
pub fn pointer_file() -> PathBuf {
    brand_dir(dirs::config_dir()).join("location.json")
}

fn read_pointer() -> Option<PathBuf> {
    let s = std::fs::read_to_string(pointer_file()).ok()?;
    let v: serde_json::Value = serde_json::from_str(&s).ok()?;
    let p = PathBuf::from(v["data_dir"].as_str()?.trim());
    if p.as_os_str().is_empty() {
        None
    } else {
        Some(p)
    }
}

fn root_lock() -> &'static std::sync::RwLock<PathBuf> {
    static ROOT: std::sync::OnceLock<std::sync::RwLock<PathBuf>> = std::sync::OnceLock::new();
    ROOT.get_or_init(|| std::sync::RwLock::new(read_pointer().unwrap_or_else(default_root)))
}

/// Current app data folder.
pub fn root() -> PathBuf {
    root_lock().read().unwrap_or_else(|p| p.into_inner()).clone()
}

/// Switches the app data folder and remembers it across restarts. Does not move any files.
pub fn set_root(p: &Path) -> Result<(), String> {
    let ptr = pointer_file();
    if p == default_root() {
        let _ = std::fs::remove_file(&ptr);
    } else {
        if let Some(d) = ptr.parent() {
            std::fs::create_dir_all(d).map_err(|e| e.to_string())?;
        }
        let body = serde_json::json!({ "data_dir": p.to_string_lossy() });
        std::fs::write(&ptr, serde_json::to_string_pretty(&body).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
    }
    *root_lock().write().unwrap_or_else(|p| p.into_inner()) = p.to_path_buf();
    Ok(())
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
/// Entries (files and folders) of an instance sub folder such as `mods`, `resourcepacks`, `shaderpacks`.
pub fn content(id: &str, folder: &str) -> Vec<String> {
    let mut out: Vec<String> = std::fs::read_dir(instance_dir(id).join(folder))
        .map(|rd| rd.flatten().filter_map(|e| e.file_name().into_string().ok()).filter(|n| !n.starts_with('.')).collect())
        .unwrap_or_default();
    out.sort_by_key(|s| s.to_lowercase());
    out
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
    crate::config::client_id()
}

pub fn curseforge_key() -> String {
    crate::config::curseforge_key()
}

pub fn save_curseforge_key(k: &str) {
    crate::config::save_curseforge_key(k);
}

pub fn client_id_from_env() -> bool {
    crate::config::client_id_from_env()
}

pub fn save_client_id(id: &str) {
    crate::config::save_client_id(id);
}

/// Java executable for an instance: explicit path, else JAVA_HOME, else PATH.
pub fn resolve_java(java: &str) -> String {
    if java != "java" {
        return java.to_string();
    }
    if let Some(g) = crate::settings::global_java() {
        return g;
    }
    std::env::var("JAVA_HOME")
        .map(|h| format!("{h}/bin/java"))
        .unwrap_or_else(|_| "java".into())
}

pub fn open_url(url: &str) {
    let _ = if cfg!(target_os = "windows") {
        // no cmd.exe: `&` in a URL would be parsed as a command separator
        std::process::Command::new("rundll32").args(["url.dll,FileProtocolHandler", url]).spawn()
    } else if cfg!(target_os = "macos") {
        std::process::Command::new("open").arg(url).spawn()
    } else {
        std::process::Command::new("xdg-open").arg(url).spawn()
    };
}
