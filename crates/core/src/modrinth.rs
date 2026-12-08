use serde_json::Value;

const API: &str = "https://api.modrinth.com/v2";
const UA: &str = "kintil555/EmeraldLauncher/0.2";

#[derive(Clone, serde::Serialize)]
pub struct Hit {
    pub id: String,
    pub title: String,
    pub desc: String,
    pub author: String,
    pub downloads: u64,
    pub ptype: String,
    pub icon: String,
}

#[derive(Clone, serde::Serialize)]
pub struct Dep {
    pub project: Option<String>,
    pub version: Option<String>,
    pub required: bool,
}

#[derive(Clone, serde::Serialize)]
pub struct Version {
    pub id: String,
    pub project: String,
    pub name: String,
    pub number: String,
    pub vtype: String,
    pub game_versions: Vec<String>,
    pub loaders: Vec<String>,
    pub url: String,
    pub filename: String,
    pub sha1: Option<String>,
    pub deps: Vec<Dep>,
}

impl Version {
    pub fn label(&self) -> String {
        let mc = self.game_versions.last().map(String::as_str).unwrap_or("?");
        let title = if self.name.is_empty() { &self.number } else { &self.name };
        format!("{title}  ({mc}, {})", self.loaders.join("/"))
    }
}

/// One shared agent: keep-alive connection pool (no TLS handshake per request) and hard timeouts, so a stalled
/// request can never leave a page loading forever. This is what the Modrinth App's HTTP layer does too.
fn agent() -> &'static ureq::Agent {
    static AGENT: std::sync::OnceLock<ureq::Agent> = std::sync::OnceLock::new();
    AGENT.get_or_init(|| {
        ureq::AgentBuilder::new()
            .timeout_connect(std::time::Duration::from_secs(8))
            .timeout_read(std::time::Duration::from_secs(20))
            .timeout_write(std::time::Duration::from_secs(10))
            .max_idle_connections_per_host(8)
            .build()
    })
}

fn get(path: &str, query: &[(&str, &str)]) -> Result<Value, String> {
    let mut req = agent().get(&format!("{API}{path}")).set("User-Agent", UA);
    for (k, v) in query {
        req = req.query(k, v);
    }
    let body = req.call().map_err(|e| e.to_string())?.into_string().map_err(|e| e.to_string())?;
    serde_json::from_str(&body).map_err(|e| e.to_string())
}

fn strings(v: &Value) -> Vec<String> {
    v.as_array().map(|a| a.iter().filter_map(|s| s.as_str().map(String::from)).collect()).unwrap_or_default()
}

/// Search filters, with the same meaning as on Modrinth.
#[derive(Clone, Default, serde::Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Filters {
    /// Categories a project must all have.
    pub include: Vec<String>,
    /// Categories a project must not have.
    pub exclude: Vec<String>,
    /// Categories of which one is enough (resource pack resolutions).
    pub any: Vec<String>,
    pub client: bool,
    pub server: bool,
    pub open_source: bool,
    /// relevance (default), downloads, follows, newest, updated
    pub sort: String,
}

impl Filters {
    /// True when results are narrowed by something only Modrinth understands.
    pub fn restricts(&self) -> bool {
        !(self.include.is_empty() && self.exclude.is_empty() && self.any.is_empty()) || self.client || self.server || self.open_source
    }

    pub fn index(&self) -> &str {
        match self.sort.as_str() {
            s @ ("downloads" | "follows" | "newest" | "updated") => s,
            _ => "relevance",
        }
    }

    /// Appends the facet groups: groups are ANDed, entries inside a group are ORed.
    fn facets(&self, out: &mut Vec<Vec<String>>) {
        out.extend(self.include.iter().map(|c| vec![format!("categories:{c}")]));
        out.extend(self.exclude.iter().map(|c| vec![format!("categories!={c}")]));
        if !self.any.is_empty() {
            out.push(self.any.iter().map(|c| format!("categories:{c}")).collect());
        }
        let env: &[&str] = match (self.client, self.server) {
            (true, true) => &["client_only_server_optional", "server_only_client_optional", "client_and_server", "client_or_server", "client_or_server_prefers_both"],
            (true, false) => &["client_only", "client_only_server_optional", "client_or_server_prefers_both", "client_or_server"],
            (false, true) => &["server_only", "dedicated_server_only", "server_only_client_optional", "client_or_server_prefers_both", "client_or_server"],
            (false, false) => &[],
        };
        if !env.is_empty() {
            out.push(env.iter().map(|e| format!("environment:{e}")).collect());
        }
        if self.open_source {
            out.push(vec!["open_source:true".into()]);
        }
    }
}

#[derive(Clone, serde::Serialize, serde::Deserialize)]
pub struct Category {
    /// Inline SVG markup.
    pub icon: String,
    pub name: String,
    pub project_type: String,
    pub header: String,
}

/// Modrinth's category list, fetched once per session.
pub fn categories() -> Result<Vec<Category>, String> {
    static CACHE: std::sync::OnceLock<Vec<Category>> = std::sync::OnceLock::new();
    if let Some(c) = CACHE.get() {
        return Ok(c.clone());
    }
    let list: Vec<Category> = serde_json::from_value(get("/tag/category", &[])?).map_err(|e| e.to_string())?;
    Ok(CACHE.get_or_init(|| list).clone())
}

/// Search by project type; `mc` / `loaders` narrow results to an instance.
pub fn search(q: &str, ptype: &str, mc: Option<&str>, loaders: &[&str], filters: &Filters) -> Result<Vec<Hit>, String> {
    let mut facets = vec![vec![format!("project_type:{ptype}")]];
    if let Some(mc) = mc {
        facets.push(vec![format!("versions:{mc}")]);
    }
    if !loaders.is_empty() {
        facets.push(loaders.iter().map(|l| format!("categories:{l}")).collect());
    }
    filters.facets(&mut facets);
    let facets = serde_json::to_string(&facets).map_err(|e| e.to_string())?;
    let v = get("/search", &[("query", q), ("limit", "24"), ("index", filters.index()), ("facets", &facets)])?;
    let hits = v["hits"].as_array().ok_or("bad response")?;
    Ok(hits
        .iter()
        .filter_map(|h| {
            Some(Hit {
                id: h["project_id"].as_str()?.to_string(),
                title: h["title"].as_str().unwrap_or("?").to_string(),
                desc: h["description"].as_str().unwrap_or("").to_string(),
                author: h["author"].as_str().unwrap_or("").to_string(),
                downloads: h["downloads"].as_u64().unwrap_or(0),
                ptype: h["project_type"].as_str().unwrap_or(ptype).to_string(),
                icon: h["icon_url"].as_str().unwrap_or("").to_string(),
            })
        })
        .collect())
}

/// Full project details for the description page.
#[derive(Clone, Default, serde::Serialize)]
pub struct Info {
    pub body: String,
    pub categories: Vec<String>,
    pub loaders: Vec<String>,
    pub game_versions: Vec<String>,
    pub license: String,
    pub followers: u64,
    pub published: String,
    pub updated: String,
    pub env: String,
    pub links: Vec<(String, String)>,
    /// Raw `client_side` / `server_side` values (required, optional, unsupported).
    pub client: String,
    pub server: String,
    pub donations: Vec<(String, String)>,
    pub gallery: Vec<GalleryImage>,
    /// (username, role)
    pub members: Vec<(String, String)>,
    pub versions: Vec<VersionRow>,
}

#[derive(Clone, Default, serde::Serialize)]
pub struct GalleryImage {
    pub url: String,
    pub title: String,
    pub desc: String,
}

/// One row of the project's version list (read-only overview).
#[derive(Clone, Default, serde::Serialize)]
pub struct VersionRow {
    pub id: String,
    pub url: String,
    pub filename: String,
    pub name: String,
    pub number: String,
    pub vtype: String,
    pub game_versions: Vec<String>,
    pub loaders: Vec<String>,
    pub downloads: u64,
    pub date: String,
}

/// Project page data: ONE request (`/project/{id}` already carries the description), like the Modrinth App, which
/// renders as soon as the project arrives. Members (`members`) and the version list (`version_rows`) are separate,
/// later requests so they can never delay the description.
pub fn project(id: &str) -> Result<Info, String> {
    let v = get(&format!("/project/{id}"), &[])?;
    let mut links: Vec<(String, String)> = Vec::new();
    for (k, l) in [("source_url", "Source"), ("issues_url", "Issues"), ("wiki_url", "Wiki"), ("discord_url", "Discord")] {
        if let Some(u) = v[k].as_str().filter(|u| u.starts_with("http")) {
            links.push((l.to_string(), u.to_string()));
        }
    }
    links.push(("Modrinth page".to_string(), format!("https://modrinth.com/project/{id}")));
    let mut cats = strings(&v["categories"]);
    cats.extend(strings(&v["additional_categories"]));
    let day = |k: &str| v[k].as_str().unwrap_or("").chars().take(10).collect::<String>();
    let env = match (v["client_side"].as_str(), v["server_side"].as_str()) {
        (Some(c), Some(s)) => format!("Client: {c}  •  Server: {s}"),
        _ => String::new(),
    };
    let donations: Vec<(String, String)> = v["donation_urls"]
        .as_array()
        .map(|a| {
            a.iter()
                .filter_map(|d| Some((d["platform"].as_str().unwrap_or("Donate").to_string(), d["url"].as_str()?.to_string())))
                .collect()
        })
        .unwrap_or_default();
    let mut gallery_raw: Vec<(bool, i64, GalleryImage)> = v["gallery"]
        .as_array()
        .map(|a| {
            a.iter()
                .filter_map(|g| {
                    let url = g["url"].as_str()?.to_string();
                    Some((
                        g["featured"].as_bool().unwrap_or(false),
                        g["ordering"].as_i64().unwrap_or(0),
                        GalleryImage {
                            url,
                            title: g["title"].as_str().unwrap_or("").to_string(),
                            desc: g["description"].as_str().unwrap_or("").to_string(),
                        },
                    ))
                })
                .collect()
        })
        .unwrap_or_default();
    gallery_raw.sort_by_key(|(featured, ordering, _)| (!*featured, *ordering));
    let gallery: Vec<GalleryImage> = gallery_raw.into_iter().map(|(_, _, g)| g).collect();
    Ok(Info {
        client: v["client_side"].as_str().unwrap_or("").to_string(),
        server: v["server_side"].as_str().unwrap_or("").to_string(),
        donations,
        gallery,
        members: Vec::new(),
        versions: Vec::new(),
        body: v["body"].as_str().unwrap_or("").to_string(),
        categories: cats,
        loaders: strings(&v["loaders"]),
        game_versions: strings(&v["game_versions"]),
        license: v["license"]["name"].as_str().or_else(|| v["license"]["id"].as_str()).unwrap_or("").to_string(),
        followers: v["followers"].as_u64().unwrap_or(0),
        published: day("published"),
        updated: day("updated"),
        env,
        links,
    })
}

/// Team members of a project as `(username, role)`; loaded after the page is already showing.
pub fn members(id: &str) -> Result<Vec<(String, String)>, String> {
    Ok(get(&format!("/project/{id}/members"), &[])?
        .as_array()
        .map(|a| {
            a.iter()
                .filter_map(|m| Some((m["user"]["username"].as_str()?.to_string(), m["role"].as_str().unwrap_or("").to_string())))
                .collect()
        })
        .unwrap_or_default())
}

/// Version overview for the project page, newest first, without changelogs (they are most of the payload).
pub fn version_rows(id: &str) -> Result<Vec<VersionRow>, String> {
    let rows = get(&format!("/project/{id}/version"), &[("include_changelog", "false")])?
        .as_array()
        .ok_or("bad version list")?
        .iter()
        .take(200)
        .map(|x| VersionRow {
            id: x["id"].as_str().unwrap_or("").to_string(),
            url: primary_file(x).map(|f| f["url"].as_str().unwrap_or("").to_string()).unwrap_or_default(),
            filename: primary_file(x).map(|f| f["filename"].as_str().unwrap_or("").to_string()).unwrap_or_default(),
            name: x["name"].as_str().unwrap_or("").to_string(),
            number: x["version_number"].as_str().unwrap_or("").to_string(),
            vtype: x["version_type"].as_str().unwrap_or("release").to_string(),
            game_versions: strings(&x["game_versions"]),
            loaders: strings(&x["loaders"]),
            downloads: x["downloads"].as_u64().unwrap_or(0),
            date: x["date_published"].as_str().unwrap_or("").chars().take(10).collect(),
        })
        .collect();
    Ok(rows)
}

/// The primary file of a raw version object (first file when none is flagged).
fn primary_file(v: &Value) -> Option<&Value> {
    let files = v["files"].as_array()?;
    files.iter().find(|f| f["primary"].as_bool() == Some(true)).or_else(|| files.first())
}

/// The installed version behind each file hash (`POST /version_files`), to learn its release channel.
pub fn versions_by_hashes(hashes: &[String]) -> Result<std::collections::HashMap<String, Version>, String> {
    let mut out = std::collections::HashMap::new();
    if hashes.is_empty() {
        return Ok(out);
    }
    let resp = agent()
        .post(&format!("{API}/version_files"))
        .set("User-Agent", UA)
        .send_json(serde_json::json!({ "hashes": hashes, "algorithm": "sha1" }))
        .map_err(|e| e.to_string())?;
    let v: Value = resp.into_json().map_err(|e| e.to_string())?;
    if let Some(o) = v.as_object() {
        for (h, x) in o {
            if let Some(p) = parse_version(x) {
                out.insert(h.clone(), p);
            }
        }
    }
    Ok(out)
}

/// Newest compatible version for each file hash (`POST /version_files/update`, the call the Modrinth App uses for
/// its update check). Hashes Modrinth does not know are simply absent from the result.
pub fn latest_for_hashes(hashes: &[String], loaders: &[&str], mc: &str, types: &[&str]) -> Result<std::collections::HashMap<String, Version>, String> {
    let mut out = std::collections::HashMap::new();
    if hashes.is_empty() {
        return Ok(out);
    }
    let body = serde_json::json!({ "hashes": hashes, "algorithm": "sha1", "loaders": loaders, "game_versions": [mc], "version_types": types });
    let resp = agent()
        .post(&format!("{API}/version_files/update"))
        .set("User-Agent", UA)
        .send_json(body)
        .map_err(|e| e.to_string())?;
    let v: Value = resp.into_json().map_err(|e| e.to_string())?;
    if let Some(o) = v.as_object() {
        for (h, x) in o {
            if let Some(p) = parse_version(x) {
                out.insert(h.clone(), p);
            }
        }
    }
    Ok(out)
}

/// Lowercase hex SHA-1 of a file (for Modrinth hash lookup).
pub fn sha1_of(path: &std::path::Path) -> Result<String, String> {
    use sha1::{Digest, Sha1};
    if path.is_dir() {
        return Err("folder".into());
    }
    let bytes = std::fs::read(path).map_err(|e| e.to_string())?;
    Ok(format!("{:x}", Sha1::digest(&bytes)))
}

/// Finds the Modrinth project that owns a file with this SHA-1.
pub fn hit_by_hash(sha1: &str) -> Result<Hit, String> {
    let v = get(&format!("/version_file/{sha1}"), &[("algorithm", "sha1")])?;
    let pid = v["project_id"].as_str().ok_or("no project")?.to_string();
    let p = get(&format!("/project/{pid}"), &[])?;
    Ok(Hit {
        id: pid,
        title: p["title"].as_str().unwrap_or("?").to_string(),
        desc: p["description"].as_str().unwrap_or("").to_string(),
        author: String::new(),
        downloads: p["downloads"].as_u64().unwrap_or(0),
        ptype: p["project_type"].as_str().unwrap_or("mod").to_string(),
        icon: p["icon_url"].as_str().unwrap_or("").to_string(),
    })
}

fn parse_version(v: &Value) -> Option<Version> {
    let files = v["files"].as_array()?;
    let f = files.iter().find(|f| f["primary"].as_bool() == Some(true)).or_else(|| files.first())?;
    let deps = v["dependencies"]
        .as_array()
        .map(|a| {
            a.iter()
                .map(|d| Dep {
                    project: d["project_id"].as_str().map(String::from),
                    version: d["version_id"].as_str().map(String::from),
                    required: d["dependency_type"].as_str() == Some("required"),
                })
                .collect()
        })
        .unwrap_or_default();
    Some(Version {
        id: v["id"].as_str()?.to_string(),
        project: v["project_id"].as_str()?.to_string(),
        name: v["name"].as_str().unwrap_or("").to_string(),
        number: v["version_number"].as_str().unwrap_or("").to_string(),
        vtype: v["version_type"].as_str().unwrap_or("release").to_string(),
        game_versions: strings(&v["game_versions"]),
        loaders: strings(&v["loaders"]),
        url: f["url"].as_str()?.to_string(),
        filename: f["filename"].as_str()?.to_string(),
        sha1: f["hashes"]["sha1"].as_str().map(String::from),
        deps,
    })
}

/// Versions of a project, newest first, optionally filtered by game version and loaders.
pub fn versions(project: &str, mc: Option<&str>, loaders: &[&str]) -> Result<Vec<Version>, String> {
    let mut q: Vec<(&str, String)> = Vec::new();
    if let Some(mc) = mc {
        q.push(("game_versions", serde_json::to_string(&[mc]).unwrap_or_default()));
    }
    if !loaders.is_empty() {
        q.push(("loaders", serde_json::to_string(loaders).unwrap_or_default()));
    }
    let q: Vec<(&str, &str)> = q.iter().map(|(k, v)| (*k, v.as_str())).collect();
    let v = get(&format!("/project/{project}/version"), &q)?;
    Ok(v.as_array().ok_or("bad response")?.iter().filter_map(parse_version).collect())
}

pub fn version(id: &str) -> Result<Version, String> {
    parse_version(&get(&format!("/version/{id}"), &[])?).ok_or_else(|| "version has no files".to_string())
}

/// Newest release, else the newest version of any type.
pub fn pick(list: &[Version]) -> Option<Version> {
    list.iter().find(|v| v.vtype == "release").or_else(|| list.first()).cloned()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn parses_version() {
        let v = json!({"id":"v1","project_id":"p1","name":"N","version_number":"1.0","version_type":"beta",
            "game_versions":["1.21.1"],"loaders":["fabric"],
            "files":[{"url":"https://cdn.modrinth.com/a.jar","filename":"a.jar","primary":false,"hashes":{"sha1":"x"}},
                     {"url":"https://cdn.modrinth.com/b.jar","filename":"b.jar","primary":true,"hashes":{}}],
            "dependencies":[{"project_id":"d","version_id":null,"dependency_type":"required"},
                            {"project_id":"o","version_id":null,"dependency_type":"optional"}]});
        let p = parse_version(&v).unwrap();
        assert_eq!(p.filename, "b.jar");
        assert_eq!(p.deps.len(), 2);
        assert!(p.deps[0].required && !p.deps[1].required);
        let list = vec![p.clone()];
        assert_eq!(pick(&list).unwrap().id, "v1");
    }
}

#[cfg(test)]
mod filter_tests {
    use super::Filters;

    #[test]
    fn facet_groups() {
        let f: Filters = serde_json::from_str(r#"{"include":["magic","food"],"exclude":["library"],"any":["16x","32x"],"client":true,"openSource":true,"sort":"newest"}"#).unwrap();
        let mut out = Vec::new();
        f.facets(&mut out);
        assert_eq!(out[0], ["categories:magic"]);
        assert_eq!(out[1], ["categories:food"]);
        assert_eq!(out[2], ["categories!=library"]);
        assert_eq!(out[3], ["categories:16x", "categories:32x"]);
        assert!(out[4].contains(&"environment:client_only".to_string()));
        assert_eq!(out[5], ["open_source:true"]);
        assert!(f.restricts());
        assert_eq!(f.index(), "newest");
        assert!(!Filters::default().restricts());
        assert_eq!(Filters::default().index(), "relevance");
    }
}
