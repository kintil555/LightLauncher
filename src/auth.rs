//! Microsoft login (OAuth2 device code flow) -> Xbox Live -> XSTS -> Minecraft services.
use crate::store;
use eframe::egui;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

const BASE: &str = "https://login.microsoftonline.com/consumers/oauth2/v2.0";
const SCOPE: &str = "XboxLive.signin offline_access";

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
    let (c, t) = call(ureq::post(&format!("{BASE}/token")).send_form(&[
        ("client_id", client_id),
        ("grant_type", "refresh_token"),
        ("refresh_token", a.refresh.as_str()),
        ("scope", SCOPE),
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
    let (c, d) = call(ureq::post(&format!("{BASE}/devicecode")).send_form(&[("client_id", cid), ("scope", SCOPE)]))?;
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
        let (c, t) = call(ureq::post(&format!("{BASE}/token")).send_form(&[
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
