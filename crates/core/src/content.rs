//! Installs a Modrinth / CurseForge mod / resource pack / shader (plus required dependencies) into an instance.
use crate::files;
use crate::hub;
use crate::launch::{self, Logs};
use crate::modrinth::{self, Version};
use crate::mojang::{self, Downloads};
use crate::store;
use crate::notify::Notify;
use std::collections::HashSet;
use std::path::PathBuf;

pub fn folder(ptype: &str) -> &'static str {
    match ptype {
        "resourcepack" => "resourcepacks",
        "shader" => "shaderpacks",
        "datapack" => "datapacks",
        _ => "mods",
    }
}

/// Modrinth loader categories an instance accepts. Empty for non-mod content and vanilla.
pub fn loaders_for(inst: &store::Instance, ptype: &str) -> Vec<&'static str> {
    if ptype != "mod" {
        return Vec::new();
    }
    match inst.loader.as_str() {
        "fabric" => vec!["fabric"],
        "quilt" => vec!["quilt", "fabric"],
        "forge" => vec!["forge"],
        "neoforge" => vec!["neoforge"],
        _ => Vec::new(),
    }
}

/// One file with a newer compatible version on Modrinth.
#[derive(Clone, serde::Serialize)]
pub struct UpdateItem {
    pub file: String,
    pub project: String,
    pub version: String,
    pub name: String,
    pub filename: String,
}

/// Update check for one content folder of an instance: SHA-1 of every file -> newest compatible version.
pub fn updates(inst: &store::Instance, folder_name: &str) -> Result<Vec<UpdateItem>, String> {
    let loaders: Vec<&str> = match folder_name {
        "mods" => loaders_for(inst, "mod"),
        "resourcepacks" => vec!["minecraft"],
        "shaderpacks" => vec!["iris", "optifine", "canvas", "vanilla"],
        _ => return Ok(Vec::new()),
    };
    if folder_name == "mods" && loaders.is_empty() {
        return Ok(Vec::new());
    }
    let dir = store::instance_dir(&inst.id).join(folder_name);
    let mut by_hash: std::collections::HashMap<String, String> = std::collections::HashMap::new();
    for name in store::content(&inst.id, folder_name) {
        let p = dir.join(&name);
        if p.is_dir() {
            continue;
        }
        if let Ok(h) = modrinth::sha1_of(&p) {
            by_hash.insert(h, name);
        }
    }
    let hashes: Vec<String> = by_hash.keys().cloned().collect();
    // Same channel policy as the Modrinth App: stay on release unless the installed file is a beta / alpha, and only
    // fall back to a less stable channel when nothing newer exists in the more stable one.
    let current = modrinth::versions_by_hashes(&hashes).unwrap_or_default();
    let rank = |h: &String| match current.get(h).map(|v| v.vtype.as_str()) {
        Some("alpha") => 2u8,
        Some("beta") => 1,
        _ => 0,
    };
    let mut latest: std::collections::HashMap<String, Version> = std::collections::HashMap::new();
    for policy in 0u8..3 {
        let steps: Vec<Vec<&str>> = match policy {
            0 => vec![vec!["release"], vec!["beta"], vec!["alpha"]],
            1 => vec![vec!["release", "beta"], vec!["alpha"]],
            _ => vec![vec!["release", "beta", "alpha"]],
        };
        let mut remaining: Vec<String> = hashes.iter().filter(|h| rank(h) == policy).cloned().collect();
        for types in steps {
            if remaining.is_empty() {
                break;
            }
            let found = modrinth::latest_for_hashes(&remaining, &loaders, &inst.version, &types)?;
            remaining.retain(|h| !found.contains_key(h));
            latest.extend(found);
        }
    }
    let mut out = Vec::new();
    for (h, v) in latest {
        if v.sha1.as_deref() == Some(h.as_str()) {
            continue; // already the newest
        }
        if let Some(file) = by_hash.get(&h) {
            let name = if v.name.is_empty() { v.number.clone() } else { v.name.clone() };
            out.push(UpdateItem { file: file.clone(), project: v.project, version: v.id, name, filename: v.filename });
        }
    }
    out.sort_by(|a, b| a.file.to_lowercase().cmp(&b.file.to_lowercase()));
    Ok(out)
}

pub fn install(inst: store::Instance, project: String, title: String, ptype: String, dls: Downloads, ctx: Notify, logs: Logs) {
    install_ver(inst, project, None, None, title, ptype, dls, ctx, logs)
}

/// Like `install`, but a chosen version (not the newest) and, for updates, the old file name to remove afterwards.
#[allow(clippy::too_many_arguments)]
pub fn install_ver(inst: store::Instance, project: String, version: Option<String>, replace: Option<String>, title: String, ptype: String, dls: Downloads, ctx: Notify, logs: Logs) {
    let dl = mojang::begin(&dls, format!("{title} → {}", inst.name), true);
    ctx.request_repaint();
    std::thread::spawn(move || {
        let log = |m: String| {
            crate::launch::push_log(&logs, &inst.id, m);
            ctx.request_repaint();
        };
        let res = run(&inst, &project, version.as_deref(), replace.as_deref(), &ptype, &dls, dl, &ctx, &log);
        if let Err(e) = &res {
            log(format!("ERROR installing {title}: {e}"));
        }
        mojang::finish(&dls, dl, res);
        ctx.request_repaint();
    });
}

fn latest(project: &str, inst: &store::Instance, loaders: &[&str]) -> Result<Version, String> {
    let list = hub::versions(project, Some(&inst.version), loaders)?;
    modrinth::pick(&list).ok_or_else(|| {
        let what = if loaders.is_empty() { String::new() } else { format!(" {}", loaders[0]) };
        format!("no compatible version for Minecraft {}{what}", inst.version)
    })
}

fn run(
    inst: &store::Instance,
    project: &str,
    version: Option<&str>,
    replace: Option<&str>,
    ptype: &str,
    dls: &Downloads,
    dl: u64,
    ctx: &Notify,
    log: &dyn Fn(String),
) -> Result<(), String> {
    let loaders = loaders_for(inst, ptype);
    if ptype == "mod" && loaders.is_empty() {
        return Err("this instance has no mod loader; create an instance with Fabric, Quilt, Forge or NeoForge".into());
    }
    let base = store::instance_dir(&inst.id);
    let mut seen: HashSet<String> = HashSet::new();
    let mut queue: Vec<(String, Option<String>, u8, &str)> = vec![(project.to_string(), version.map(String::from), 0, ptype)];
    let mut jobs: Vec<(String, PathBuf)> = Vec::new();
    let mut checks: Vec<(PathBuf, Option<String>)> = Vec::new();
    while let Some((p, vid, depth, ty)) = queue.pop() {
        if !seen.insert(p.clone()) {
            continue;
        }
        let v = match &vid {
            Some(id) => modrinth::version(id)?,
            None => latest(&p, inst, &if ty == "mod" { loaders.clone() } else { Vec::new() })?,
        };
        if !files::host_ok(&v.url) {
            return Err(format!("download host not allowed: {}", v.url));
        }
        let name = files::safe_rel(&v.filename).ok_or_else(|| format!("unsafe file name {}", v.filename))?;
        let dest = base.join(folder(ty)).join(name);
        log(format!("Selected {} ({})", v.filename, v.label()));
        if depth < 4 {
            for d in v.deps.iter().filter(|d| d.required) {
                if let Some(dp) = &d.project {
                    queue.push((dp.clone(), d.version.clone(), depth + 1, "mod"));
                }
            }
        }
        checks.push((dest.clone(), v.sha1.clone()));
        jobs.push((v.url, dest));
    }
    let first = jobs.first().map(|(_, d)| d.clone());
    launch::par_fetch(jobs, 4, dls, dl, ctx)?;
    for (p, s) in &checks {
        files::verify(p, s)?;
        log(format!("Installed {}", p.file_name().and_then(|n| n.to_str()).unwrap_or("file")));
    }
    // update: drop the old file (keeping a disabled mod disabled)
    if let (Some(old), Some(new)) = (replace, first) {
        let same = new.file_name().and_then(|n| n.to_str()) == Some(old);
        if !same {
            if let Some(rel) = files::safe_rel(old) {
                let _ = std::fs::remove_file(base.join(folder(ptype)).join(rel));
            }
            if old.ends_with(".disabled") {
                let mut off = new.clone().into_os_string();
                off.push(".disabled");
                let _ = std::fs::rename(&new, PathBuf::from(off));
            }
        }
    }
    Ok(())
}
