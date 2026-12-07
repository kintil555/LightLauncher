//! Persisted app settings (data only; the egui settings window and the Vue page both use this).
use crate::store;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

#[derive(Serialize, Deserialize, Default, Clone, Debug)]
pub struct Settings {
    /// Default Java executable. Empty = auto (managed runtime per Minecraft version).
    #[serde(default)]
    pub java_path: String,
    /// Accent colour (RGB). `None` = default green.
    #[serde(default)]
    pub accent: Option<[u8; 3]>,
    /// Frosted glass look instead of the default flat look.
    #[serde(default)]
    pub glass: bool,
    /// Dock layout: 0 = default, 1 = variant 1 (capsule).
    #[serde(default)]
    pub dock: u8,
}

pub fn settings_file() -> PathBuf {
    store::root().join("settings.json")
}

pub fn load() -> Settings {
    std::fs::read_to_string(settings_file())
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}

pub fn save(s: &Settings) {
    let _ = std::fs::create_dir_all(store::root());
    if let Ok(j) = serde_json::to_string_pretty(s) {
        let _ = std::fs::write(settings_file(), j);
    }
}

/// Global default Java, used by instances whose Java path is `java`. `None` = auto.
pub fn global_java() -> Option<String> {
    let p = load().java_path.trim().to_string();
    if !p.is_empty() && Path::new(&p).is_file() {
        Some(p)
    } else {
        None
    }
}
