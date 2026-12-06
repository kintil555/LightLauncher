//! Installs a Modrinth / CurseForge mod / resource pack / shader (plus required dependencies) into an instance.
use crate::files;
use crate::hub;
use crate::launch::{self, Logs};
use crate::modrinth::{self, Version};
use crate::mojang::{self, Downloads};
use crate::store;
use eframe::egui;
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

pub fn install(inst: store::Instance, project: String, title: String, ptype: String, dls: Downloads, ctx: egui::Context, logs: Logs) {
    let dl = mojang::begin(&dls, format!("{title} → {}", inst.name), true);
    ctx.request_repaint();
    std::thread::spawn(move || {
        let log = |m: String| {
            logs.lock().unwrap().entry(inst.id.clone()).or_default().push(m);
            ctx.request_repaint();
        };
        let res = run(&inst, &project, &ptype, &dls, dl, &ctx, &log);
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
    ptype: &str,
    dls: &Downloads,
    dl: u64,
    ctx: &egui::Context,
    log: &dyn Fn(String),
) -> Result<(), String> {
    let loaders = loaders_for(inst, ptype);
    if ptype == "mod" && loaders.is_empty() {
        return Err("this instance has no mod loader; create an instance with Fabric, Quilt, Forge or NeoForge".into());
    }
    let base = store::instance_dir(&inst.id);
    let mut seen: HashSet<String> = HashSet::new();
    let mut queue: Vec<(String, Option<String>, u8, &str)> = vec![(project.to_string(), None, 0, ptype)];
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
    launch::par_fetch(jobs, 4, dls, dl, ctx)?;
    for (p, s) in &checks {
        files::verify(p, s)?;
        log(format!("Installed {}", p.file_name().and_then(|n| n.to_str()).unwrap_or("file")));
    }
    Ok(())
}
