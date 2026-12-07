use crate::notify::Notify;
use serde::Serialize;
use serde_json::Value;
use std::io::{Read, Write};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use crate::store;

pub const MANIFEST: &str = "https://piston-meta.mojang.com/mc/game/version_manifest_v2.json";

#[derive(Clone, Debug, Serialize)]
pub struct VersionEntry {
    pub id: String,
    pub kind: String, // release | snapshot | old_beta | old_alpha
    pub url: String,
}

#[derive(Clone, PartialEq, Debug, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Status {
    Running,
    Done,
    Failed(String),
}

#[derive(Clone, Debug, Serialize)]
pub struct Download {
    pub id: u64,
    pub label: String,
    pub done: u64,
    pub total: u64,
    pub count: bool, // true: done/total are file counts, false: bytes
    pub status: Status,
}

pub type Downloads = Arc<Mutex<Vec<Download>>>;

static NEXT_ID: AtomicU64 = AtomicU64::new(1);

fn get_text(url: &str) -> Result<String, String> {
    ureq::get(url)
        .call()
        .map_err(|e| e.to_string())?
        .into_string()
        .map_err(|e| e.to_string())
}

pub fn fetch_manifest() -> Result<Vec<VersionEntry>, String> {
    let v: Value = serde_json::from_str(&get_text(MANIFEST)?).map_err(|e| e.to_string())?;
    let arr = v["versions"].as_array().ok_or("bad manifest")?;
    Ok(arr
        .iter()
        .filter_map(|e| {
            Some(VersionEntry {
                id: e["id"].as_str()?.to_string(),
                kind: e["type"].as_str()?.to_string(),
                url: e["url"].as_str()?.to_string(),
            })
        })
        .collect())
}

pub fn update(dls: &Downloads, id: u64, f: impl FnOnce(&mut Download)) {
    if let Ok(mut g) = dls.lock() {
        if let Some(d) = g.iter_mut().find(|d| d.id == id) {
            f(d);
        }
    }
}

/// Downloads the vanilla client jar + version json in a background thread.
pub fn start_client_download(entry: VersionEntry, dls: Downloads, ctx: Notify) {
    let id = NEXT_ID.fetch_add(1, Ordering::Relaxed);
    if let Ok(mut g) = dls.lock() {
        g.push(Download {
            id,
            label: format!("Minecraft {}", entry.id),
            done: 0,
            total: 0,
            count: false,
            status: Status::Running,
        });
    }
    ctx.request_repaint();
    std::thread::spawn(move || {
        let res = run(&entry, &dls, id, &ctx);
        update(&dls, id, |d| {
            d.status = match res {
                Ok(()) => Status::Done,
                Err(e) => Status::Failed(e),
            }
        });
        ctx.request_repaint();
    });
}

/// Blocking variant of `start_client_download`, used before installing a mod loader.
pub fn download_client(entry: &VersionEntry, dls: &Downloads, ctx: &Notify) -> Result<(), String> {
    let json = store::versions_dir().join(&entry.id).join(format!("{}.json", entry.id));
    if store::jar_path(&entry.id).exists() && json.exists() {
        return Ok(());
    }
    let id = begin(dls, format!("Minecraft {}", entry.id), false);
    let res = run(entry, dls, id, ctx);
    finish(dls, id, res.clone());
    res
}

fn run(entry: &VersionEntry, dls: &Downloads, id: u64, ctx: &Notify) -> Result<(), String> {
    let dir = store::versions_dir().join(&entry.id);
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let jar = store::jar_path(&entry.id);
    if jar.exists() && dir.join(format!("{}.json", entry.id)).exists() {
        update(dls, id, |d| {
            d.done = 1;
            d.total = 1;
        });
        return Ok(());
    }
    let vjson = get_text(&entry.url)?;
    std::fs::write(dir.join(format!("{}.json", entry.id)), &vjson).map_err(|e| e.to_string())?;
    let v: Value = serde_json::from_str(&vjson).map_err(|e| e.to_string())?;
    let client = &v["downloads"]["client"];
    let url = client["url"].as_str().ok_or("no client jar for this version")?;
    let total = client["size"].as_u64().unwrap_or(0);
    update(dls, id, |d| d.total = total);

    let resp = ureq::get(url).call().map_err(|e| e.to_string())?;
    let mut reader = resp.into_reader();
    let tmp = jar.with_extension("part");
    let mut file = std::fs::File::create(&tmp).map_err(|e| e.to_string())?;
    let mut buf = [0u8; 65536];
    let mut done = 0u64;
    loop {
        let n = reader.read(&mut buf).map_err(|e| e.to_string())?;
        if n == 0 {
            break;
        }
        file.write_all(&buf[..n]).map_err(|e| e.to_string())?;
        done += n as u64;
        update(dls, id, |d| d.done = done);
        ctx.request_repaint();
    }
    drop(file);
    std::fs::rename(&tmp, &jar).map_err(|e| e.to_string())?;
    Ok(())
}

pub fn begin(dls: &Downloads, label: String, count: bool) -> u64 {
    let id = NEXT_ID.fetch_add(1, Ordering::Relaxed);
    if let Ok(mut g) = dls.lock() {
        g.push(Download { id, label, done: 0, total: 0, count, status: Status::Running });
    }
    id
}

pub fn finish(dls: &Downloads, id: u64, res: Result<(), String>) {
    update(dls, id, |d| {
        d.status = match res {
            Ok(()) => Status::Done,
            Err(e) => Status::Failed(e),
        }
    });
}
