//! App data folder: storage usage + cleanup, Java test, moving the data folder (UI-free; ported from the egui settings window).
use crate::notify::Notify;
use crate::{runtime, store};
use serde::Serialize;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

const POINTER_NAME: &str = "location.json";

pub fn dir_size(p: &Path) -> u64 {
    let Ok(md) = std::fs::symlink_metadata(p) else { return 0 };
    if md.is_file() {
        return md.len();
    }
    if !md.is_dir() {
        return 0;
    }
    std::fs::read_dir(p).map(|rd| rd.flatten().map(|e| dir_size(&e.path())).sum()).unwrap_or(0)
}

fn child_dirs(p: &Path) -> Vec<PathBuf> {
    let mut v: Vec<PathBuf> = std::fs::read_dir(p).map(|rd| rd.flatten().map(|e| e.path()).filter(|p| p.is_dir()).collect()).unwrap_or_default();
    v.sort();
    v
}

fn name_of(p: &Path) -> String {
    p.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default()
}

fn remove_path(p: &Path) -> std::io::Result<()> {
    match std::fs::symlink_metadata(p) {
        Ok(m) if m.is_dir() => std::fs::remove_dir_all(p),
        Ok(_) => std::fs::remove_file(p),
        Err(_) => Ok(()),
    }
}

pub fn is_effectively_empty(dir: &Path) -> bool {
    match std::fs::read_dir(dir) {
        Ok(rd) => rd.flatten().all(|e| e.file_name() == POINTER_NAME),
        Err(_) => !dir.exists(),
    }
}

/// Canonical path even when the tail does not exist yet.
fn canon(p: &Path) -> PathBuf {
    let mut tail: Vec<std::ffi::OsString> = Vec::new();
    let mut cur = p.to_path_buf();
    loop {
        if let Ok(c) = std::fs::canonicalize(&cur) {
            let mut out = c;
            for t in tail.iter().rev() {
                out.push(t);
            }
            return out;
        }
        match (cur.file_name().map(|n| n.to_os_string()), cur.parent().map(|p| p.to_path_buf())) {
            (Some(n), Some(parent)) => {
                tail.push(n);
                cur = parent;
            }
            _ => return p.to_path_buf(),
        }
    }
}

/// Runs `java -version`; `Ok(first line)` when it works.
pub fn java_version(path: &str) -> Result<String, String> {
    let mut c = std::process::Command::new(path);
    c.arg("-version");
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        c.creation_flags(0x0800_0000);
    }
    match c.output() {
        Ok(o) => {
            let raw = if o.stderr.is_empty() { &o.stdout } else { &o.stderr };
            let text = String::from_utf8_lossy(raw).to_string();
            let first = text.lines().next().unwrap_or("").trim().to_string();
            if o.status.success() {
                Ok(first)
            } else {
                Err(first)
            }
        }
        Err(e) => Err(format!("Cannot run '{path}': {e}")),
    }
}

#[derive(Serialize, Clone)]
pub struct Item {
    pub name: String,
    pub path: String,
    pub size: u64,
}

#[derive(Serialize, Default, Clone)]
pub struct Usage {
    pub root: String,
    pub total: u64,
    pub parts: Vec<(String, u64)>,
    pub cache: Vec<Item>,
    pub unused_versions: Vec<Item>,
    pub orphans: Vec<Item>,
    pub runtimes: Vec<Item>,
}

fn item(p: PathBuf, size: u64) -> Item {
    Item { name: name_of(&p), path: p.to_string_lossy().to_string(), size }
}

/// Scans the data folder. `ids`: existing instance ids, `used_versions`: Minecraft versions instances use.
pub fn scan(ids: &[String], used_versions: &[String]) -> Usage {
    let root = store::root();
    let mut u = Usage { root: root.to_string_lossy().to_string(), total: dir_size(&root), ..Default::default() };
    for (label, dir) in [
        ("Instances", "instances"),
        ("Game versions", "versions"),
        ("Libraries", "libraries"),
        ("Assets", "assets"),
        ("Java runtimes", "runtimes"),
        ("Skins", "skins"),
        ("Modpack downloads", "modpacks"),
        ("Loader installers", "installers"),
    ] {
        u.parts.push((label.to_string(), dir_size(&root.join(dir))));
    }
    for d in ["installers", "modpacks"] {
        let p = root.join(d);
        let s = dir_size(&p);
        if s > 0 {
            u.cache.push(item(p, s));
        }
    }
    for v in child_dirs(&store::versions_dir()) {
        let name = name_of(&v);
        if name == "loaders" {
            continue;
        }
        let json = std::fs::read_to_string(v.join(format!("{name}.json"))).ok().and_then(|s| serde_json::from_str::<serde_json::Value>(&s).ok());
        let unused = match &json {
            Some(val) => {
                let base = val["inheritsFrom"].as_str().unwrap_or(&name).to_string();
                !used_versions.contains(&base)
            }
            None => false,
        };
        if unused {
            let s = dir_size(&v);
            u.unused_versions.push(item(v, s));
        } else {
            let n = v.join("natives");
            let s = dir_size(&n);
            if s > 0 {
                u.cache.push(item(n, s));
            }
        }
    }
    for r in child_dirs(&runtime::root()) {
        let s = dir_size(&r);
        if name_of(&r).ends_with(".tmp") {
            u.cache.push(item(r, s));
        } else {
            u.runtimes.push(item(r, s));
        }
    }
    for i in child_dirs(&root.join("instances")) {
        if !ids.contains(&name_of(&i)) {
            let s = dir_size(&i);
            u.orphans.push(item(i, s));
        }
    }
    u
}

/// Deletes paths inside the data folder; returns how many failed. Anything outside the data folder is refused.
pub fn delete_paths(paths: &[String]) -> Result<usize, String> {
    let root = canon(&store::root());
    let mut failed = 0;
    for p in paths {
        let c = canon(Path::new(p));
        if c == root || !c.starts_with(&root) {
            return Err(format!("Refusing to delete outside the app data folder: {p}"));
        }
        if remove_path(Path::new(p)).is_err() {
            failed += 1;
        }
    }
    Ok(failed)
}

// ---------- moving the data folder ----------

#[derive(Serialize, Default, Clone)]
pub struct Mig {
    pub running: bool,
    pub stage: String,
    pub done: u64,
    pub total: u64,
    /// `Some(Ok(message))` / `Some(Err(message))` once finished.
    pub result: Option<Result<String, String>>,
}

pub type MigState = Arc<Mutex<Mig>>;

pub fn validate(src: &Path, dst: &Path) -> Result<(), String> {
    let (a, b) = (canon(src), canon(dst));
    if a == b {
        return Err("Already using this folder.".into());
    }
    if b.starts_with(&a) {
        return Err("The new folder cannot be inside the current data folder.".into());
    }
    if a.starts_with(&b) {
        return Err("The new folder cannot contain the current data folder.".into());
    }
    if dst.exists() && !dst.is_dir() {
        return Err("The chosen path is not a folder.".into());
    }
    if !is_effectively_empty(dst) {
        return Err("The new folder must be empty.".into());
    }
    Ok(())
}

fn collect(base: &Path, rel: &Path, files: &mut Vec<(PathBuf, u64)>, dirs: &mut Vec<PathBuf>) -> Result<(), String> {
    for e in std::fs::read_dir(base.join(rel)).map_err(|e| format!("{}: {e}", rel.display()))?.flatten() {
        let r = rel.join(e.file_name());
        if rel.as_os_str().is_empty() && e.file_name() == POINTER_NAME {
            continue;
        }
        let Ok(md) = std::fs::symlink_metadata(e.path()) else { continue };
        if md.is_dir() {
            dirs.push(r.clone());
            collect(base, &r, files, dirs)?;
        } else if md.is_file() {
            files.push((r, md.len()));
        }
    }
    Ok(())
}

fn clear_contents(dir: &Path) {
    if let Ok(rd) = std::fs::read_dir(dir) {
        for e in rd.flatten() {
            if e.file_name() != POINTER_NAME {
                let _ = remove_path(&e.path());
            }
        }
    }
}

fn migrate(src: &Path, dst: &Path, delete_old: bool, mig: &MigState, ctx: &Notify) -> Result<String, String> {
    let dst_existed = dst.exists();
    let (mut files, mut dirs) = (Vec::new(), Vec::new());
    collect(src, Path::new(""), &mut files, &mut dirs)?;
    {
        let mut m = mig.lock().unwrap();
        m.total = files.iter().map(|f| f.1).sum();
        m.done = 0;
        m.stage = "Copying files…".into();
    }
    std::fs::create_dir_all(dst).map_err(|e| format!("Cannot create {}: {e}", dst.display()))?;
    let copied = (|| -> Result<(), String> {
        for d in &dirs {
            std::fs::create_dir_all(dst.join(d)).map_err(|e| format!("{}: {e}", d.display()))?;
        }
        for (rel, size) in &files {
            let to = dst.join(rel);
            if let Some(p) = to.parent() {
                std::fs::create_dir_all(p).map_err(|e| e.to_string())?;
            }
            std::fs::copy(src.join(rel), &to).map_err(|e| format!("{}: {e}", rel.display()))?;
            mig.lock().unwrap().done += size;
            ctx.request_repaint();
        }
        Ok(())
    })();
    let rollback = || {
        if dst_existed {
            clear_contents(dst);
        } else {
            let _ = std::fs::remove_dir_all(dst);
        }
    };
    if let Err(e) = copied {
        rollback();
        return Err(format!("Copy failed, nothing was changed: {e}"));
    }
    if let Err(e) = store::set_root(dst) {
        rollback();
        return Err(format!("Cannot save the new location, nothing was changed: {e}"));
    }
    let mut note = String::new();
    if delete_old {
        mig.lock().unwrap().stage = "Removing old files…".into();
        let mut first_err: Option<String> = None;
        if let Ok(rd) = std::fs::read_dir(src) {
            for e in rd.flatten() {
                if e.file_name() == POINTER_NAME {
                    continue;
                }
                if let Err(err) = remove_path(&e.path()) {
                    first_err.get_or_insert(format!("{}: {err}", e.path().display()));
                }
            }
        }
        let _ = std::fs::remove_dir(src);
        if let Some(e) = first_err {
            note = format!(" The old folder could not be fully removed ({e}).");
        }
    }
    Ok(format!("App data moved to {}.{note}", dst.display()))
}

/// Starts moving the data folder on a background thread; progress is in `mig`.
pub fn start_migration(dst: PathBuf, delete_old: bool, mig: MigState, ctx: Notify) -> Result<(), String> {
    let src = store::root();
    {
        let mut m = mig.lock().unwrap();
        if m.running {
            return Err("A move is already running".into());
        }
        validate(&src, &dst)?;
        *m = Mig { running: true, stage: "Scanning files…".into(), ..Default::default() };
    }
    std::thread::spawn(move || {
        let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| migrate(&src, &dst, delete_old, &mig, &ctx)))
            .unwrap_or_else(|_| Err("Internal error while moving".to_string()));
        let mut m = mig.lock().unwrap();
        m.running = false;
        m.result = Some(r);
        drop(m);
        ctx.request_repaint();
    });
    Ok(())
}
