//! Managed Java runtimes: picks the Java major version a Minecraft version needs and downloads a
//! matching Temurin JRE (Adoptium) into `<data dir>/EmeraldLauncher/runtimes/java-<major>` on first use.
use crate::mojang::{self, Downloads, VersionEntry};
use crate::store;
use crate::notify::Notify;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::Duration;

/// Serializes installs so Play + loader install cannot extract into the same folder at once.
static LOCK: Mutex<()> = Mutex::new(());

pub fn root() -> PathBuf {
    store::root().join("runtimes")
}

/// Maps the version json's `majorVersion` to a Java release Adoptium ships (LTS: 8, 17, 21, 25).
fn lts(major: u32) -> u32 {
    match major {
        0..=8 => 8,
        9..=17 => 17,
        18..=21 => 21,
        22..=25 => 25,
        m => m,
    }
}

fn find_java(dir: &Path, depth: u32) -> Option<PathBuf> {
    let exe = if cfg!(windows) { "java.exe" } else { "java" };
    let c = dir.join("bin").join(exe);
    if c.is_file() {
        return Some(c);
    }
    if depth == 0 {
        return None;
    }
    for e in std::fs::read_dir(dir).ok()?.flatten() {
        let p = e.path();
        if p.is_dir() {
            if let Some(f) = find_java(&p, depth - 1) {
                return Some(f);
            }
        }
    }
    None
}

fn installed(major: u32) -> Option<String> {
    find_java(&root().join(format!("java-{major}")), 4).map(|p| p.to_string_lossy().to_string())
}

fn platform() -> Result<(&'static str, &'static str), String> {
    let os = match std::env::consts::OS {
        "windows" => "windows",
        "macos" => "mac",
        "linux" => "linux",
        o => return Err(format!("unsupported OS '{o}' for auto Java")),
    };
    let arch = match std::env::consts::ARCH {
        "x86_64" => "x64",
        "aarch64" => "aarch64",
        a => return Err(format!("unsupported CPU '{a}' for auto Java")),
    };
    Ok((os, arch))
}

/// Extracts straight from the downloaded file on disk (no archive held in RAM).
fn extract(archive: &Path, dest: &Path) -> Result<(), String> {
    std::fs::create_dir_all(dest).map_err(|e| e.to_string())?;
    let file = std::fs::File::open(archive).map_err(|e| e.to_string())?;
    if cfg!(windows) {
        zip::ZipArchive::new(std::io::BufReader::new(file)).map_err(|e| e.to_string())?.extract(dest).map_err(|e| e.to_string())
    } else {
        tar::Archive::new(flate2::read::GzDecoder::new(std::io::BufReader::new(file))).unpack(dest).map_err(|e| e.to_string())
    }
}

fn download(major: u32, dls: &Downloads, ctx: &Notify, log: &dyn Fn(String)) -> Result<(), String> {
    let (os, arch) = platform()?;
    let url = format!("https://api.adoptium.net/v3/binary/latest/{major}/ga/{os}/{arch}/jre/hotspot/normal/eclipse");
    log(format!("Downloading Java {major} runtime…"));
    let id = mojang::begin(dls, format!("Java {major} runtime"), false);
    let res = (|| -> Result<(), String> {
        let agent = ureq::AgentBuilder::new()
            .user_agent("EmeraldLauncher")
            .timeout_connect(Duration::from_secs(20))
            .timeout_read(Duration::from_secs(60))
            .build();
        let resp = agent.get(&url).call().map_err(|e| format!("Java {major} download failed: {e}"))?;
        let total = resp.header("Content-Length").and_then(|v| v.parse::<u64>().ok()).unwrap_or(0);
        mojang::update(dls, id, |d| d.total = total);
        let _ = std::fs::create_dir_all(root());
        let part = root().join(format!("java-{major}.part"));
        let size = crate::files::stream_to_file(resp.into_reader(), &part, 600_000_000, |n| {
            mojang::update(dls, id, |d| d.done += n);
            ctx.request_repaint();
        })?;
        if size < 1_000_000 || (total > 0 && size != total) {
            let _ = std::fs::remove_file(&part);
            return Err("Java download is incomplete".into());
        }
        let fin = root().join(format!("java-{major}"));
        let tmp = root().join(format!("java-{major}.tmp"));
        let _ = std::fs::remove_dir_all(&tmp);
        let _ = std::fs::remove_dir_all(&fin);
        let ex = extract(&part, &tmp);
        let _ = std::fs::remove_file(&part);
        ex?;
        std::fs::rename(&tmp, &fin).map_err(|e| e.to_string())?;
        if find_java(&fin, 4).is_none() {
            return Err("Java runtime was extracted but no java executable was found".into());
        }
        Ok(())
    })();
    mojang::finish(dls, id, res.clone());
    res
}

/// Java major version the given Minecraft version needs (reads the cached version json, else fetches it).
pub fn major_for(entry: &VersionEntry) -> Result<u32, String> {
    let cached = store::versions_dir().join(&entry.id).join(format!("{}.json", entry.id));
    let v: serde_json::Value = match std::fs::read_to_string(&cached).ok().and_then(|s| serde_json::from_str(&s).ok()) {
        Some(v) => v,
        None => ureq::get(&entry.url).call().map_err(|e| e.to_string())?.into_json().map_err(|e| e.to_string())?,
    };
    Ok(v["javaVersion"]["majorVersion"].as_u64().unwrap_or(8) as u32)
}

/// Java executable to run with. `setting` is the instance's Java path: anything other than the
/// default `java` is used as is; otherwise the managed runtime for `major` is installed on demand.
pub fn ensure(setting: &str, major: u32, dls: &Downloads, ctx: &Notify, log: &dyn Fn(String)) -> Result<String, String> {
    if setting != "java" {
        return Ok(store::resolve_java(setting));
    }
    if let Some(g) = crate::settings::global_java() {
        return Ok(g);
    }
    let want = lts(major);
    let _guard = LOCK.lock().unwrap_or_else(|p| p.into_inner());
    if let Some(j) = installed(want) {
        return Ok(j);
    }
    match download(want, dls, ctx, log) {
        Ok(()) => installed(want).ok_or_else(|| "Java runtime missing after install".to_string()),
        Err(e) => {
            log(format!("{e}; falling back to system Java"));
            Ok(store::resolve_java("java"))
        }
    }
}
