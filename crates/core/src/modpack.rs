//! Modpacks: Modrinth `.mrpack` and CurseForge `.zip` install, import and update.
use crate::curseforge;
use crate::files;
use crate::launch::{self, Logs, Running};
use crate::loader;
use crate::mojang::{self, Downloads, VersionEntry};
use crate::store;
use crate::notify::Notify;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

pub type Pending = Arc<Mutex<Vec<store::Instance>>>;
pub type Manifest = Arc<Mutex<Option<Result<Vec<VersionEntry>, String>>>>;

#[derive(Clone)]
pub struct Env {
    pub manifest: Manifest,
    pub dls: Downloads,
    pub ctx: Notify,
    pub logs: Logs,
    pub running: Running,
    pub pending: Pending,
}

pub enum Source {
    File(PathBuf),
    Url { url: String, filename: String, project: String, version: String, icon: String },
}

struct PackFile {
    path: String,
    url: String,
    sha1: Option<String>,
}

struct Pack {
    name: String,
    mc: String,
    loader: String,
    loader_version: String,
    files: Vec<PackFile>,
    overrides: Vec<String>,
}

fn read_entry(z: &mut zip::ZipArchive<std::fs::File>, name: &str) -> Option<String> {
    let mut s = String::new();
    z.by_name(name).ok()?.read_to_string(&mut s).ok()?;
    Some(s)
}

fn parse_mrpack(idx: &Value) -> Result<Pack, String> {
    let deps = &idx["dependencies"];
    let mc = deps["minecraft"].as_str().ok_or("pack has no minecraft version")?.to_string();
    let (loader, lv) = if let Some(v) = deps["fabric-loader"].as_str() {
        ("fabric", v.to_string())
    } else if let Some(v) = deps["quilt-loader"].as_str() {
        ("quilt", v.to_string())
    } else if let Some(v) = deps["forge"].as_str() {
        ("forge", format!("{mc}-{v}"))
    } else if let Some(v) = deps["neoforge"].as_str() {
        ("neoforge", v.to_string())
    } else {
        ("vanilla", String::new())
    };
    let mut files = Vec::new();
    for f in idx["files"].as_array().ok_or("pack has no files list")? {
        if f["env"]["client"].as_str() == Some("unsupported") {
            continue;
        }
        let path = f["path"].as_str().ok_or("file entry without path")?.to_string();
        let url = f["downloads"][0].as_str().ok_or_else(|| format!("{path}: no download url"))?.to_string();
        files.push(PackFile { path, url, sha1: f["hashes"]["sha1"].as_str().map(String::from) });
    }
    Ok(Pack {
        name: idx["name"].as_str().unwrap_or("Modpack").to_string(),
        mc,
        loader: loader.into(),
        loader_version: lv,
        files,
        overrides: vec!["overrides/".into(), "client-overrides/".into()],
    })
}

/// (minecraft version, loader, loader version) of a CurseForge manifest.
fn cf_loader(m: &Value) -> Result<(String, String, String), String> {
    let mc = m["minecraft"]["version"].as_str().ok_or("manifest has no minecraft version")?.to_string();
    let list = m["minecraft"]["modLoaders"].as_array().cloned().unwrap_or_default();
    let pick = list.iter().find(|l| l["primary"].as_bool() == Some(true)).or_else(|| list.first());
    let Some(id) = pick.and_then(|l| l["id"].as_str()) else { return Ok((mc, "vanilla".into(), String::new())) };
    let (kind, ver) = id.split_once('-').ok_or_else(|| format!("unknown loader id {id}"))?;
    Ok(match kind {
        "forge" => (mc.clone(), "forge".into(), format!("{mc}-{ver}")),
        "neoforge" | "fabric" | "quilt" => (mc, kind.into(), ver.to_string()),
        other => return Err(format!("unsupported loader '{other}'")),
    })
}

fn cf_post(path: &str, body: Value) -> Result<Value, String> {
    let resp = curseforge::with_key(|key| {
        ureq::post(&format!("https://api.curseforge.com{path}"))
            .set("x-api-key", key)
            .set("Accept", "application/json")
            .send_json(body.clone())
    })?;
    resp.into_json().map_err(|e| e.to_string())
}

fn parse_curseforge(m: &Value) -> Result<Pack, String> {
    let (mc, loader, lv) = cf_loader(m)?;
    if !curseforge::available() {
        return Err("CurseForge packs need an API key: set EMERALDLAUNCHER_CF_KEY or curseforge_api_key in config.json (free at console.curseforge.com).".into());
    }
    let ids: Vec<u64> = m["files"]
        .as_array()
        .ok_or("manifest has no files")?
        .iter()
        .filter(|f| f["required"].as_bool() != Some(false))
        .filter_map(|f| f["fileID"].as_u64())
        .collect();
    let mut info: HashMap<u64, (u64, String, Option<String>, Option<String>)> = HashMap::new();
    for chunk in ids.chunks(100) {
        let r = cf_post("/v1/mods/files", json!({ "fileIds": chunk }))?;
        for f in r["data"].as_array().ok_or("bad CurseForge response")? {
            let (Some(id), Some(name)) = (f["id"].as_u64(), f["fileName"].as_str()) else { continue };
            let sha1 = f["hashes"]
                .as_array()
                .and_then(|h| h.iter().find(|h| h["algo"].as_u64() == Some(1)))
                .and_then(|h| h["value"].as_str())
                .map(String::from);
            info.insert(id, (f["modId"].as_u64().unwrap_or(0), name.to_string(), f["downloadUrl"].as_str().map(String::from), sha1));
        }
    }
    let mut mod_ids: Vec<u64> = info.values().map(|i| i.0).collect();
    mod_ids.sort_unstable();
    mod_ids.dedup();
    let mut class: HashMap<u64, u64> = HashMap::new();
    for chunk in mod_ids.chunks(100) {
        let r = cf_post("/v1/mods", json!({ "modIds": chunk }))?;
        for p in r["data"].as_array().ok_or("bad CurseForge response")? {
            if let (Some(id), Some(c)) = (p["id"].as_u64(), p["classId"].as_u64()) {
                class.insert(id, c);
            }
        }
    }
    let mut files = Vec::new();
    let mut missing = 0;
    for id in &ids {
        let Some((mod_id, name, url, sha1)) = info.get(id) else {
            missing += 1;
            continue;
        };
        let dir = match class.get(mod_id) {
            Some(12) => "resourcepacks",
            Some(6552) => "shaderpacks",
            _ => "mods",
        };
        let url = url
            .clone()
            .unwrap_or_else(|| format!("https://edge.forgecdn.net/files/{}/{}/{}", id / 1000, id % 1000, files::enc_path(name)));
        files.push(PackFile { path: format!("{dir}/{name}"), url, sha1: sha1.clone() });
    }
    if missing > 0 {
        return Err(format!("{missing} pack files were not found on CurseForge"));
    }
    let overrides = m["overrides"].as_str().unwrap_or("overrides");
    Ok(Pack {
        name: m["name"].as_str().unwrap_or("Modpack").to_string(),
        mc,
        loader,
        loader_version: lv,
        files,
        overrides: vec![format!("{}/", overrides.trim_end_matches('/'))],
    })
}

fn push_log(env: &Env, id: &str, msg: String) {
    crate::launch::push_log(&env.logs, id, msg);
    env.ctx.request_repaint();
}

fn extract_overrides(zip_path: &Path, prefixes: &[String], dir: &Path) -> Result<(), String> {
    let f = std::fs::File::open(zip_path).map_err(|e| e.to_string())?;
    let mut z = zip::ZipArchive::new(f).map_err(|e| e.to_string())?;
    for prefix in prefixes {
        for i in 0..z.len() {
            let mut e = z.by_index(i).map_err(|e| e.to_string())?;
            let name = e.name().to_string();
            let Some(rest) = name.strip_prefix(prefix.as_str()) else { continue };
            if rest.is_empty() {
                continue;
            }
            let rel = files::safe_rel(rest).ok_or_else(|| format!("unsafe path in pack: {name}"))?;
            let out = dir.join(rel);
            if e.is_dir() {
                std::fs::create_dir_all(&out).map_err(|e| e.to_string())?;
            } else {
                if let Some(p) = out.parent() {
                    std::fs::create_dir_all(p).map_err(|e| e.to_string())?;
                }
                let mut o = std::fs::File::create(&out).map_err(|e| e.to_string())?;
                std::io::copy(&mut e, &mut o).map_err(|e| e.to_string())?;
            }
        }
    }
    Ok(())
}

/// Hosts a modpack icon may come from (Modrinth CDN, CurseForge media).
const ICON_HOSTS: [&str; 2] = ["cdn.modrinth.com", "media.forgecdn.net"];

/// Downloads the modpack's icon and stores it as the instance's custom icon.
fn apply_pack_icon(id: &str, url: &str) -> Result<(), String> {
    let host = url.strip_prefix("https://").and_then(|r| r.split(['/', '?']).next()).unwrap_or("");
    if !ICON_HOSTS.contains(&host) {
        return Err(format!("icon host not allowed: {host}"));
    }
    let path = url.split(['?', '#']).next().unwrap_or(url);
    let ext = path.rsplit('.').next().map(str::to_ascii_lowercase).filter(|e| ["png", "jpg", "jpeg", "webp", "gif"].contains(&e.as_str())).unwrap_or_else(|| "png".into());
    let tmp = store::root().join("modpacks").join(format!("icon-{id}.{ext}"));
    let _ = std::fs::remove_file(&tmp);
    let r = launch::fetch(url, &tmp).and_then(|()| store::set_custom_icon(id, &tmp));
    let _ = std::fs::remove_file(&tmp);
    r
}

/// Installs (or updates, when `update` is set) a modpack as an instance, in a background thread.
pub fn start(src: Source, update: Option<store::Instance>, env: Env) {
    let label = match &src {
        Source::File(p) => p.file_name().and_then(|n| n.to_str()).unwrap_or("modpack").to_string(),
        Source::Url { filename, .. } => filename.clone(),
    };
    let dl = mojang::begin(&env.dls, format!("Modpack {label}"), true);
    env.ctx.request_repaint();
    std::thread::spawn(move || {
        let r = execute(src, update, &env, dl);
        mojang::finish(&env.dls, dl, r);
        env.ctx.request_repaint();
    });
}

fn execute(src: Source, update: Option<store::Instance>, env: &Env, dl: u64) -> Result<(), String> {
    let (path, project, version, icon) = match src {
        Source::File(p) => (p, String::new(), String::new(), String::new()),
        Source::Url { url, filename, project, version, icon } => {
            if !files::host_ok(&url) {
                return Err(format!("download host not allowed: {url}"));
            }
            let name = Path::new(&filename).file_name().and_then(|n| n.to_str()).ok_or("bad file name")?.to_string();
            let dest = store::root().join("modpacks").join(format!("{version}-{name}"));
            launch::fetch(&url, &dest)?;
            (dest, project, version, icon)
        }
    };
    let pack = {
        let f = std::fs::File::open(&path).map_err(|e| e.to_string())?;
        let mut z = zip::ZipArchive::new(f).map_err(|e| format!("not a zip file: {e}"))?;
        if let Some(s) = read_entry(&mut z, "modrinth.index.json") {
            parse_mrpack(&serde_json::from_str(&s).map_err(|e| e.to_string())?)?
        } else if let Some(s) = read_entry(&mut z, "manifest.json") {
            parse_curseforge(&serde_json::from_str(&s).map_err(|e| e.to_string())?)?
        } else {
            return Err("not a modpack: no modrinth.index.json or manifest.json".into());
        }
    };
    let loaded = matches!(&*env.manifest.lock().unwrap(), Some(Ok(_)));
    if !loaded {
        let fetched = mojang::fetch_manifest();
        *env.manifest.lock().unwrap() = Some(fetched);
    }
    let entry = match &*env.manifest.lock().unwrap() {
        Some(Ok(l)) => l.iter().find(|e| e.id == pack.mc).cloned().ok_or_else(|| format!("Minecraft {} is not in the version manifest", pack.mc)),
        Some(Err(e)) => Err(format!("could not load the Minecraft version manifest: {e}")),
        None => Err("could not load the Minecraft version manifest".to_string()),
    }?;

    let fresh = update.is_none();
    let mut inst = update.unwrap_or_else(|| store::Instance {
        id: store::new_id(&pack.name),
        name: pack.name.clone(),
        version: String::new(),
        kind: String::new(),
        loader: String::new(),
        loader_version: String::new(),
        max_ram: 4096,
        java: "java".into(),
        modpack_id: String::new(),
        modpack_version: String::new(),
        icon: store::random_icon(),
        extra: Default::default(),
    });
    inst.version = pack.mc.clone();
    inst.kind = entry.kind.clone();
    inst.loader = pack.loader.clone();
    inst.loader_version = pack.loader_version.clone();
    inst.modpack_id = project;
    inst.modpack_version = version;

    let id = inst.id.clone();
    let dir = store::instance_dir(&id);
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    // a new instance made from a modpack wears that modpack's icon (an update keeps whatever the player chose)
    if fresh && !icon.is_empty() {
        match apply_pack_icon(&id, &icon) {
            Ok(()) => inst.icon = "custom".into(),
            Err(e) => push_log(env, &id, format!("Could not use the modpack icon: {e}")),
        }
    }
    env.running.lock().unwrap().insert(id.clone(), None); // busy: blocks Play
    env.pending.lock().unwrap().push(inst.clone());
    env.ctx.request_repaint();
    let r = install_into(&pack, &path, &inst, &entry, &dir, env, dl);
    env.running.lock().unwrap().remove(&id);
    if let Err(e) = &r {
        push_log(env, &id, format!("ERROR: {e}"));
    }
    r
}

fn install_into(pack: &Pack, zip_path: &Path, inst: &store::Instance, entry: &VersionEntry, dir: &Path, env: &Env, dl: u64) -> Result<(), String> {
    let id = inst.id.as_str();
    let track = dir.join(".modpack_files.json");
    if let Ok(s) = std::fs::read_to_string(&track) {
        for p in serde_json::from_str::<Vec<String>>(&s).unwrap_or_default() {
            if let Some(rel) = files::safe_rel(&p) {
                let _ = std::fs::remove_file(dir.join(rel));
            }
        }
    }
    push_log(env, id, format!("Installing modpack {} ({} files)…", pack.name, pack.files.len()));
    extract_overrides(zip_path, &pack.overrides, dir)?;
    let mut jobs = Vec::new();
    let mut checks = Vec::new();
    let mut tracked = Vec::new();
    for f in &pack.files {
        let rel = files::safe_rel(&f.path).ok_or_else(|| format!("unsafe path in pack: {}", f.path))?;
        if !files::host_ok(&f.url) {
            return Err(format!("download host not allowed: {}", f.url));
        }
        let dest = dir.join(rel);
        jobs.push((f.url.clone(), dest.clone()));
        checks.push((dest, f.sha1.clone()));
        tracked.push(f.path.clone());
    }
    launch::par_fetch(jobs, 8, &env.dls, dl, &env.ctx)?;
    for (p, s) in &checks {
        files::verify(p, s)?;
    }
    std::fs::write(&track, serde_json::to_string(&tracked).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
    mojang::download_client(entry, &env.dls, &env.ctx)?;
    if inst.loader != "vanilla" {
        let log = |m: String| push_log(env, id, m);
        loader::ensure(&inst.loader, entry, &inst.loader_version, &store::resolve_java(&inst.java), &env.dls, &env.ctx, &log)?;
    }
    push_log(env, id, "Modpack ready. Press Play.".into());
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mrpack_index() {
        let idx = json!({"name":"P","dependencies":{"minecraft":"1.20.1","forge":"47.2.0"},
            "files":[{"path":"mods/a.jar","downloads":["https://cdn.modrinth.com/a.jar"],"hashes":{"sha1":"x"}},
                     {"path":"mods/s.jar","downloads":["https://cdn.modrinth.com/s.jar"],"env":{"client":"unsupported"}}]});
        let p = parse_mrpack(&idx).unwrap();
        assert_eq!((p.loader.as_str(), p.loader_version.as_str()), ("forge", "1.20.1-47.2.0"));
        assert_eq!(p.files.len(), 1);
        assert!(parse_mrpack(&json!({"dependencies":{}, "files":[]})).is_err());
    }

    #[test]
    fn cf_loaders() {
        let m = json!({"minecraft":{"version":"1.20.1","modLoaders":[{"id":"forge-47.2.0","primary":true}]}});
        assert_eq!(cf_loader(&m).unwrap(), ("1.20.1".into(), "forge".into(), "1.20.1-47.2.0".into()));
        let m = json!({"minecraft":{"version":"1.21.1","modLoaders":[{"id":"neoforge-21.1.5","primary":true}]}});
        assert_eq!(cf_loader(&m).unwrap().2, "21.1.5");
        let m = json!({"minecraft":{"version":"1.12.2","modLoaders":[]}});
        assert_eq!(cf_loader(&m).unwrap().1, "vanilla");
    }
}
