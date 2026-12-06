//! Auto update: checks the latest GitHub release on startup, shows a notification, downloads the
//! matching asset and swaps the running executable. Release assets are published by
//! `.github/workflows/release.yml` (names contain `windows` / `linux`).
use eframe::egui::{self, Align2, Button, RichText};
use std::io::Read;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use crate::theme::*;

const REPO: &str = "kintil555/LightLauncher";

#[derive(Clone)]
pub struct Info {
    pub version: String,
    pub url: String,
    pub notes: String,
}

#[derive(Clone)]
pub enum State {
    Idle,
    Available(Info),
    Downloading,
    Ready,
    Error(String),
}

pub type Shared = Arc<Mutex<State>>;

pub fn new_state() -> Shared {
    Arc::new(Mutex::new(State::Idle))
}

fn agent() -> ureq::Agent {
    ureq::AgentBuilder::new().user_agent("EmeraldLauncher-updater").timeout(Duration::from_secs(120)).build()
}

fn parse_version(v: &str) -> Vec<u32> {
    v.trim().trim_start_matches('v').split('-').next().unwrap_or("").split('.').map(|p| p.parse().unwrap_or(0)).collect()
}

fn is_newer(remote: &str, local: &str) -> bool {
    let (mut a, mut b) = (parse_version(remote), parse_version(local));
    let n = a.len().max(b.len());
    a.resize(n, 0);
    b.resize(n, 0);
    a > b
}

fn platform_asset(name: &str) -> bool {
    let n = name.to_lowercase();
    if cfg!(windows) {
        n.contains("windows") && n.ends_with(".exe")
    } else {
        n.contains("linux") && !n.ends_with(".exe")
    }
}

/// Removes the leftover `.old` executable from a previous update.
pub fn cleanup() {
    if let Ok(exe) = std::env::current_exe() {
        let _ = std::fs::remove_file(exe.with_extension("old"));
    }
}

/// Background check; stays `Idle` on any error (no network, no release, private repo...).
pub fn check(state: Shared, ctx: egui::Context) {
    std::thread::spawn(move || {
        let r: Result<Option<Info>, String> = (|| {
            let j: serde_json::Value = agent()
                .get(&format!("https://api.github.com/repos/{REPO}/releases/latest"))
                .set("Accept", "application/vnd.github+json")
                .call()
                .map_err(|e| e.to_string())?
                .into_json()
                .map_err(|e| e.to_string())?;
            let tag = j["tag_name"].as_str().unwrap_or("").to_string();
            if tag.is_empty() || !is_newer(&tag, env!("CARGO_PKG_VERSION")) {
                return Ok(None);
            }
            let url = j["assets"]
                .as_array()
                .into_iter()
                .flatten()
                .find(|a| a["name"].as_str().map(platform_asset).unwrap_or(false))
                .and_then(|a| a["browser_download_url"].as_str())
                .map(str::to_string);
            Ok(url.map(|url| Info { version: tag.trim_start_matches('v').to_string(), url, notes: j["body"].as_str().unwrap_or("").to_string() }))
        })();
        if let Ok(Some(info)) = r {
            *state.lock().unwrap() = State::Available(info);
            ctx.request_repaint();
        }
    });
}

fn download_and_swap(url: &str) -> Result<(), String> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let new = exe.with_extension("new");
    let old = exe.with_extension("old");
    let mut buf = Vec::new();
    agent().get(url).call().map_err(|e| e.to_string())?.into_reader().take(300_000_000).read_to_end(&mut buf).map_err(|e| e.to_string())?;
    if buf.len() < 100_000 {
        return Err("Downloaded file is too small, update aborted".into());
    }
    std::fs::write(&new, &buf).map_err(|e| e.to_string())?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(&new, std::fs::Permissions::from_mode(0o755));
    }
    // A running exe can be renamed (not deleted/overwritten) on Windows; rename works everywhere.
    let _ = std::fs::remove_file(&old);
    std::fs::rename(&exe, &old).map_err(|e| format!("Cannot replace executable: {e}"))?;
    if let Err(e) = std::fs::rename(&new, &exe) {
        let _ = std::fs::rename(&old, &exe);
        return Err(format!("Cannot replace executable: {e}"));
    }
    Ok(())
}

pub fn install(info: Info, state: Shared, ctx: egui::Context) {
    *state.lock().unwrap() = State::Downloading;
    std::thread::spawn(move || {
        let r = std::panic::catch_unwind(|| download_and_swap(&info.url)).unwrap_or_else(|_| Err("Internal error".to_string()));
        *state.lock().unwrap() = match r {
            Ok(()) => State::Ready,
            Err(e) => State::Error(e),
        };
        ctx.request_repaint();
    });
}

fn restart() {
    if let Ok(exe) = std::env::current_exe() {
        let _ = std::process::Command::new(exe).spawn();
    }
    std::process::exit(0);
}

/// Notification window (bottom right). `dismissed` hides the "available" prompt for this session.
pub fn window(ctx: &egui::Context, state: &Shared, dismissed: &mut bool) {
    let st = state.lock().unwrap().clone();
    match &st {
        State::Idle => return,
        State::Available(_) if *dismissed => return,
        _ => {}
    }
    crate::theme::glass_window(ctx, "Update available", Some(300.0), None, Align2::RIGHT_BOTTOM, [-18.0, -18.0], |ui| {
            ui.set_width(300.0);
            match st {
                State::Available(info) => {
                    ui.label(RichText::new(format!("EmeraldLauncher {} is out (you have {})", info.version, env!("CARGO_PKG_VERSION"))).strong());
                    let notes: String = info.notes.trim().chars().take(240).collect();
                    if !notes.is_empty() {
                        ui.label(RichText::new(notes).small().color(MUTED));
                    }
                    ui.horizontal(|ui| {
                        if crate::theme::button(ui, "Update now", crate::theme::BtnKind::Primary, true, egui::vec2(0.0, 30.0), 14.0).clicked() {
                            install(info.clone(), state.clone(), ctx.clone());
                        }
                        if crate::theme::btn(ui, "Later").clicked() {
                            *dismissed = true;
                        }
                    });
                }
                State::Downloading => {
                    ui.horizontal(|ui| {
                        ui.spinner();
                        ui.label("Downloading update…");
                    });
                }
                State::Ready => {
                    ui.label("Update installed. Restart to finish.");
                    if crate::theme::button(ui, "Restart now", crate::theme::BtnKind::Primary, true, egui::vec2(0.0, 30.0), 14.0).clicked() {
                        restart();
                    }
                }
                State::Error(e) => {
                    ui.label(RichText::new(e).color(DANGER));
                    if crate::theme::btn(ui, "Close").clicked() {
                        *state.lock().unwrap() = State::Idle;
                    }
                }
                State::Idle => {}
            }
        });
}
