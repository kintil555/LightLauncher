//! Combines Modrinth and CurseForge behind one search / versions API.
use crate::modrinth::{self, Hit, Version};
use crate::curseforge;

pub fn is_cf(id: &str) -> bool {
    id.starts_with(curseforge::PREFIX)
}

pub fn source(id: &str) -> &'static str {
    if is_cf(id) {
        "CurseForge"
    } else {
        "Modrinth"
    }
}

fn norm(s: &str) -> String {
    s.chars().filter(|c| c.is_alphanumeric()).flat_map(|c| c.to_lowercase()).collect()
}

/// Searches both sources in parallel. CurseForge is skipped without an API key; a failing source
/// only matters when the other one returned nothing. Modrinth wins duplicates (same title).
/// Category filters and the other sort orders are Modrinth-only, so CurseForge is left out then.
pub fn search(q: &str, ptype: &str, mc: Option<&str>, loaders: &[&str], filters: &modrinth::Filters) -> Result<Vec<Hit>, String> {
    let by_downloads = filters.index() == "downloads";
    let use_cf = !filters.restricts() && matches!(filters.index(), "relevance" | "downloads");
    let (m, c) = std::thread::scope(|s| {
        let cf = s.spawn(|| (use_cf && curseforge::available()).then(|| curseforge::search(q, ptype, mc, loaders, by_downloads)));
        let m = modrinth::search(q, ptype, mc, loaders, filters);
        (m, cf.join().unwrap_or(None))
    });
    let mut hits: Vec<Hit> = Vec::new();
    let mut errs: Vec<String> = Vec::new();
    match m {
        Ok(v) => hits.extend(v),
        Err(e) => errs.push(e),
    }
    match c {
        Some(Ok(v)) => {
            for h in v {
                let n = norm(&h.title);
                if !hits.iter().any(|x| norm(&x.title) == n) {
                    hits.push(h);
                }
            }
        }
        Some(Err(e)) => errs.push(e),
        None => {}
    }
    if hits.is_empty() {
        if let Some(e) = errs.into_iter().next() {
            return Err(e);
        }
    }
    hits.sort_by(|a, b| b.downloads.cmp(&a.downloads));
    if by_downloads {
        hits.sort_by_key(|h| std::cmp::Reverse(h.downloads));
    }
    Ok(hits)
}

pub fn versions(project: &str, mc: Option<&str>, loaders: &[&str]) -> Result<Vec<Version>, String> {
    if is_cf(project) {
        curseforge::versions(project, mc, loaders)
    } else {
        modrinth::versions(project, mc, loaders)
    }
}

pub fn info(project: &str) -> Result<modrinth::Info, String> {
    if is_cf(project) {
        curseforge::info(project)
    } else {
        modrinth::project(project)
    }
}

/// Project team (Modrinth only; CurseForge authors come with the project itself).
pub fn members(project: &str) -> Result<Vec<(String, String)>, String> {
    if is_cf(project) {
        Ok(Vec::new())
    } else {
        modrinth::members(project)
    }
}

/// Version overview for the project page (Modrinth without changelogs; CurseForge files mapped onto the same rows).
pub fn version_rows(project: &str) -> Result<Vec<modrinth::VersionRow>, String> {
    if is_cf(project) {
        Ok(curseforge::versions(project, None, &[])?
            .into_iter()
            .map(|v| modrinth::VersionRow {
                id: v.id,
                url: v.url,
                filename: v.filename,
                name: v.name,
                number: v.number,
                vtype: v.vtype,
                game_versions: v.game_versions,
                loaders: v.loaders,
                downloads: 0,
                date: String::new(),
            })
            .collect())
    } else {
        modrinth::version_rows(project)
    }
}
