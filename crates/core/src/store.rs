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
    /// `""` = letter tile (instances made before icons), `"builtin:<name>"` = one of [`ICONS`],
    /// `"custom"` = the image file [`custom_icon`] in the instance folder.
    #[serde(default)]
    pub icon: String,
    #[serde(default, flatten)]
    pub extra: LaunchOpts,
}

/// Built-in instance icons (`ui/public/instance-icons/<name>.png`, Ore UI set from PrismLauncher/Themes, MIT).
pub const ICONS: &[&str] = &[
    "minecraft", "worlds", "server", "star", "cat", "launcher", "packages", "resourcepacks", "shaderpacks",
    "datapacks", "java", "jarmods", "loadermods", "coremods", "centralmods", "friends", "screenshots", "tag",
];
const ICON_EXTS: &[&str] = &["png", "jpg", "jpeg", "webp", "gif"];
/// Biggest custom icon accepted (it is sent to the UI as a data URL).
const ICON_MAX: u64 = 2 * 1024 * 1024;

/// A random built-in icon for a new instance.
pub fn random_icon() -> String {
    let n = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.subsec_nanos() as u64 ^ d.as_secs()).unwrap_or(0);
    // splitmix64 step so consecutive creations do not land on neighbouring icons
    let mut z = n.wrapping_add(0x9E37_79B9_7F4A_7C15);
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    format!("builtin:{}", ICONS[((z ^ (z >> 31)) % ICONS.len() as u64) as usize])
}

/// The custom icon file of an instance, if one was set.
pub fn custom_icon(id: &str) -> Option<PathBuf> {
    let dir = instance_dir(id);
    ICON_EXTS.iter().map(|e| dir.join(format!("icon.{e}"))).find(|p| p.is_file())
}

/// Copies `src` into the instance folder as its icon (replacing an older one).
pub fn set_custom_icon(id: &str, src: &Path) -> Result<(), String> {
    let ext = src.extension().and_then(|e| e.to_str()).map(str::to_ascii_lowercase).filter(|e| ICON_EXTS.contains(&e.as_str())).ok_or("Pick a PNG, JPG, WEBP or GIF image")?;
    let len = std::fs::metadata(src).map_err(|e| e.to_string())?.len();
    if len > ICON_MAX {
        return Err("Image is too big (max 2 MB)".into());
    }
    remove_custom_icon(id);
    let dir = instance_dir(id);
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    std::fs::copy(src, dir.join(format!("icon.{ext}"))).map_err(|e| e.to_string())?;
    Ok(())
}

pub fn remove_custom_icon(id: &str) {
    while let Some(p) = custom_icon(id) {
        if std::fs::remove_file(p).is_err() {
            break;
        }
    }
}

/// The custom icon as a `data:` URL for the UI.
pub fn custom_icon_data(id: &str) -> Option<String> {
    use base64::Engine;
    let p = custom_icon(id)?;
    let mime = match p.extension()?.to_str()? {
        "jpg" | "jpeg" => "image/jpeg",
        "webp" => "image/webp",
        "gif" => "image/gif",
        _ => "image/png",
    };
    let bytes = std::fs::read(p).ok()?;
    Some(format!("data:{mime};base64,{}", base64::engine::general_purpose::STANDARD.encode(bytes)))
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
