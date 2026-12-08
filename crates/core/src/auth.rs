//! Microsoft login via the `minecraft-auth` crate (device code + browser/loopback) -> Xbox -> Minecraft.
use crate::store;
use crate::notify::Notify;
use minecraft_auth::java::JavaAuthManager;
use minecraft_auth::msa::{constants, MsaApplicationConfig, MsaEnvironment};
use serde::{Deserialize, Serialize};
use std::future::Future;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;

/// Cached profile + game token (what the UI and launch pipeline need).
#[derive(Serialize, Deserialize, Clone)]
pub struct Account {
    pub name: String,
    pub uuid: String,
    pub mc_token: String,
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

fn file() -> PathBuf {
    store::root().join("account.json")
}

/// Full `JavaAuthManager` session (refresh tokens etc.).
fn session_file() -> PathBuf {
    store::root().join("session.json")
}

pub fn load() -> Option<Account> {
    std::fs::read_to_string(file()).ok().and_then(|s| serde_json::from_str(&s).ok())
}

fn save(a: &Account, m: &serde_json::Value) {
    let _ = std::fs::create_dir_all(store::root());
    if let Ok(s) = serde_json::to_string_pretty(a) {
        let _ = std::fs::write(file(), s);
    }
    if let Ok(s) = serde_json::to_string_pretty(m) {
        let _ = std::fs::write(session_file(), s);
    }
}

pub fn sign_out(slot: &AccountSlot) {
    let _ = std::fs::remove_file(file());
    let _ = std::fs::remove_file(session_file());
    *slot.lock().unwrap() = None;
}

fn rt() -> Result<tokio::runtime::Runtime, String> {
    tokio::runtime::Builder::new_current_thread().enable_all().build().map_err(|e| e.to_string())
}

fn http() -> Result<reqwest::Client, String> {
    reqwest::Client::builder().user_agent("EmeraldLauncher").build().map_err(|e| e.to_string())
}

fn app_config(client_id: &str) -> MsaApplicationConfig {
    if client_id.is_empty() || !client_id.contains('-') {
        // Title-style ID (e.g. the official launcher's 00000000402b5328).
        let id = if client_id.is_empty() { constants::JAVA_TITLE_ID } else { client_id };
        return MsaApplicationConfig::new(id, constants::SCOPE_TITLE_AUTH);
    }
    let mut c = MsaApplicationConfig::new(client_id, constants::SCOPE_OFFLINE_ACCESS);
    c.environment = MsaEnvironment::MicrosoftOnlineConsumers;
    c
}

async fn to_account(m: &JavaAuthManager) -> Result<Account, String> {
    let s = m.launch_session().await.map_err(|e| e.to_string())?;
    Ok(Account { name: s.player_name, uuid: s.player_uuid.simple().to_string(), mc_token: s.access_token })
}

/// Loads the saved session, refreshes tokens lazily, persists the result.
pub fn ensure_fresh(client_id: &str) -> Result<Option<Account>, String> {
    let Ok(raw) = std::fs::read_to_string(session_file()) else { return Ok(None) };
    let json: serde_json::Value = serde_json::from_str(&raw).map_err(|e| e.to_string())?;
    let m = JavaAuthManager::from_json(http()?, &json).map_err(|e| e.to_string())?;
    let _ = client_id; // client ID is stored inside the session
    rt()?.block_on(async {
        let acc = to_account(&m).await.map_err(|_| "Session expired, sign in again".to_string())?;
        save(&acc, &m.to_json().await.map_err(|e| e.to_string())?);
        Ok(Some(acc))
    })
}

/// Runs `fut` on a throwaway runtime; aborts with "Cancelled" once the UI leaves `active`.
fn run<F>(state: &AuthState, active: fn(&Auth) -> bool, fut: F) -> Result<(Account, serde_json::Value), String>
where
    F: Future<Output = Result<JavaAuthManager, String>>,
{
    rt()?.block_on(async {
        let cancel = async {
            loop {
                tokio::time::sleep(Duration::from_millis(300)).await;
                if !active(&state.lock().unwrap()) {
                    break;
                }
            }
        };
        let m = tokio::select! {
            r = fut => r?,
            _ = cancel => return Err("Cancelled".to_string()),
        };
        let acc = to_account(&m).await?;
        let json = m.to_json().await.map_err(|e| e.to_string())?;
        Ok((acc, json))
    })
}

fn finish(res: Result<(Account, serde_json::Value), String>, slot: &AccountSlot, set: &impl Fn(Auth)) {
    match res {
        Ok((acc, json)) => {
            save(&acc, &json);
            *slot.lock().unwrap() = Some(acc);
            set(Auth::Idle);
        }
        Err(e) => set(Auth::Error(e)),
    }
}

pub fn start_login(client_id: String, state: AuthState, slot: AccountSlot, ctx: Notify) {
    *state.lock().unwrap() = Auth::Working("Requesting code…".into());
    std::thread::spawn(move || {
        let set = |a: Auth| {
            *state.lock().unwrap() = a;
            ctx.request_repaint();
        };
        let res = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| http().and_then(|h| {
            let st = state.clone();
            let ctx2 = ctx.clone();
            let builder = JavaAuthManager::builder(h).application_config(app_config(&client_id));
            run(&state, |a| matches!(a, Auth::Working(_) | Auth::Code { .. }), async move {
                builder
                    .login_device_code(move |c| {
                        store::open_url(&c.verification_uri);
                        *st.lock().unwrap() =
                            Auth::Code { code: c.user_code.clone(), uri: c.verification_uri.clone() };
                        ctx2.request_repaint();
                    })
                    .await
                    .map_err(|e| e.to_string())
            })
        })))
        .unwrap_or_else(|_| Err("Internal error while signing in".to_string()));
        finish(res, &slot, &set);
    });
}

/// Modrinth App sign-in (`apps/app/src/api/auth.rs`): the official launcher title ID + SISU, signed in through an
/// embedded Microsoft page. `authorize` gets the Microsoft authorize URL, blocks until the page lands on
/// `oauth20_desktop.srf` and returns that redirect URL (or an error, e.g. "Cancelled" when the window is closed).
pub fn start_webview_login<F>(state: AuthState, slot: AccountSlot, ctx: Notify, authorize: F)
where
    F: FnOnce(String) -> Result<String, String> + Send + 'static,
{
    *state.lock().unwrap() = Auth::Working("Sign in with Microsoft in the opened window…".into());
    ctx.request_repaint();
    std::thread::spawn(move || {
        let set = |a: Auth| {
            *state.lock().unwrap() = a;
            ctx.request_repaint();
        };
        let res = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| http().and_then(|h| {
            let builder = JavaAuthManager::builder(h).application_config(app_config(constants::JAVA_TITLE_ID));
            run(&state, |a| matches!(a, Auth::Working(_)), async move {
                builder
                    .login_webview(move |url| async move {
                        let redirect = tokio::task::spawn_blocking(move || authorize(url.to_string()))
                            .await
                            .map_err(|e| minecraft_auth::Error::Webview(e.to_string()))?
                            .map_err(minecraft_auth::Error::Webview)?;
                        reqwest::Url::parse(&redirect).map_err(|e| minecraft_auth::Error::Webview(e.to_string()))
                    })
                    .await
                    .map_err(|e| match e {
                        minecraft_auth::Error::Webview(m) => m,
                        e => e.to_string(),
                    })
            })
        })))
        .unwrap_or_else(|_| Err("Internal error while signing in".to_string()));
        match res {
            Err(e) if e == "Cancelled" => set(Auth::Idle),
            r => finish(r, &slot, &set),
        }
    });
}
