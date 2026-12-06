//! Microsoft login (OAuth2 device code flow) -> Xbox Live -> XSTS -> Minecraft services.
use crate::{config, store};
use eframe::egui;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};


#[derive(Serialize, Deserialize, Clone)]
pub struct Account {
    pub name: String,
    pub uuid: String,
    pub mc_token: String,
    pub mc_expires: u64,
    pub refresh: String,
}

#[derive(Clone)]
pub enum Auth {
    Idle,
    Code { code: String, uri: String },
    Working(String),
    Error(String),
}

pub type AuthState = Arc<Mutex<Auth>>;
pub type AccountSlot = Arc<Mutex<Option<Account>>>;

fn now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

fn file() -> PathBuf {
    store::root().join("account.json")
}

pub fn load() -> Option<Account> {
    std::fs::read_to_string(file()).ok().and_then(|s| serde_json::from_str(&s).ok())
}

fn save(a: &Account) {
    let _ = std::fs::create_dir_all(store::root());
    if let Ok(s) = serde_json::to_string_pretty(a) {
        let _ = std::fs::write(file(), s);
    }
}

pub fn sign_out(slot: &AccountSlot) {
    let _ = std::fs::remove_file(file());
    *slot.lock().unwrap() = None;
}

/// Returns (status, json body) for both success and HTTP error statuses.
fn call(r: Result<ureq::Response, ureq::Error>) -> Result<(u16, Value), String> {
    match r {
        Ok(resp) => {
            let c = resp.status();
            Ok((c, resp.into_json().unwrap_or(Value::Null)))
        }
        Err(ureq::Error::Status(c, resp)) => Ok((c, resp.into_json().unwrap_or(Value::Null))),
        Err(e) => Err(e.to_string()),
    }
}

fn mc_chain(ms_access: &str, refresh: String) -> Result<Account, String> {
    let (c, x) = call(
        ureq::post("https://user.auth.xboxlive.com/user/authenticate")
            .set("Accept", "application/json")
            .send_json(json!({
                "Properties": {"AuthMethod": "RPS", "SiteName": "user.auth.xboxlive.com", "RpsTicket": format!("d={ms_access}")},
                "RelyingParty": "http://auth.xboxlive.com",
                "TokenType": "JWT"
            })),
    )?;
    if c != 200 {
        return Err(format!("Xbox Live auth failed ({c})"));
    }
    let xbl = x["Token"].as_str().ok_or("no Xbox token")?.to_string();

    let (c, s) = call(
        ureq::post("https://xsts.auth.xboxlive.com/xsts/authorize")
            .set("Accept", "application/json")
            .send_json(json!({
                "Properties": {"SandboxId": "RETAIL", "UserTokens": [xbl]},
                "RelyingParty": "rp://api.minecraftservices.com/",
                "TokenType": "JWT"
            })),
    )?;
    if c != 200 {
        let code = s["XErr"].as_u64().unwrap_or(0);
        return Err(match code {
            2148916233 => "This Microsoft account has no Xbox profile. Create one at xbox.com first.".into(),
            2148916235 => "Xbox Live is not available in your country.".into(),
            2148916238 => "Child account: it must be added to a Microsoft Family.".into(),
            _ => format!("XSTS failed ({c}, XErr {code})"),
        });
    }
    let xsts = s["Token"].as_str().ok_or("no XSTS token")?;
    let uhs = s["DisplayClaims"]["xui"][0]["uhs"].as_str().ok_or("no user hash")?;

    let (c, m) = call(
        ureq::post("https://api.minecraftservices.com/authentication/login_with_xbox")
            .send_json(json!({"identityToken": format!("XBL3.0 x={uhs};{xsts}")})),
    )?;
    if c == 403 {
        return Err("Invalid app registration: your Azure client ID is not approved by Mojang yet (aka.ms/mce-reviewappid).".into());
    }
    if c != 200 {
        return Err(format!("Minecraft login failed ({c})"));
    }
    let token = m["access_token"].as_str().ok_or("no Minecraft token")?.to_string();
    let exp = m["expires_in"].as_u64().unwrap_or(86400);

    let (c, p) = call(
        ureq::get("https://api.minecraftservices.com/minecraft/profile")
            .set("Authorization", &format!("Bearer {token}"))
            .call(),
    )?;
    if c == 404 {
        return Err("This account does not own Minecraft: Java Edition (or has no profile yet).".into());
    }
    if c != 200 {
        return Err(format!("Profile request failed ({c})"));
    }
    Ok(Account {
        name: p["name"].as_str().ok_or("no profile name")?.to_string(),
        uuid: p["id"].as_str().ok_or("no profile id")?.to_string(),
        mc_token: token,
        mc_expires: now() + exp,
        refresh,
    })
}

/// Refreshes the saved account when its Minecraft token is (nearly) expired.
pub fn ensure_fresh(client_id: &str) -> Result<Option<Account>, String> {
    let Some(a) = load() else { return Ok(None) };
    if a.mc_expires > now() + 120 {
        return Ok(Some(a));
    }
    let o = config::oauth();
    let (c, t) = call(ureq::post(&o.token_url).send_form(&[
        ("client_id", client_id),
        ("grant_type", "refresh_token"),
        ("refresh_token", a.refresh.as_str()),
        ("scope", o.scope.as_str()),
    ]))?;
    if c != 200 {
        return Err("Session expired, sign in again".into());
    }
    let access = t["access_token"].as_str().ok_or("no access token")?;
    let refresh = t["refresh_token"].as_str().unwrap_or(&a.refresh).to_string();
    let acc = mc_chain(access, refresh)?;
    save(&acc);
    Ok(Some(acc))
}

pub fn start_login(client_id: String, state: AuthState, slot: AccountSlot, ctx: egui::Context) {
    *state.lock().unwrap() = Auth::Working("Requesting code…".into());
    std::thread::spawn(move || {
        let set = |a: Auth| {
            *state.lock().unwrap() = a;
            ctx.request_repaint();
        };
        match flow(&client_id, &state, &set) {
            Ok(acc) => {
                save(&acc);
                *slot.lock().unwrap() = Some(acc);
                set(Auth::Idle);
            }
            Err(e) => set(Auth::Error(e)),
        }
    });
}

fn flow(cid: &str, state: &AuthState, set: &impl Fn(Auth)) -> Result<Account, String> {
    let o = config::oauth();
    let (c, d) = call(ureq::post(&o.device_url).send_form(&[("client_id", cid), ("scope", o.scope.as_str())]))?;
    if c != 200 {
        return Err(d["error_description"].as_str().unwrap_or("device code request failed").to_string());
    }
    let dc = d["device_code"].as_str().ok_or("no device code")?.to_string();
    let uri = d["verification_uri"].as_str().unwrap_or("https://www.microsoft.com/link").to_string();
    let code = d["user_code"].as_str().ok_or("no user code")?.to_string();
    let mut interval = d["interval"].as_u64().unwrap_or(5).max(1);
    let expires = d["expires_in"].as_u64().unwrap_or(900);
    set(Auth::Code { code, uri: uri.clone() });
    store::open_url(&uri);
    let start = now();
    let tok = loop {
        std::thread::sleep(std::time::Duration::from_secs(interval));
        if !matches!(*state.lock().unwrap(), Auth::Code { .. }) {
            return Err("Cancelled".into());
        }
        if now() - start > expires {
            return Err("Code expired, try again".into());
        }
        let (c, t) = call(ureq::post(&o.token_url).send_form(&[
            ("grant_type", "urn:ietf:params:oauth:grant-type:device_code"),
            ("client_id", cid),
            ("device_code", dc.as_str()),
        ]))?;
        if c == 200 {
            break t;
        }
        match t["error"].as_str() {
            Some("authorization_pending") => {}
            Some("slow_down") => interval += 5,
            _ => return Err(t["error_description"].as_str().unwrap_or("login failed").to_string()),
        }
    };
    set(Auth::Working("Signing in to Xbox / Minecraft…".into()));
    let access = tok["access_token"].as_str().ok_or("no access token")?;
    let refresh = tok["refresh_token"].as_str().ok_or("no refresh token")?.to_string();
    mc_chain(access, refresh)
}

// ---------------------------------------------------------------------------------------------
// Flow 2: browser sign-in (authorization code + PKCE, loopback redirect).
// Needs the redirect URI `http://localhost` (platform "Mobile and desktop applications") on the
// same Azure app. Same client ID, same Xbox -> XSTS -> Minecraft chain as the device code flow.
// ---------------------------------------------------------------------------------------------

fn b64url(b: &[u8]) -> String {
    use base64::Engine;
    base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(b)
}

/// (verifier, S256 challenge)
fn pkce() -> Result<(String, String), String> {
    use sha2::{Digest, Sha256};
    let mut raw = [0u8; 48];
    getrandom::getrandom(&mut raw).map_err(|e| e.to_string())?;
    let verifier = b64url(&raw);
    let challenge = b64url(&Sha256::digest(verifier.as_bytes()));
    Ok((verifier, challenge))
}

fn pct_encode(s: &str) -> String {
    let mut o = String::new();
    for b in s.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => o.push(b as char),
            _ => o.push_str(&format!("%{b:02X}")),
        }
    }
    o
}

fn pct_decode(s: &str) -> String {
    let b = s.as_bytes();
    let mut o = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        match b[i] {
            b'+' => o.push(b' '),
            b'%' if i + 2 < b.len() => {
                match u8::from_str_radix(&s[i + 1..i + 3], 16) {
                    Ok(v) => {
                        o.push(v);
                        i += 2;
                    }
                    Err(_) => o.push(b'%'),
                }
            }
            c => o.push(c),
        }
        i += 1;
    }
    String::from_utf8_lossy(&o).into_owned()
}

/// Path part (without query) of a request line like `GET /callback?code=x HTTP/1.1`.
fn request_path(request_line: &str) -> Option<&str> {
    let target = request_line.split_whitespace().nth(1)?;
    Some(target.split('?').next().unwrap_or(target))
}

/// Reads `key` from the query of a request line like `GET /?code=x&state=y HTTP/1.1`.
fn query_param(request_line: &str, key: &str) -> Option<String> {
    let target = request_line.split_whitespace().nth(1)?;
    let q = target.split_once('?')?.1;
    q.split('&').find_map(|kv| {
        let (k, v) = kv.split_once('=')?;
        (k == key).then(|| pct_decode(v))
    })
}

pub fn start_login_browser(client_id: String, state: AuthState, slot: AccountSlot, ctx: egui::Context) {
    *state.lock().unwrap() = Auth::Working("Waiting for browser sign-in…".into());
    std::thread::spawn(move || {
        let set = |a: Auth| {
            *state.lock().unwrap() = a;
            ctx.request_repaint();
        };
        match flow_browser(&client_id, &state, &set) {
            Ok(acc) => {
                save(&acc);
                *slot.lock().unwrap() = Some(acc);
                set(Auth::Idle);
            }
            Err(e) => set(Auth::Error(e)),
        }
    });
}

fn flow_browser(cid: &str, state: &AuthState, set: &impl Fn(Auth)) -> Result<Account, String> {
    use std::io::{Read, Write};
    let o = config::oauth();
    let rd = config::parse_redirect(&o.redirect_uri)?;
    let listener = std::net::TcpListener::bind(("127.0.0.1", rd.port))
        .map_err(|e| format!("cannot open local port {}: {e}", rd.port))?;
    listener.set_nonblocking(true).map_err(|e| e.to_string())?;
    let port = listener.local_addr().map_err(|e| e.to_string())?.port();
    let redirect = rd.uri(port);
    let (verifier, challenge) = pkce()?;
    let mut st = [0u8; 16];
    getrandom::getrandom(&mut st).map_err(|e| e.to_string())?;
    let st = b64url(&st);

    let sep = if o.auth_url.contains('?') { '&' } else { '?' };
    let url = format!(
        "{}{sep}client_id={}&response_type=code&redirect_uri={}&scope={}&code_challenge={}&code_challenge_method=S256&state={}&prompt=select_account",
        o.auth_url,
        pct_encode(cid),
        pct_encode(&redirect),
        pct_encode(&o.scope),
        challenge,
        st
    );
    store::open_url(&url);

    let start = now();
    let request_line = loop {
        if !matches!(*state.lock().unwrap(), Auth::Working(_)) {
            return Err("Cancelled".into());
        }
        if now() - start > 300 {
            return Err("Browser sign-in timed out, try again".into());
        }
        match listener.accept() {
            Ok((mut sock, _)) => {
                let _ = sock.set_nonblocking(false);
                let _ = sock.set_read_timeout(Some(std::time::Duration::from_secs(5)));
                let mut buf = [0u8; 4096];
                let n = sock.read(&mut buf).unwrap_or(0);
                let head = String::from_utf8_lossy(&buf[..n]).to_string();
                let line = head.lines().next().unwrap_or("").to_string();
                let has_result = request_path(&line).is_some_and(|p| rd.path_matches(p))
                    && (query_param(&line, "code").is_some() || query_param(&line, "error").is_some());
                let body = if has_result {
                    "<html><body style=\"font-family:sans-serif\"><h3>LightLauncher</h3>You can close this tab and return to the launcher.</body></html>"
                } else {
                    "<html><body></body></html>"
                };
                let _ = write!(
                    sock,
                    "HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                    body.len(),
                    body
                );
                if has_result {
                    break line;
                }
            }
            Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                std::thread::sleep(std::time::Duration::from_millis(200));
            }
            Err(e) => return Err(e.to_string()),
        }
    };

    if let Some(err) = query_param(&request_line, "error") {
        let desc = query_param(&request_line, "error_description").unwrap_or_default();
        return Err(format!("{err}: {desc}"));
    }
    if query_param(&request_line, "state").as_deref() != Some(st.as_str()) {
        return Err("Sign-in state mismatch, try again".into());
    }
    let code = query_param(&request_line, "code").ok_or("no authorization code")?;

    set(Auth::Working("Signing in to Xbox / Minecraft…".into()));
    let (c, t) = call(ureq::post(&o.token_url).send_form(&[
        ("client_id", cid),
        ("grant_type", "authorization_code"),
        ("code", code.as_str()),
        ("redirect_uri", redirect.as_str()),
        ("code_verifier", verifier.as_str()),
        ("scope", o.scope.as_str()),
    ]))?;
    if c != 200 {
        return Err(t["error_description"].as_str().unwrap_or("token exchange failed").to_string());
    }
    let access = t["access_token"].as_str().ok_or("no access token")?;
    let refresh = t["refresh_token"].as_str().ok_or("no refresh token")?.to_string();
    mc_chain(access, refresh)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pkce_challenge_matches_verifier() {
        use sha2::{Digest, Sha256};
        let (v, c) = pkce().unwrap();
        assert_eq!(c, b64url(&Sha256::digest(v.as_bytes())));
        assert!(v.len() >= 43 && v.len() <= 128);
        assert!(!v.contains('=') && !v.contains('+') && !v.contains('/'));
    }

    #[test]
    fn pkce_rfc7636_vector() {
        use sha2::{Digest, Sha256};
        let v = "dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk";
        assert_eq!(b64url(&Sha256::digest(v.as_bytes())), "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM");
    }

    #[test]
    fn query_parsing() {
        let l = "GET /?code=M.C5%2Fabc-d_e&state=xyz HTTP/1.1";
        assert_eq!(query_param(l, "code").as_deref(), Some("M.C5/abc-d_e"));
        assert_eq!(query_param(l, "state").as_deref(), Some("xyz"));
        assert_eq!(query_param(l, "error"), None);
        assert_eq!(query_param("GET /favicon.ico HTTP/1.1", "code"), None);
        assert_eq!(request_path("GET /callback?code=x HTTP/1.1"), Some("/callback"));
        assert_eq!(request_path("GET / HTTP/1.1"), Some("/"));
        assert_eq!(pct_decode("a%2"), "a%2");
        assert_eq!(pct_encode("http://localhost:1"), "http%3A%2F%2Flocalhost%3A1");
    }
}
