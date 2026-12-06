use serde_json::Value;

#[derive(Clone)]
pub struct Hit {
    pub title: String,
    pub desc: String,
    pub author: String,
    pub downloads: u64,
}

pub fn search(q: &str) -> Result<Vec<Hit>, String> {
    let body = ureq::get("https://api.modrinth.com/v2/search")
        .set("User-Agent", "kintil555/LightLauncher/0.1")
        .query("query", q)
        .query("limit", "24")
        .query("facets", r#"[["project_type:mod"]]"#)
        .call()
        .map_err(|e| e.to_string())?
        .into_string()
        .map_err(|e| e.to_string())?;
    let v: Value = serde_json::from_str(&body).map_err(|e| e.to_string())?;
    let hits = v["hits"].as_array().ok_or("bad response")?;
    Ok(hits
        .iter()
        .map(|h| Hit {
            title: h["title"].as_str().unwrap_or("?").to_string(),
            desc: h["description"].as_str().unwrap_or("").to_string(),
            author: h["author"].as_str().unwrap_or("").to_string(),
            downloads: h["downloads"].as_u64().unwrap_or(0),
        })
        .collect())
}
