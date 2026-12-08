//! Mod loaders: Fabric / Quilt (meta profile json), Forge / NeoForge (official installer).
use crate::launch::{self, fetch};
use crate::mojang::{self, Downloads, VersionEntry};
use crate::store;
use crate::notify::Notify;
use serde_json::Value;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::Command;

pub const LOADERS: [(&str, &str); 5] = [
    ("vanilla", "Vanilla"),
    ("fabric", "Fabric"),
    ("quilt", "Quilt"),
    ("forge", "Forge"),
    ("neoforge", "NeoForge"),
];

const FABRIC: &str = "https://meta.fabricmc.net/v2/versions/loader";
const QUILT: &str = "https://meta.quiltmc.org/v3/versions/loader";
const FORGE_META: &str = "https://files.minecraftforge.net/net/minecraftforge/forge/maven-metadata.json";
const FORGE_MAVEN: &str = "https://maven.minecraftforge.net/net/minecraftforge/forge";
const NEO_META: &str = "https://maven.neoforged.net/api/maven/versions/releases/net/neoforged/neoforge";
const NEO_MAVEN: &str = "https://maven.neoforged.net/releases/net/neoforged/neoforge";
const MOJANG_LIBS: &str = "https://libraries.minecraft.net/";

pub fn label(loader: &str) -> &'static str {
    LOADERS.iter().find(|l| l.0 == loader).map(|l| l.1).unwrap_or("Vanilla")
}

fn get_json(url: &str) -> Result<Value, String> {
    let text = ureq::get(url)
        .set("User-Agent", "kintil555/EmeraldLauncher/0.1")
        .call()
        .map_err(|e| format!("{url}: {e}"))?
        .into_string()
        .map_err(|e| e.to_string())?;
    serde_json::from_str(&text).map_err(|e| format!("{url}: {e}"))
}

fn enc(s: &str) -> String {
    s.replace(' ', "%20")
}

/// Sort key: numeric parts, then release above pre-release.
fn ver_key(v: &str) -> (Vec<u64>, bool, Vec<u64>) {
    let nums = |s: &str| s.split(|c: char| !c.is_ascii_digit()).filter_map(|p| p.parse().ok()).collect();
    match v.split_once('-') {
        Some((base, pre)) if pre.contains("beta") || pre.contains("alpha") || pre.contains("pre") || pre.contains("rc") => {
            (nums(base), false, nums(pre))
        }
        _ => (nums(v), true, Vec::new()),
    }
}

/// NeoForge version prefix for a Minecraft release ("1.21.1" -> "21.1.", "26.2" -> "26.2.0.").
fn neo_prefix(mc: &str) -> Option<String> {
    let p: Vec<u32> = mc.split('.').map(|s| s.parse().ok()).collect::<Option<_>>()?;
    match p.as_slice() {
        [1, minor] => Some(format!("{minor}.0.")),
        [1, minor, patch] => Some(format!("{minor}.{patch}.")),
        [year, drop] if *year >= 26 => Some(format!("{year}.{drop}.0.")),
        [year, drop, patch] if *year >= 26 => Some(format!("{year}.{drop}.{patch}.")),
        _ => None,
    }
}

/// Loader versions available for a Minecraft version, newest first.
pub fn versions(loader: &str, mc: &str) -> Result<Vec<String>, String> {
    let strings = |v: &Value| -> Vec<String> {
        v.as_array().map(|a| a.iter().filter_map(|s| s.as_str().map(String::from)).collect()).unwrap_or_default()
    };
    let mut out: Vec<String> = match loader {
        "fabric" | "quilt" => {
            let base = if loader == "fabric" { FABRIC } else { QUILT };
            get_json(&format!("{base}/{}", enc(mc)))?
                .as_array()
                .ok_or("bad loader list")?
                .iter()
                .filter_map(|e| e["loader"]["version"].as_str().map(String::from))
                .collect()
        }
        "forge" => strings(&get_json(FORGE_META)?[mc]),
        "neoforge" => match neo_prefix(mc) {
            Some(prefix) => {
                let mut l = strings(&get_json(NEO_META)?["versions"]);
                l.retain(|v| v.starts_with(&prefix));
                l
            }
            None => Vec::new(),
        },
        _ => Vec::new(),
    };
    out.sort_by_key(|v| std::cmp::Reverse(ver_key(v)));
    Ok(out)
}

/// Minecraft versions a loader supports (one request per loader; the caller caches the result).
/// `all_mc` is the Mojang manifest, needed to map NeoForge's own version numbers back to Minecraft ones.
pub fn game_versions(loader: &str, all_mc: &[String]) -> Result<Vec<String>, String> {
    match loader {
        "vanilla" => Ok(all_mc.to_vec()),
        "fabric" | "quilt" => {
            let base = if loader == "fabric" { "https://meta.fabricmc.net/v2/versions/game" } else { "https://meta.quiltmc.org/v3/versions/game" };
            Ok(get_json(base)?
                .as_array()
                .ok_or("bad game list")?
                .iter()
                .filter_map(|e| e["version"].as_str().map(String::from))
                .collect())
        }
        "forge" => Ok(get_json(FORGE_META)?
            .as_object()
            .ok_or("bad forge metadata")?
            .iter()
            .filter(|(_, v)| v.as_array().is_some_and(|a| !a.is_empty()))
            .map(|(k, _)| k.clone())
            .collect()),
        "neoforge" => {
            let neo: Vec<String> = get_json(NEO_META)?["versions"]
                .as_array()
                .map(|a| a.iter().filter_map(|s| s.as_str().map(String::from)).collect())
                .unwrap_or_default();
            Ok(all_mc
                .iter()
                .filter(|mc| neo_prefix(mc).is_some_and(|p| neo.iter().any(|v| v.starts_with(&p))))
                .cloned()
                .collect())
        }
        _ => Err(format!("Unknown loader {loader}")),
    }
}

/// Newest stable version, or the newest one when only pre-releases exist.
pub fn preferred(list: &[String]) -> String {
    list.iter().find(|v| ver_key(v).1).or_else(|| list.first()).cloned().unwrap_or_default()
}

fn marker(loader: &str, mc: &str, lv: &str) -> PathBuf {
    store::versions_dir().join("loaders").join(format!("{loader}-{mc}-{lv}.txt"))
}

fn profile_path(id: &str) -> PathBuf {
    store::versions_dir().join(id).join(format!("{id}.json"))
}

/// Profile id of a completed install.
pub fn installed(loader: &str, mc: &str, lv: &str) -> Option<String> {
    let id = std::fs::read_to_string(marker(loader, mc, lv)).ok()?;
    profile_path(&id).exists().then_some(id)
}

fn safe_id(id: &str) -> Result<(), String> {
    if id.is_empty() || id.contains(['/', '\\']) || id.contains("..") {
        return Err(format!("unsafe profile id '{id}'"));
    }
    Ok(())
}

/// "group:artifact:version[:classifier][@ext]" -> maven repository path.
pub fn maven_path(name: &str) -> Option<String> {
    let (coord, ext) = name.split_once('@').unwrap_or((name, "jar"));
    let p: Vec<&str> = coord.split(':').collect();
    if p.len() < 3 {
        return None;
    }
    let classifier = p.get(3).map(|c| format!("-{c}")).unwrap_or_default();
    Some(format!("{}/{}/{}/{}-{}{classifier}.{ext}", p[0].replace('.', "/"), p[1], p[2], p[1], p[2]))
}

/// (relative path, download url) of a library's main artifact. Empty url: generated by an installer.
pub fn artifact(lib: &Value) -> Option<(String, String)> {
    let art = &lib["downloads"]["artifact"];
    if let Some(url) = art["url"].as_str() {
        let path = art["path"].as_str().map(String::from).or_else(|| lib["name"].as_str().and_then(maven_path))?;
        return Some((path, url.to_string()));
    }
    if lib.get("downloads").is_some() {
        return None; // natives-only entry
    }
    let path = maven_path(lib["name"].as_str()?)?;
    let base = lib["url"].as_str().unwrap_or(MOJANG_LIBS);
    let url = format!("{}/{path}", base.trim_end_matches('/'));
    Some((path, url))
}

/// group:artifact[:classifier], so a loader library replaces the vanilla one of any version.
fn lib_key(lib: &Value) -> String {
    let name = lib["name"].as_str().unwrap_or("");
    let p: Vec<&str> = name.split(':').collect();
    let mut key = p.iter().take(2).copied().collect::<Vec<_>>().join(":");
    if let Some(c) = p.get(3) {
        key = format!("{key}:{c}");
    }
    if lib.get("natives").is_some() {
        key.push_str(":natives");
    }
    key
}

/// Applies a loader profile (`inheritsFrom`) on top of the vanilla version json.
pub fn merge(parent: &Value, child: &Value) -> Value {
    let mut out = parent.clone();
    for key in ["id", "mainClass", "minecraftArguments", "type"] {
        if let Some(v) = child.get(key) {
            out[key] = v.clone();
        }
    }
    let mut libs: Vec<Value> = child["libraries"].as_array().cloned().unwrap_or_default();
    let keys: std::collections::HashSet<String> = libs.iter().map(lib_key).collect();
    if let Some(base) = parent["libraries"].as_array() {
        libs.extend(base.iter().filter(|l| !keys.contains(&lib_key(l))).cloned());
    }
    out["libraries"] = Value::Array(libs);
    for key in ["jvm", "game"] {
        if let Some(extra) = child["arguments"][key].as_array() {
            let mut all = parent["arguments"][key].as_array().cloned().unwrap_or_default();
            all.extend(extra.iter().cloned());
            out["arguments"][key] = Value::Array(all);
        }
    }
    out
}

/// Fabric / Quilt: store the profile json and download its libraries.
fn install_meta(base: &str, mc: &str, lv: &str, dls: &Downloads, ctx: &Notify) -> Result<String, String> {
    let profile = get_json(&format!("{base}/{}/{}/profile/json", enc(mc), enc(lv)))?;
    let id = profile["id"].as_str().ok_or("profile without id")?.to_string();
    safe_id(&id)?;
    let libs_dir = store::root().join("libraries");
    let jobs: Vec<(String, PathBuf)> = profile["libraries"]
        .as_array()
        .ok_or("profile without libraries")?
        .iter()
        .filter_map(artifact)
        .filter(|(_, url)| !url.is_empty())
        .map(|(path, url)| (url, libs_dir.join(path)))
        .collect();
    let dl = mojang::begin(dls, format!("Loader libraries {id}"), true);
    let r = launch::par_fetch(jobs, 8, dls, dl, ctx);
    mojang::finish(dls, dl, r.clone());
    r?;
    let dest = profile_path(&id);
    std::fs::create_dir_all(store::versions_dir().join(&id)).map_err(|e| e.to_string())?;
    std::fs::write(dest, profile.to_string()).map_err(|e| e.to_string())?;
    Ok(id)
}

/// Reads the profile id from the installer's install_profile.json.
fn installer_profile_id(jar: &Path) -> Result<String, String> {
    let f = std::fs::File::open(jar).map_err(|e| e.to_string())?;
    let mut z = zip::ZipArchive::new(f).map_err(|e| format!("bad installer jar: {e}"))?;
    let mut text = String::new();
    z.by_name("install_profile.json")
        .map_err(|e| format!("installer has no install_profile.json: {e}"))?
        .read_to_string(&mut text)
        .map_err(|e| e.to_string())?;
    let v: Value = serde_json::from_str(&text).map_err(|e| e.to_string())?;
    if v.get("versionInfo").is_some() {
        return Err("This old Forge version uses a legacy installer, which is not supported. Pick a newer one.".into());
    }
    let id = v["version"].as_str().ok_or("installer profile has no version id")?.to_string();
    safe_id(&id)?;
    Ok(id)
}

/// Forge / NeoForge: run the official installer against the launcher root.
fn install_jar(url: &str, java: &str, name: &str, log: &dyn Fn(String)) -> Result<String, String> {
    let root = store::root();
    let jar = root.join("installers").join(format!("{name}.jar"));
    log(format!("Downloading installer {name}…"));
    fetch(url, &jar)?;
    let id = installer_profile_id(&jar)?;
    // The installers refuse to run without a launcher profile file.
    let profiles = root.join("launcher_profiles.json");
    if !profiles.exists() {
        std::fs::write(&profiles, r#"{"profiles":{}}"#).map_err(|e| e.to_string())?;
    }
    log("Running installer (this can take a few minutes)…".into());
    let mut cmd = Command::new(java);
    cmd.arg("-jar").arg(&jar).arg("--installClient").arg(&root).current_dir(root.join("installers"));
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000);
    }
    let out = cmd.output().map_err(|e| format!("cannot start '{java}': {e}"))?;
    if !out.status.success() {
        let text = format!("{}\n{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
        let lines: Vec<&str> = text.lines().filter(|l| !l.trim().is_empty()).collect();
        for l in &lines[lines.len().saturating_sub(15)..] {
            log(l.to_string());
        }
        return Err(format!("installer failed: {}", out.status));
    }
    if !profile_path(&id).exists() {
        return Err(format!("installer finished but profile '{id}' was not created"));
    }
    Ok(id)
}

/// Installs the loader if needed and returns its profile id. Needs the vanilla files first.
pub fn ensure(
    loader: &str,
    entry: &VersionEntry,
    lv: &str,
    java: &str,
    dls: &Downloads,
    ctx: &Notify,
    log: &dyn Fn(String),
) -> Result<String, String> {
    let mc = entry.id.as_str();
    if lv.is_empty() {
        return Err(format!("no {} version selected", label(loader)));
    }
    safe_id(lv)?;
    if let Some(id) = installed(loader, mc, lv) {
        return Ok(id);
    }
    mojang::download_client(entry, dls, ctx)?;
    log(format!("Installing {} {lv}…", label(loader)));
    let step = mojang::begin(dls, format!("{} {lv}", label(loader)), true);
    mojang::update(dls, step, |d| d.total = 1);
    ctx.request_repaint();
    let res = match loader {
        "fabric" => install_meta(FABRIC, mc, lv, dls, ctx),
        "quilt" => install_meta(QUILT, mc, lv, dls, ctx),
        "forge" => install_jar(&format!("{FORGE_MAVEN}/{lv}/forge-{lv}-installer.jar"), java, &format!("forge-{lv}"), log),
        "neoforge" => install_jar(&format!("{NEO_MAVEN}/{lv}/neoforge-{lv}-installer.jar"), java, &format!("neoforge-{lv}"), log),
        other => Err(format!("unknown loader '{other}'")),
    };
    let res = res.and_then(|id| {
        let m = marker(loader, mc, lv);
        std::fs::create_dir_all(store::versions_dir().join("loaders")).map_err(|e| e.to_string())?;
        std::fs::write(m, &id).map_err(|e| e.to_string())?;
        Ok(id)
    });
    mojang::update(dls, step, |d| d.done = 1);
    mojang::finish(dls, step, res.as_ref().map(|_| ()).map_err(Clone::clone));
    ctx.request_repaint();
    if res.is_ok() {
        log(format!("{} {lv} installed", label(loader)));
    }
    res
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn maven_paths() {
        assert_eq!(
            maven_path("net.fabricmc:fabric-loader:0.16.0").unwrap(),
            "net/fabricmc/fabric-loader/0.16.0/fabric-loader-0.16.0.jar"
        );
        assert_eq!(maven_path("a.b:c:1:client@zip").unwrap(), "a/b/c/1/c-1-client.zip");
    }

    #[test]
    fn neoforge_prefixes() {
        assert_eq!(neo_prefix("1.21.1").unwrap(), "21.1.");
        assert_eq!(neo_prefix("1.21").unwrap(), "21.0.");
        assert_eq!(neo_prefix("26.2").unwrap(), "26.2.0.");
        assert_eq!(neo_prefix("26.1.2").unwrap(), "26.1.2.");
        assert!(neo_prefix("24w14a").is_none());
    }

    #[test]
    fn prefers_stable() {
        let mut l: Vec<String> = ["0.9.0", "0.10.0-beta.1", "0.10.0", "0.2.0"].iter().map(|s| s.to_string()).collect();
        l.sort_by_key(|v| std::cmp::Reverse(ver_key(v)));
        assert_eq!(l, ["0.10.0", "0.10.0-beta.1", "0.9.0", "0.2.0"]);
        assert_eq!(preferred(&["2.0.0-beta".to_string(), "1.0.0".to_string()]), "1.0.0");
    }

    #[test]
    fn merges_profile() {
        let parent = json!({"id":"1.21","mainClass":"Main","libraries":[{"name":"g:asm:1"},{"name":"g:keep:1"}],
            "arguments":{"game":["--a"],"jvm":["-x"]}});
        let child = json!({"id":"fabric","mainClass":"Knot","libraries":[{"name":"g:asm:2","url":"https://m/"}],
            "arguments":{"jvm":["-y"]}});
        let m = merge(&parent, &child);
        assert_eq!(m["mainClass"], "Knot");
        assert_eq!(m["libraries"].as_array().unwrap().len(), 2);
        assert_eq!(m["arguments"]["jvm"], json!(["-x", "-y"]));
        assert_eq!(m["arguments"]["game"], json!(["--a"]));
        assert_eq!(artifact(&m["libraries"][0]).unwrap().1, "https://m/g/asm/2/asm-2.jar");
    }
}
