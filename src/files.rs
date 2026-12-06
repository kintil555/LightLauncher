//! Safe path / URL / hash helpers shared by content and modpack installs.
use sha1::{Digest, Sha1};
use std::io::Read;
use std::path::{Path, PathBuf};

const HOSTS: [&str; 7] = [
    "cdn.modrinth.com",
    "github.com",
    "raw.githubusercontent.com",
    "gitlab.com",
    "edge.forgecdn.net",
    "mediafilez.forgecdn.net",
    "api.modrinth.com",
];

/// Only https downloads from known mod hosts are allowed (same list the .mrpack spec uses).
pub fn host_ok(url: &str) -> bool {
    let Some(rest) = url.strip_prefix("https://") else { return false };
    let host = rest.split(['/', '?']).next().unwrap_or("");
    HOSTS.contains(&host)
}

/// Relative path without `..`, drive letters or absolute roots.
pub fn safe_rel(p: &str) -> Option<PathBuf> {
    let p = p.replace('\\', "/");
    let p = p.trim_end_matches('/');
    if p.is_empty() {
        return None;
    }
    let mut out = PathBuf::new();
    for part in p.split('/') {
        if part.is_empty() || part == "." || part == ".." || part.contains(':') {
            return None;
        }
        out.push(part);
    }
    Some(out)
}

pub fn enc_path(s: &str) -> String {
    s.replace('%', "%25").replace(' ', "%20").replace('+', "%2B").replace('#', "%23")
}

pub fn sha1_file(p: &Path) -> Result<String, String> {
    let mut f = std::fs::File::open(p).map_err(|e| e.to_string())?;
    let mut h = Sha1::new();
    let mut buf = [0u8; 65536];
    loop {
        let n = f.read(&mut buf).map_err(|e| e.to_string())?;
        if n == 0 {
            break;
        }
        h.update(&buf[..n]);
    }
    Ok(h.finalize().iter().map(|b| format!("{b:02x}")).collect())
}

/// Checks the sha1 of a downloaded file; a bad file is deleted.
pub fn verify(p: &Path, want: &Option<String>) -> Result<(), String> {
    let Some(want) = want else { return Ok(()) };
    let got = sha1_file(p)?;
    if got.eq_ignore_ascii_case(want) {
        return Ok(());
    }
    let _ = std::fs::remove_file(p);
    Err(format!("hash mismatch for {}", p.file_name().and_then(|n| n.to_str()).unwrap_or("file")))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rel_paths() {
        assert!(safe_rel("mods/a.jar").is_some());
        assert!(safe_rel("mods/dir/").is_some());
        assert!(safe_rel("../x").is_none());
        assert!(safe_rel("mods/../../x").is_none());
        assert!(safe_rel("/etc/passwd").is_none());
        assert!(safe_rel("C:/x").is_none());
        assert!(safe_rel("a\\..\\b").is_none());
    }

    #[test]
    fn hosts() {
        assert!(host_ok("https://cdn.modrinth.com/data/x/versions/y/a.jar"));
        assert!(!host_ok("http://cdn.modrinth.com/a.jar"));
        assert!(!host_ok("https://cdn.modrinth.com.evil.com/a.jar"));
        assert!(!host_ok("https://evil.com/cdn.modrinth.com"));
    }
}
