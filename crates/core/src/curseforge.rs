//! CurseForge search / versions, mapped onto the Modrinth `Hit` / `Version` types.
//! Project ids are prefixed with `cf:` so every other module can tell the sources apart.
use crate::modrinth::{Dep, Hit, Version};
use crate::store;
use serde_json::Value;

const API: &str = "https://api.curseforge.com/v1";
const GAME: &str = "432"; // Minecraft
pub const PREFIX: &str = "cf:";

pub fn available() -> bool {
    !store::curseforge_key().is_empty() || !crate::config::builtin_curseforge_key().is_empty()
}

/// Keys to try, in order: the configured one, then the built-in one (deduplicated, empty ones dropped).
pub fn keys() -> Vec<String> {
    let mut v = vec![store::curseforge_key(), crate::config::builtin_curseforge_key()];
    v.retain(|k| !k.is_empty());
    v.dedup();
    v
}

/// Runs `f(key)` with each key until one is not rejected (401/403).
pub fn with_key<T>(f: impl Fn(&str) -> Result<T, ureq::Error>) -> Result<T, String> {
    let keys = keys();
    if keys.is_empty() {
        return Err("no CurseForge API key".into());
    }
    let mut last = String::new();
    for k in &keys {
        match f(k) {
            Ok(v) => return Ok(v),
            Err(ureq::Error::Status(c, _)) if c == 401 || c == 403 => last = format!("CurseForge API: key rejected (HTTP {c})"),
            Err(e) => return Err(format!("CurseForge API: {e}")),
        }
    }
    Err(last)
}

fn get(path: &str, query: &[(&str, &str)]) -> Result<Value, String> {
    let resp = with_key(|key| {
        let mut req = ureq::get(&format!("{API}{path}")).set("x-api-key", key).set("Accept", "application/json");
        for (k, v) in query {
            req = req.query(k, v);
        }
        req.call()
    })?;
    resp.into_json().map_err(|e| e.to_string())
}

fn class_id(ptype: &str) -> &'static str {
    match ptype {
        "resourcepack" => "12",
        "shader" => "6552",
        "modpack" => "4471",
        "datapack" => "6945",
        _ => "6",
    }
}

fn loader_type(l: &str) -> Option<&'static str> {
    match l {
        "forge" => Some("1"),
        "fabric" => Some("4"),
        "quilt" => Some("5"),
        "neoforge" => Some("6"),
        _ => None,
    }
}

/// One request per accepted loader (CurseForge filters by a single loader type); no loader = one unfiltered request.
fn loader_types(loaders: &[&str]) -> Vec<Option<&'static str>> {
    if loaders.is_empty() {
        vec![None]
    } else {
        loaders.iter().map(|l| loader_type(l)).collect()
    }
}

fn parse_hit(h: &Value, ptype: &str) -> Option<Hit> {
    Some(Hit {
        id: format!("{PREFIX}{}", h["id"].as_u64()?),
        title: h["name"].as_str().unwrap_or("?").to_string(),
        desc: h["summary"].as_str().unwrap_or("").to_string(),
        author: h["authors"][0]["name"].as_str().unwrap_or("").to_string(),
        downloads: h["downloadCount"].as_f64().unwrap_or(0.0) as u64,
        ptype: ptype.to_string(),
        icon: h["logo"]["thumbnailUrl"].as_str().or_else(|| h["logo"]["url"].as_str()).unwrap_or("").to_string(),
    })
}

pub fn search(q: &str, ptype: &str, mc: Option<&str>, loaders: &[&str], by_downloads: bool) -> Result<Vec<Hit>, String> {
    let mut out: Vec<Hit> = Vec::new();
    for lt in loader_types(loaders) {
        let mut query = vec![
            ("gameId", GAME),
            ("classId", class_id(ptype)),
            ("searchFilter", q),
            ("sortField", if by_downloads { "6" } else { "2" }),
            ("sortOrder", "desc"),
            ("pageSize", "24"),
        ];
        if let Some(mc) = mc {
            query.push(("gameVersion", mc));
        }
        if let Some(lt) = lt {
            query.push(("modLoaderType", lt));
        }
        let v = get("/mods/search", &query)?;
        for h in v["data"].as_array().ok_or("bad CurseForge response")? {
            if let Some(hit) = parse_hit(h, ptype) {
                if !out.iter().any(|o| o.id == hit.id) {
                    out.push(hit);
                }
            }
        }
    }
    Ok(out)
}

fn parse_file(f: &Value) -> Option<Version> {
    let id = f["id"].as_u64()?;
    let filename = f["fileName"].as_str()?.to_string();
    // Some files hide `downloadUrl`; the CDN path is deterministic.
    let url = match f["downloadUrl"].as_str() {
        Some(u) if !u.is_empty() => u.to_string(),
        _ => format!("https://edge.forgecdn.net/files/{}/{}/{}", id / 1000, id % 1000, filename),
    };
    let gv: Vec<&str> = f["gameVersions"].as_array()?.iter().filter_map(|s| s.as_str()).collect();
    let deps = f["dependencies"]
        .as_array()
        .map(|a| {
            a.iter()
                .filter_map(|d| {
                    Some(Dep {
                        project: Some(format!("{PREFIX}{}", d["modId"].as_u64()?)),
                        version: None,
                        required: d["relationType"].as_u64() == Some(3),
                    })
                })
                .collect()
        })
        .unwrap_or_default();
    Some(Version {
        id: format!("{PREFIX}{id}"),
        project: format!("{PREFIX}{}", f["modId"].as_u64()?),
        name: f["displayName"].as_str().unwrap_or("").to_string(),
        number: filename.clone(),
        vtype: match f["releaseType"].as_u64() {
            Some(1) => "release",
            Some(2) => "beta",
            _ => "alpha",
        }
        .to_string(),
        game_versions: gv.iter().filter(|s| s.starts_with(|c: char| c.is_ascii_digit())).map(|s| s.to_string()).collect(),
        loaders: gv
            .iter()
            .map(|s| s.to_lowercase())
            .filter(|s| matches!(s.as_str(), "forge" | "fabric" | "quilt" | "neoforge"))
            .collect(),
        url,
        filename,
        sha1: f["hashes"]
            .as_array()
            .and_then(|h| h.iter().find(|h| h["algo"].as_u64() == Some(1)))
            .and_then(|h| h["value"].as_str().map(String::from)),
        deps,
    })
}

/// Files of a project (`cf:<id>`), newest first.
pub fn versions(project: &str, mc: Option<&str>, loaders: &[&str]) -> Result<Vec<Version>, String> {
    let id = project.strip_prefix(PREFIX).unwrap_or(project);
    let mut all: Vec<(String, Version)> = Vec::new();
    for lt in loader_types(loaders) {
        let mut query = vec![("pageSize", "50")];
        if let Some(mc) = mc {
            query.push(("gameVersion", mc));
        }
        if let Some(lt) = lt {
            query.push(("modLoaderType", lt));
        }
        let v = get(&format!("/mods/{id}/files"), &query)?;
        for f in v["data"].as_array().ok_or("bad CurseForge response")? {
            if let Some(ver) = parse_file(f) {
                if !all.iter().any(|(_, o)| o.id == ver.id) {
                    all.push((f["fileDate"].as_str().unwrap_or("").to_string(), ver));
                }
            }
        }
    }
    all.sort_by(|a, b| b.0.cmp(&a.0));
    Ok(all.into_iter().map(|(_, v)| v).collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn parses_file_with_missing_url() {
        let f = json!({"id": 4567890, "modId": 12, "displayName": "Mod 1.0", "fileName": "mod-1.0.jar", "releaseType": 1,
            "downloadUrl": null, "gameVersions": ["1.20.1", "Fabric", "Client"],
            "hashes": [{"value": "abc", "algo": 1}, {"value": "md5", "algo": 2}],
            "dependencies": [{"modId": 306612, "relationType": 3}, {"modId": 5, "relationType": 2}]});
        let v = parse_file(&f).unwrap();
        assert_eq!(v.url, "https://edge.forgecdn.net/files/4567/890/mod-1.0.jar");
        assert_eq!(v.project, "cf:12");
        assert_eq!(v.game_versions, vec!["1.20.1"]);
        assert_eq!(v.loaders, vec!["fabric"]);
        assert_eq!(v.sha1.as_deref(), Some("abc"));
        assert!(v.deps[0].required && !v.deps[1].required);
        assert_eq!(v.deps[0].project.as_deref(), Some("cf:306612"));
    }
}

pub fn info(id: &str) -> Result<crate::modrinth::Info, String> {
    let n = id.trim_start_matches(PREFIX);
    let m = get(&format!("/mods/{n}"), &[])?["data"].clone();
    let body = get(&format!("/mods/{n}/description"), &[])
        .ok()
        .and_then(|v| v["data"].as_str().map(crate::html::html_to_md))
        .unwrap_or_default();
    let mut versions: Vec<String> = Vec::new();
    let mut loaders: Vec<String> = Vec::new();
    for f in m["latestFilesIndexes"].as_array().cloned().unwrap_or_default() {
        if let Some(g) = f["gameVersion"].as_str() {
            if !versions.iter().any(|x| x == g) {
                versions.push(g.to_string());
            }
        }
        let l = match f["modLoader"].as_u64() {
            Some(1) => "forge",
            Some(4) => "fabric",
            Some(5) => "quilt",
            Some(6) => "neoforge",
            _ => "",
        };
        if !l.is_empty() && !loaders.iter().any(|x| x == l) {
            loaders.push(l.to_string());
        }
    }
    let mut links: Vec<(String, String)> = Vec::new();
    for (k, l) in [("websiteUrl", "CurseForge page"), ("sourceUrl", "Source"), ("issuesUrl", "Issues"), ("wikiUrl", "Wiki")] {
        if let Some(u) = m["links"][k].as_str().filter(|u| u.starts_with("http")) {
            links.push((l.to_string(), u.to_string()));
        }
    }
    let day = |k: &str| m[k].as_str().unwrap_or("").chars().take(10).collect::<String>();
    Ok(crate::modrinth::Info {
        body: if body.trim().is_empty() { m["summary"].as_str().unwrap_or("").to_string() } else { body },
        categories: m["categories"].as_array().map(|a| a.iter().filter_map(|c| c["name"].as_str().map(String::from)).collect()).unwrap_or_default(),
        loaders,
        game_versions: versions,
        license: String::new(),
        followers: m["thumbsUpCount"].as_u64().unwrap_or(0),
        published: day("dateCreated"),
        updated: day("dateModified"),
        env: String::new(),
        links,
        ..Default::default()
    })
}
