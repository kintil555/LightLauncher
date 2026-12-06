//! Colours and the shared look settings (same `settings.json` the egui build reads).
use iced::Color;
use std::path::PathBuf;

pub const TEXT: Color = Color::from_rgb(236.0 / 255.0, 240.0 / 255.0, 245.0 / 255.0);
pub const MUTED: Color = Color::from_rgb(150.0 / 255.0, 162.0 / 255.0, 176.0 / 255.0);

pub const DEFAULT_ACCENT: [u8; 3] = [27, 217, 106];
pub const ACCENT_PRESETS: [(&str, [u8; 3]); 8] = [
    ("Green", DEFAULT_ACCENT),
    ("Blue", [74, 144, 255]),
    ("Purple", [168, 110, 255]),
    ("Pink", [255, 105, 180]),
    ("Red", [255, 82, 82]),
    ("Orange", [255, 152, 56]),
    ("Yellow", [250, 204, 21]),
    ("Cyan", [34, 211, 238]),
];
pub const PALETTE: [[u8; 3]; 6] = [
    [120, 190, 255],
    [150, 220, 200],
    [190, 170, 255],
    [255, 190, 150],
    [255, 170, 190],
    [200, 225, 140],
];

pub fn rgb(c: [u8; 3]) -> Color {
    Color::from_rgb8(c[0], c[1], c[2])
}

pub fn alpha(c: Color, a: f32) -> Color {
    Color { a, ..c }
}

pub fn mix(a: Color, b: Color, t: f32) -> Color {
    Color::from_rgba(
        a.r + (b.r - a.r) * t,
        a.g + (b.g - a.g) * t,
        a.b + (b.b - a.b) * t,
        a.a + (b.a - a.a) * t,
    )
}

/// Look settings: accent colour and frosted glass on/off.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Look {
    pub accent: [u8; 3],
    pub glass: bool,
}

impl Look {
    pub fn accent(&self) -> Color {
        rgb(self.accent)
    }

    pub fn accent_dim(&self) -> Color {
        mix(self.accent(), Color::BLACK, 0.2)
    }

    /// Text colour on top of the accent: near-black on light accents, white on dark ones.
    pub fn on_accent(&self) -> Color {
        let [r, g, b] = self.accent;
        let lum = 0.2126 * f32::from(r) + 0.7152 * f32::from(g) + 0.0722 * f32::from(b);
        if lum > 120.0 {
            mix(self.accent(), Color::BLACK, 0.9)
        } else {
            Color::WHITE
        }
    }

    pub fn bg(&self) -> Color {
        if self.glass {
            Color::from_rgb8(16, 18, 36)
        } else {
            Color::from_rgb8(22, 24, 28)
        }
    }

    pub fn panel(&self) -> Color {
        if self.glass {
            Color::from_rgba8(22, 24, 48, 0.35)
        } else {
            Color::from_rgb8(29, 31, 35)
        }
    }

    pub fn card(&self) -> Color {
        if self.glass {
            Color::from_rgba8(255, 255, 255, 0.08)
        } else {
            Color::from_rgb8(39, 41, 46)
        }
    }

    pub fn card_hover(&self) -> Color {
        if self.glass {
            Color::from_rgba8(255, 255, 255, 0.16)
        } else {
            Color::from_rgb8(52, 54, 60)
        }
    }
}

impl Default for Look {
    fn default() -> Self {
        Self { accent: DEFAULT_ACCENT, glass: true }
    }
}

/// App data folder, honouring the pointer file the egui build writes.
pub fn data_root() -> PathBuf {
    let ptr = dirs::config_dir().unwrap_or_else(|| PathBuf::from(".")).join("LightLauncher").join("location.json");
    if let Ok(s) = std::fs::read_to_string(ptr) {
        if let Ok(v) = serde_json::from_str::<serde_json::Value>(&s) {
            if let Some(p) = v["data_dir"].as_str().map(str::trim).filter(|p| !p.is_empty()) {
                return PathBuf::from(p);
            }
        }
    }
    dirs::data_dir().unwrap_or_else(|| PathBuf::from(".")).join("LightLauncher")
}

fn settings_file() -> PathBuf {
    data_root().join("settings.json")
}

pub fn load_look() -> Look {
    let v: serde_json::Value = std::fs::read_to_string(settings_file())
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default();
    let accent = v["accent"]
        .as_array()
        .filter(|a| a.len() == 3)
        .map(|a| [0, 1, 2].map(|i| a[i].as_u64().unwrap_or(0).min(255) as u8))
        .unwrap_or(DEFAULT_ACCENT);
    Look { accent, glass: v["glass_iced"].as_bool().unwrap_or(true) }
}

/// Writes accent + glass, leaving every other key (java path, dock) untouched.
pub fn save_look(l: Look) {
    let mut v: serde_json::Value = std::fs::read_to_string(settings_file())
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_else(|| serde_json::json!({}));
    if !v.is_object() {
        v = serde_json::json!({});
    }
    v["accent"] = serde_json::json!(l.accent);
    v["glass_iced"] = serde_json::json!(l.glass);
    let _ = std::fs::create_dir_all(data_root());
    if let Ok(j) = serde_json::to_string_pretty(&v) {
        let _ = std::fs::write(settings_file(), j);
    }
}

#[derive(Clone, Debug, serde::Deserialize)]
pub struct Instance {
    pub id: String,
    pub name: String,
    pub version: String,
    #[serde(default)]
    pub loader: String,
    #[serde(default)]
    pub max_ram: u32,
    #[serde(default)]
    pub java: String,
}

pub fn load_instances() -> Vec<Instance> {
    std::fs::read_to_string(data_root().join("instances.json"))
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}

pub fn mod_count(id: &str) -> usize {
    std::fs::read_dir(data_root().join("instances").join(id).join("mods"))
        .map(|d| d.filter_map(Result::ok).count())
        .unwrap_or(0)
}
