//! UI-free backend shared by the egui app and the Tauri app (see MIGRATION.md).
pub mod appdata;
pub mod auth;
pub mod config;
pub mod content;
pub mod curseforge;
pub mod discord;
pub mod files;
pub mod html;
pub mod hub;
pub mod jarmeta;
pub mod launch;
pub mod loader;
pub mod modpack;
pub mod modrinth;
pub mod mojang;
pub mod nbt;
pub mod notify;
pub mod runtime;
pub mod seedgen;
pub mod settings;
pub mod skins;
pub mod store;
pub mod thumb;
pub mod updater;
pub mod worldcard;

pub use notify::Notify;
