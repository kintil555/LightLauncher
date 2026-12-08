//! Tauri shell. Every command is a thin wrapper over `emeraldlauncher-core`; blocking work runs on
//! Tauri's async runtime threads (`async` commands + `spawn_blocking`) so the UI never freezes.
//! Long jobs (downloads, launch) run on core threads and report through the `progress` event.
use emeraldlauncher_core::{jarmeta, nbt, appdata, auth, config, content, curseforge, hub, launch, loader, modpack, modrinth, mojang, settings, skins, store, thumb, updater, worldcard, Notify};
use serde::Serialize;
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tauri::{AppHandle, Emitter, Manager, State};

/// Shared state, same three maps the egui app kept in `App`.
struct AppState {
    downloads: mojang::Downloads,
    logs: launch::Logs,
    running: launch::Running,
    manifest: Mutex<Option<Vec<mojang::VersionEntry>>>,
    /// manifest slot the modpack installer fills itself
    pack_manifest: modpack::Manifest,
    /// instances created by modpack installs, merged into instances.json by `list_instances`
    pending: modpack::Pending,
    account: auth::AccountSlot,
    auth: auth::AuthState,
    updater: updater::Shared,
    mig: appdata::MigState,
    /// loader id -> Minecraft versions it supports, fetched once per session
    loader_games: Mutex<HashMap<String, Vec<String>>>,
    project_cache: Mutex<HashMap<String, modrinth::Info>>,
}

/// Runs a blocking core call off the UI thread and flattens the join error into the `String` errors the core uses.
async fn blocking<T: Send + 'static>(f: impl FnOnce() -> Result<T, String> + Send + 'static) -> Result<T, String> {
    tauri::async_runtime::spawn_blocking(f).await.map_err(|e| e.to_string())?
}

/// Core -> UI callback: emits `progress`, at most one event per 100 ms (the last call in a burst is never lost).
/// One long-lived thread per notifier: a running game logs constantly, and the old version spawned a fresh
/// OS thread for every 100 ms burst (~10 threads/s for as long as the game ran).
fn notifier(app: &AppHandle) -> Notify {
    let app = app.clone();
    let pending = Arc::new(AtomicBool::new(false));
    let (tx, rx) = std::sync::mpsc::channel::<()>();
    {
        let pending = pending.clone();
        let _ = std::thread::Builder::new().name("progress".into()).spawn(move || {
            // ends when the last Notify clone (and with it `tx`) is dropped
            while rx.recv().is_ok() {
                std::thread::sleep(Duration::from_millis(100));
                pending.store(false, Ordering::SeqCst);
                let _ = app.emit("progress", ());
            }
        });
    }
    Notify::new(move || {
        if !pending.swap(true, Ordering::SeqCst) {
            let _ = tx.send(());
        }
    })
}

fn cached_manifest(state: &AppState) -> Option<Vec<mojang::VersionEntry>> {
    state.manifest.lock().unwrap().clone()
}

/// Loads the Mojang manifest once and keeps it for the session.
async fn ensure_manifest(state: &AppState) -> Result<Vec<mojang::VersionEntry>, String> {
    if let Some(l) = cached_manifest(state) {
        return Ok(l);
    }
    let list = blocking(mojang::fetch_manifest).await?;
    *state.manifest.lock().unwrap() = Some(list.clone());
    Ok(list)
}

async fn find_entry(state: &AppState, version: &str) -> Result<mojang::VersionEntry, String> {
    ensure_manifest(state).await?.into_iter().find(|e| e.id == version).ok_or_else(|| format!("Unknown Minecraft version {version}"))
}

// ---------- Modrinth ----------

#[tauri::command]
async fn search_projects(q: String, ptype: String, mc: Option<String>, loaders: Vec<String>, filters: Option<modrinth::Filters>) -> Result<Vec<modrinth::Hit>, String> {
    blocking(move || {
        let l: Vec<&str> = loaders.iter().map(String::as_str).collect();
        hub::search(&q, &ptype, mc.as_deref(), &l, &filters.unwrap_or_default())
    })
    .await
}

#[tauri::command]
async fn search_categories() -> Result<Vec<modrinth::Category>, String> {
    blocking(modrinth::categories).await
}

/// Project page data, cached for the session (re-opening a mod is instant). Capped like every cache here.
#[tauri::command]
async fn project_info(state: State<'_, AppState>, id: String) -> Result<modrinth::Info, String> {
    if let Some(i) = state.project_cache.lock().unwrap().get(&id) {
        return Ok(i.clone());
    }
    let key = id.clone();
    let info = blocking(move || hub::info(&id)).await?;
    let mut c = state.project_cache.lock().unwrap();
    if c.len() >= 48 {
        c.clear();
    }
    c.insert(key, info.clone());
    Ok(info)
}

/// Warms the project cache (called when a card is hovered) so the page opens with the description already there.
#[tauri::command]
async fn prefetch_project(state: State<'_, AppState>, id: String) -> Result<(), String> {
    project_info(state, id).await.map(|_| ())
}

/// Team members, requested after the page is on screen so they never delay the description.
#[tauri::command]
async fn project_members(id: String) -> Result<Vec<(String, String)>, String> {
    blocking(move || hub::members(&id)).await
}

#[tauri::command]
async fn project_version_rows(id: String) -> Result<Vec<modrinth::VersionRow>, String> {
    blocking(move || hub::version_rows(&id)).await
}

#[tauri::command]
async fn project_versions(project: String, mc: Option<String>, loaders: Vec<String>) -> Result<Vec<modrinth::Version>, String> {
    blocking(move || {
        let l: Vec<&str> = loaders.iter().map(String::as_str).collect();
        hub::versions(&project, mc.as_deref(), &l)
    })
    .await
}

// ---------- Minecraft versions / loaders ----------

#[tauri::command]
async fn game_versions(state: State<'_, AppState>) -> Result<Vec<mojang::VersionEntry>, String> {
    ensure_manifest(state.inner()).await
}

#[tauri::command(async)]
fn loader_list() -> Vec<(String, String)> {
    loader::LOADERS.iter().map(|(id, label)| (id.to_string(), label.to_string())).collect()
}

#[tauri::command]
async fn loader_versions(loader: String, mc: String) -> Result<Vec<String>, String> {
    blocking(move || loader::versions(&loader, &mc)).await
}

/// Which loaders support which Minecraft versions (greys out impossible combinations in New instance).
/// A loader whose metadata cannot be fetched is left out, so the UI can say why.
#[tauri::command]
async fn loader_support(state: State<'_, AppState>) -> Result<HashMap<String, Vec<String>>, String> {
    let all: Vec<String> = ensure_manifest(state.inner()).await?.into_iter().map(|e| e.id).collect();
    let mut out = state.loader_games.lock().unwrap().clone();
    let missing: Vec<&str> = loader::LOADERS.iter().map(|l| l.0).filter(|l| !out.contains_key(*l)).collect();
    let jobs: Vec<_> = missing
        .into_iter()
        .map(|l| {
            let (l, all) = (l.to_string(), all.clone());
            tauri::async_runtime::spawn_blocking(move || (l.clone(), loader::game_versions(&l, &all)))
        })
        .collect();
    for j in jobs {
        if let Ok((l, Ok(list))) = j.await {
            state.loader_games.lock().unwrap().insert(l.clone(), list.clone());
            out.insert(l, list);
        }
    }
    Ok(out)
}

#[tauri::command(async)]
fn loader_preferred(list: Vec<String>) -> String {
    loader::preferred(&list)
}

// ---------- Instances ----------

#[tauri::command(async)]
fn list_instances(state: State<'_, AppState>) -> Vec<store::Instance> {
    let mut all = store::load();
    let fresh: Vec<store::Instance> = std::mem::take(&mut *state.pending.lock().unwrap());
    if !fresh.is_empty() {
        for i in fresh {
            match all.iter_mut().find(|x| x.id == i.id) {
                Some(x) => *x = i,
                None => all.push(i),
            }
        }
        store::save(&all);
    }
    all
}

/// Creates the instance, then downloads the client jar (and installs the loader) in the background.
#[tauri::command]
async fn create_instance(
    app: AppHandle,
    state: State<'_, AppState>,
    name: String,
    version: String,
    kind: String,
    loader: String,
    loader_version: String,
) -> Result<store::Instance, String> {
    let name = if name.trim().is_empty() { "New instance".to_string() } else { name.trim().to_string() };
    let entry = find_entry(state.inner(), &version).await?;
    let inst = store::Instance {
        id: store::new_id(&name),
        name,
        version,
        kind,
        loader_version: if loader == "vanilla" { String::new() } else { loader_version },
        loader,
        modpack_id: String::new(),
        modpack_version: String::new(),
        max_ram: 2048,
        java: "java".into(),
        icon: store::random_icon(),
        extra: Default::default(),
    };
    let _ = std::fs::create_dir_all(store::instance_dir(&inst.id).join("mods"));
    let mut all = store::load();
    all.push(inst.clone());
    store::save(&all);
    install_instance(&app, state.inner(), inst.clone(), entry);
    Ok(inst)
}

/// Full install right after creation (Java, loader, libraries, client jar, assets), like the Modrinth App.
fn install_instance(app: &AppHandle, state: &AppState, inst: store::Instance, entry: mojang::VersionEntry) {
    launch::push_log(&state.logs, &inst.id, format!("Installing Minecraft {}…", inst.version));
    launch::install(inst, entry, state.downloads.clone(), notifier(app), state.logs.clone(), state.running.clone());
}

/// Installation tab: switch Minecraft / loader version (when given) and install again. Also "Repair": the install
/// downloads only what is missing or broken, so running it on an unchanged instance restores deleted files.
#[tauri::command]
async fn reinstall_instance(
    app: AppHandle,
    state: State<'_, AppState>,
    id: String,
    version: Option<String>,
    kind: Option<String>,
    loader: Option<String>,
    loader_version: Option<String>,
) -> Result<store::Instance, String> {
    if state.running.lock().unwrap().contains_key(&id) {
        return Err("Stop the instance before changing its installation".into());
    }
    let mut all = store::load();
    let inst = all.iter_mut().find(|i| i.id == id).ok_or("Instance not found")?;
    if let Some(v) = version {
        inst.version = v;
    }
    if let Some(k) = kind {
        inst.kind = k;
    }
    if let Some(l) = loader {
        inst.loader = l;
    }
    if let Some(lv) = loader_version {
        inst.loader_version = lv;
    }
    if inst.loader == "vanilla" {
        inst.loader_version.clear();
    }
    let inst = inst.clone();
    store::save(&all);
    let entry = find_entry(state.inner(), &inst.version).await?;
    install_instance(&app, state.inner(), inst.clone(), entry);
    Ok(inst)
}

#[tauri::command(async)]
fn update_instance(inst: store::Instance) -> Result<(), String> {
    let mut all = store::load();
    let slot = all.iter_mut().find(|i| i.id == inst.id).ok_or("Instance not found")?;
    *slot = inst;
    store::save(&all);
    Ok(())
}

/// Sets an instance icon: `builtin:<name>`, `custom` with `path` (an image file), or `""` (letter tile).
#[tauri::command(async)]
fn set_instance_icon(id: String, icon: String, path: Option<String>) -> Result<store::Instance, String> {
    match icon.as_str() {
        "custom" => store::set_custom_icon(&id, std::path::Path::new(path.as_deref().ok_or("No image picked")?))?,
        "" => store::remove_custom_icon(&id),
        b if b.strip_prefix("builtin:").is_some_and(|n| store::ICONS.contains(&n)) => store::remove_custom_icon(&id),
        _ => return Err("Unknown icon".into()),
    }
    let mut all = store::load();
    let slot = all.iter_mut().find(|i| i.id == id).ok_or("Instance not found")?;
    slot.icon = icon;
    let out = slot.clone();
    store::save(&all);
    Ok(out)
}

/// Custom instance icon as a data URL (`None` when the instance has none).
#[tauri::command(async)]
fn instance_icon(id: String) -> Option<String> {
    store::custom_icon_data(&id)
}

#[tauri::command]
fn instance_icons() -> Vec<&'static str> {
    store::ICONS.to_vec()
}

#[tauri::command(async)]
fn delete_instance(state: State<'_, AppState>, id: String) -> Result<(), String> {
    if state.running.lock().unwrap().contains_key(&id) {
        return Err("Stop the instance before deleting it".into());
    }
    // the list entry goes first so the instance disappears at once; a big folder is removed in the background
    let mut all = store::load();
    all.retain(|i| i.id != id);
    store::save(&all);
    state.pending.lock().unwrap().retain(|i| i.id != id);
    state.logs.lock().unwrap().remove(&id);
    let dir = store::instance_dir(&id);
    // renamed first, so a new instance with the same id never sees half-deleted files
    let trash = dir.with_extension(format!("deleting-{}", std::process::id()));
    let target = if std::fs::rename(&dir, &trash).is_ok() { trash } else { dir };
    std::thread::spawn(move || {
        let _ = std::fs::remove_dir_all(target);
    });
    Ok(())
}

#[tauri::command(async)]
fn duplicate_instance(state: State<'_, AppState>, id: String) -> Result<store::Instance, String> {
    if state.running.lock().unwrap().contains_key(&id) {
        return Err("Stop the instance before duplicating it".into());
    }
    let mut all = store::load();
    let mut copy = all.iter().find(|i| i.id == id).cloned().ok_or("Instance not found")?;
    copy.name = format!("{} (copy)", copy.name);
    copy.id = store::new_id(&copy.name);
    store::copy_dir_all(&store::instance_dir(&id), &store::instance_dir(&copy.id)).map_err(|e| e.to_string())?;
    all.push(copy.clone());
    store::save(&all);
    Ok(copy)
}

#[tauri::command]
async fn play(app: AppHandle, state: State<'_, AppState>, id: String) -> Result<(), String> {
    let inst = store::load().into_iter().find(|i| i.id == id).ok_or("Instance not found")?;
    // claim the slot before the first await: a double click used to pass the check twice and start two
    // games (two JVMs writing the same files)
    {
        let mut run = state.running.lock().unwrap();
        if run.contains_key(&id) {
            return Ok(());
        }
        run.insert(id.clone(), None);
    }
    let st = state.inner();
    let entry = match find_entry(st, &inst.version).await {
        Ok(e) => e,
        Err(e) => {
            st.running.lock().unwrap().remove(&id);
            return Err(e);
        }
    };
    launch::push_log(&st.logs, &id, format!("Preparing {}…", inst.version));
    launch::launch(inst, entry, st.downloads.clone(), notifier(&app), st.logs.clone(), st.running.clone());
    Ok(())
}

#[tauri::command(async)]
fn stop(state: State<'_, AppState>, id: String) {
    launch::stop(&state.running, &id);
}

/// Ids that are busy (installing or running) and whether the game process exists yet.
#[tauri::command(async)]
fn running_instances(state: State<'_, AppState>) -> HashMap<String, bool> {
    state.running.lock().unwrap().iter().map(|(k, v)| (k.clone(), v.is_some())).collect()
}

#[tauri::command(async)]
fn instance_logs(state: State<'_, AppState>, id: String, since: usize) -> (usize, Vec<String>) {
    state.logs.lock().unwrap().get(&id).map(|b| b.since(since)).unwrap_or_default()
}

/// Physical RAM in MB (0 when unknown); caps the memory slider.
#[tauri::command]
fn total_ram() -> u64 {
    launch::total_ram_mb()
}

#[tauri::command(async)]
fn instance_content(id: String, folder: String) -> Result<Vec<String>, String> {
    match folder.as_str() {
        "mods" | "resourcepacks" | "shaderpacks" | "datapacks" => Ok(store::content(&id, &folder)),
        "saves" => Ok(store::worlds(&id)),
        _ => Err(format!("Unknown folder {folder}")),
    }
}

#[tauri::command(async)]
fn open_instance_folder(id: String) {
    store::open_folder(&store::instance_dir(&id));
}

/// Installs a Modrinth project (mod, resource pack, shader) into an instance, with dependencies.
#[tauri::command(async)]
fn install_content(app: AppHandle, state: State<'_, AppState>, id: String, project: String, title: String, ptype: String) -> Result<(), String> {
    let inst = store::load().into_iter().find(|i| i.id == id).ok_or("Instance not found")?;
    launch::push_log(&state.logs, &id, format!("Installing {title}…"));
    content::install(inst, project, title, ptype, state.downloads.clone(), notifier(&app), state.logs.clone());
    Ok(())
}

/// Installs a chosen version of a project (Versions tab) or, with `replace`, updates an installed file.
#[tauri::command(async)]
#[allow(clippy::too_many_arguments)]
fn install_content_version(app: AppHandle, state: State<'_, AppState>, id: String, project: String, version: String, title: String, ptype: String, replace: Option<String>) -> Result<(), String> {
    let inst = store::load().into_iter().find(|i| i.id == id).ok_or("Instance not found")?;
    launch::push_log(&state.logs, &id, format!("Installing {title}…"));
    content::install_ver(inst, project, Some(version), replace, title, ptype, state.downloads.clone(), notifier(&app), state.logs.clone());
    Ok(())
}

/// Update check for one content folder (mods / resourcepacks / shaderpacks) of an instance.
#[tauri::command]
async fn check_updates(id: String, folder: String) -> Result<Vec<content::UpdateItem>, String> {
    blocking(move || {
        let inst = store::load().into_iter().find(|i| i.id == id).ok_or_else(|| "Instance not found".to_string())?;
        content::updates(&inst, &folder)
    })
    .await
}

/// Opens an http(s) link in the system browser (description links must never navigate the app webview).
#[tauri::command(async)]
fn open_url(url: String) -> Result<(), String> {
    if !(url.starts_with("https://") || url.starts_with("http://")) {
        return Err("Only http(s) links can be opened".into());
    }
    store::open_url(&url);
    Ok(())
}

// ---------- Modpacks ----------

fn modpack_env(app: &AppHandle, st: &AppState) -> modpack::Env {
    modpack::Env {
        manifest: st.pack_manifest.clone(),
        dls: st.downloads.clone(),
        ctx: notifier(app),
        logs: st.logs.clone(),
        running: st.running.clone(),
        pending: st.pending.clone(),
    }
}

#[tauri::command(async)]
fn curseforge_available() -> bool {
    curseforge::available()
}

/// Installs (or updates, when `update` is an instance id) a modpack version picked from Modrinth / CurseForge.
#[tauri::command(async)]
fn install_modpack(app: AppHandle, state: State<'_, AppState>, project: String, version: String, url: String, filename: String, update: Option<String>, icon: Option<String>) {
    let upd = update.and_then(|id| store::load().into_iter().find(|i| i.id == id));
    modpack::start(modpack::Source::Url { url, filename, project, version, icon: icon.unwrap_or_default() }, upd, modpack_env(&app, state.inner()));
}

/// Imports a local .mrpack / CurseForge .zip.
#[tauri::command(async)]
fn import_modpack(app: AppHandle, state: State<'_, AppState>, path: String) {
    modpack::start(modpack::Source::File(path.into()), None, modpack_env(&app, state.inner()));
}

// ---------- Account ----------

#[derive(Serialize)]
struct AccountInfo {
    name: String,
    uuid: String,
}

#[derive(Serialize)]
#[serde(tag = "state", rename_all = "lowercase")]
enum AuthInfo {
    Idle,
    Code { code: String, uri: String },
    Working { message: String },
    Error { message: String },
}

#[derive(Serialize)]
struct AccountState {
    account: Option<AccountInfo>,
    auth: AuthInfo,
    client_id: String,
}

#[tauri::command(async)]
fn account_state(state: State<'_, AppState>) -> AccountState {
    let account = state.account.lock().unwrap().as_ref().map(|a| AccountInfo { name: a.name.clone(), uuid: a.uuid.clone() });
    let auth = match &*state.auth.lock().unwrap() {
        auth::Auth::Idle => AuthInfo::Idle,
        auth::Auth::Code { code, uri } => AuthInfo::Code { code: code.clone(), uri: uri.clone() },
        auth::Auth::Working(m) => AuthInfo::Working { message: m.clone() },
        auth::Auth::Error(m) => AuthInfo::Error { message: m.clone() },
    };
    AccountState { account, auth, client_id: store::client_id() }
}

#[tauri::command(async)]
fn login_start(app: AppHandle, state: State<'_, AppState>, client_id: String) -> Result<(), String> {
    let id = client_id.trim().to_string();
    if !config::is_valid_client_id(&id) {
        return Err("That is not a valid Azure application (client) ID".into());
    }
    store::save_client_id(&id);
    auth::start_login(id, state.auth.clone(), state.account.clone(), notifier(&app));
    Ok(())
}

const SIGNIN_REDIRECT: &str = "https://login.live.com/oauth20_desktop.srf";

/// Modrinth-style sign-in: Microsoft's page in its own window, watched until it lands on the desktop redirect
/// (`apps/app/src/api/auth.rs` `sign_in`). No Azure client ID needed (official launcher title ID + SISU).
#[tauri::command(async)]
fn login_webview(app: AppHandle, state: State<'_, AppState>) {
    let auth_state = state.auth.clone();
    let handle = app.clone();
    auth::start_webview_login(state.auth.clone(), state.account.clone(), notifier(&app), move |url| {
        use tauri::{WebviewUrl, WebviewWindowBuilder};
        if let Some(old) = handle.get_webview_window("signin") {
            let _ = old.destroy();
        }
        let target: tauri::Url = url.parse().map_err(|e: <tauri::Url as std::str::FromStr>::Err| e.to_string())?;
        let win = WebviewWindowBuilder::new(&handle, "signin", WebviewUrl::External(target))
            .title("Sign in with Microsoft")
            .always_on_top(true)
            .min_inner_size(500.0, 500.0)
            .inner_size(1000.0, 700.0)
            .focused(true)
            .center()
            .build()
            .map_err(|e| e.to_string())?;
        let _ = win.request_user_attention(Some(tauri::UserAttentionType::Critical));
        let start = std::time::Instant::now();
        let result = loop {
            // window closed by the user
            if win.title().is_err() {
                break Err("Cancelled".to_string());
            }
            // "Cancel" in the account dialog
            if !matches!(*auth_state.lock().unwrap(), auth::Auth::Working(_)) {
                break Err("Cancelled".to_string());
            }
            if let Ok(u) = win.url() {
                if u.as_str().starts_with(SIGNIN_REDIRECT) && u.query_pairs().any(|(k, _)| k == "code" || k == "error") {
                    break Ok(u.to_string());
                }
            }
            if start.elapsed() > Duration::from_secs(600) {
                break Err("Sign-in timed out".to_string());
            }
            std::thread::sleep(Duration::from_millis(150));
        };
        let _ = win.destroy();
        if result.is_ok() {
            *auth_state.lock().unwrap() = auth::Auth::Working("Signing in to Minecraft…".into());
        }
        result
    });
}

#[tauri::command(async)]
fn login_cancel(state: State<'_, AppState>) {
    *state.auth.lock().unwrap() = auth::Auth::Idle;
}

#[tauri::command(async)]
fn sign_out(state: State<'_, AppState>) {
    auth::sign_out(&state.account);
    *state.auth.lock().unwrap() = auth::Auth::Idle;
}

// ---------- Skins ----------

#[tauri::command(async)]
fn skins_list() -> skins::Saved {
    skins::load()
}

#[tauri::command(async)]
fn skin_texture(id: String) -> Result<String, String> {
    skins::skin_data_url(&id)
}

#[tauri::command(async)]
fn skin_upsert(id: Option<String>, name: String, slim: bool, cape: Option<String>, png: Option<String>) -> Result<skins::Saved, String> {
    skins::upsert(id, name, slim, cape, png)
}

#[tauri::command(async)]
fn skin_delete(id: String) -> Result<skins::Saved, String> {
    skins::delete(&id)
}

#[tauri::command(async)]
fn skin_select(id: String) -> Result<skins::Saved, String> {
    skins::select(&id)
}

#[tauri::command(async)]
fn skin_import(name: String, data_url: String, slim: bool, cape: Option<String>, uuid: Option<String>) -> Result<skins::Saved, String> {
    skins::import_data_url(&name, &data_url, slim, cape, uuid)
}

#[tauri::command(async)]
fn skin_mark_imported(uuid: String) -> Result<skins::Saved, String> {
    skins::mark_imported(&uuid)
}

fn token(state: &AppState) -> Result<String, String> {
    state.account.lock().unwrap().as_ref().map(|a| a.mc_token.clone()).ok_or_else(|| "Sign in first".to_string())
}

/// Current skin + capes of the signed-in account.
#[tauri::command]
async fn skin_profile(state: State<'_, AppState>) -> Result<skins::Profile, String> {
    let t = token(state.inner())?;
    blocking(move || skins::fetch_profile(&t)).await
}

#[tauri::command]
async fn skin_apply(state: State<'_, AppState>, id: String, owned_capes: Vec<String>) -> Result<(), String> {
    let t = token(state.inner())?;
    blocking(move || skins::apply(&t, &id, &owned_capes)).await
}

// ---------- Storage / data folder / Java ----------

#[tauri::command]
async fn scan_storage() -> Result<appdata::Usage, String> {
    let all = store::load();
    let ids: Vec<String> = all.iter().map(|i| i.id.clone()).collect();
    let used: Vec<String> = all.iter().map(|i| i.version.clone()).collect();
    blocking(move || Ok(appdata::scan(&ids, &used))).await
}

#[tauri::command]
async fn delete_paths(paths: Vec<String>) -> Result<usize, String> {
    blocking(move || appdata::delete_paths(&paths)).await
}

#[tauri::command]
async fn test_java(path: String) -> Result<String, String> {
    blocking(move || appdata::java_version(&path)).await
}

#[tauri::command(async)]
fn migrate_data(app: AppHandle, state: State<'_, AppState>, dst: String, delete_old: bool) -> Result<(), String> {
    appdata::start_migration(dst.into(), delete_old, state.mig.clone(), notifier(&app))
}

#[tauri::command(async)]
fn migration_state(state: State<'_, AppState>) -> appdata::Mig {
    state.mig.lock().unwrap().clone()
}

#[tauri::command(async)]
fn path_exists(path: String) -> bool {
    std::path::Path::new(&path).is_file()
}

#[tauri::command(async)]
fn default_root() -> String {
    store::default_root().to_string_lossy().to_string()
}

#[derive(Serialize)]
struct MoveTarget {
    path: String,
    error: Option<String>,
}

/// Where a picked folder would move the data to (a non-empty folder gets its own sub folder) and why not, if invalid.
#[tauri::command(async)]
fn migration_target(picked: String) -> MoveTarget {
    let p = std::path::PathBuf::from(picked);
    let t = if appdata::is_effectively_empty(&p) { p } else { p.join("EmeraldLauncher") };
    MoveTarget { error: appdata::validate(&store::root(), &t).err(), path: t.to_string_lossy().to_string() }
}

#[derive(Serialize)]
struct Locations {
    data: String,
    config: String,
    client_id_from_env: bool,
}

#[tauri::command(async)]
fn locations() -> Locations {
    Locations {
        data: store::root().to_string_lossy().to_string(),
        config: config::user_path().to_string_lossy().to_string(),
        client_id_from_env: store::client_id_from_env(),
    }
}

#[tauri::command(async)]
fn open_path(path: String) {
    store::open_folder(std::path::Path::new(&path));
}

/// Native file / folder pickers (what the egui app did with `rfd`).
#[tauri::command]
async fn pick_file(name: String, exts: Vec<String>) -> Option<String> {
    tauri::async_runtime::spawn_blocking(move || {
        let mut d = rfd::FileDialog::new();
        if !exts.is_empty() {
            let e: Vec<&str> = exts.iter().map(String::as_str).collect();
            d = d.add_filter(&name, &e);
        }
        d.pick_file().map(|p| p.to_string_lossy().to_string())
    })
    .await
    .ok()
    .flatten()
}

#[tauri::command]
async fn pick_folder() -> Option<String> {
    tauri::async_runtime::spawn_blocking(|| rfd::FileDialog::new().pick_folder().map(|p| p.to_string_lossy().to_string())).await.ok().flatten()
}

// ---------- Updater ----------

#[tauri::command(async)]
fn update_state(state: State<'_, AppState>) -> updater::State {
    state.updater.lock().unwrap().clone()
}

#[tauri::command(async)]
fn install_update(app: AppHandle, state: State<'_, AppState>) {
    let info = match &*state.updater.lock().unwrap() {
        updater::State::Available(i) => i.clone(),
        _ => return,
    };
    updater::install(info, state.updater.clone(), notifier(&app));
}

#[tauri::command]
fn restart_app(app: AppHandle) {
    if let Ok(exe) = std::env::current_exe() {
        let _ = std::process::Command::new(exe).spawn();
    }
    app.exit(0);
}

#[tauri::command(async)]
fn app_version(app: AppHandle) -> String {
    app.package_info().version.to_string()
}

// ---------- Instance extras ----------

/// Most recently played world of an instance (name + icon.png as data URL), for the Home cards.
fn content_path(id: &str, folder: &str, name: &str) -> Result<std::path::PathBuf, String> {
    if !["mods", "resourcepacks", "shaderpacks", "datapacks", "saves"].contains(&folder) || name.contains(['/', '\\']) || name.starts_with('.') || name.is_empty() {
        return Err("Invalid path".into());
    }
    Ok(store::instance_dir(id).join(folder).join(name))
}

#[tauri::command]
async fn instance_thumb(id: String) -> Result<Option<thumb::Thumb>, String> {
    let version = store::load().into_iter().find(|i| i.id == id).map(|i| i.version).unwrap_or_default();
    blocking(move || Ok(thumb::render(&store::instance_dir(&id), &version))).await
}

/// Enables / disables a mod or pack by adding / removing the `.disabled` suffix.
#[tauri::command(async)]
fn content_toggle(id: String, folder: String, name: String) -> Result<(), String> {
    let p = content_path(&id, &folder, &name)?;
    let target = match name.strip_suffix(".disabled") {
        Some(n) => p.with_file_name(n),
        None => p.with_file_name(format!("{name}.disabled")),
    };
    std::fs::rename(p, target).map_err(|e| e.to_string())
}

#[tauri::command(async)]
fn content_delete(id: String, folder: String, name: String) -> Result<(), String> {
    let p = content_path(&id, &folder, &name)?;
    if p.is_dir() {
        std::fs::remove_dir_all(p).map_err(|e| e.to_string())
    } else {
        std::fs::remove_file(p).map_err(|e| e.to_string())
    }
}

/// Reads a small file (skin PNG) as base64 for the frontend.
#[tauri::command(async)]
fn read_file_b64(path: String) -> Result<String, String> {
    use base64::Engine;
    let md = std::fs::metadata(&path).map_err(|e| e.to_string())?;
    if md.len() > 2_000_000 {
        return Err("File is too large".into());
    }
    std::fs::read(&path).map(|b| base64::engine::general_purpose::STANDARD.encode(b)).map_err(|e| e.to_string())
}


// ---------- Instance page (egui parity) ----------

#[derive(Serialize)]
struct InstInfo {
    dir: String,
    jar_ready: bool,
    jar_size: Option<u64>,
    loader_installed: bool,
}

/// Header / Files tab data: folder, client jar state, loader install state.
#[tauri::command(async)]
fn instance_info(id: String) -> Option<InstInfo> {
    let inst = store::load().into_iter().find(|i| i.id == id)?;
    let jar = store::jar_path(&inst.version);
    Some(InstInfo {
        dir: store::instance_dir(&id).display().to_string(),
        jar_ready: jar.exists(),
        jar_size: std::fs::metadata(&jar).ok().map(|m| m.len()),
        loader_installed: inst.loader == "vanilla" || loader::installed(&inst.loader, &inst.version, &inst.loader_version).is_some(),
    })
}

#[derive(Serialize)]
struct ContentMeta {
    file: String,
    name: String,
    desc: String,
    icon: Option<String>,
}

/// Name, description and icon (data URL) read from the jar / pack of each file, for the content rows.
#[tauri::command]
async fn content_meta(id: String, folder: String, names: Vec<String>) -> Result<Vec<ContentMeta>, String> {
    blocking(move || {
        use base64::Engine;
        names
            .into_iter()
            .map(|n| {
                let p = content_path(&id, &folder, &n)?;
                let m = jarmeta::read(&p, &folder);
                let icon = jarmeta::icon_bytes(&p, &folder)
                    .ok()
                    .map(|b| format!("data:image/png;base64,{}", base64::engine::general_purpose::STANDARD.encode(b)));
                Ok(ContentMeta { file: n, name: m.name, desc: m.desc, icon })
            })
            .collect()
    })
    .await
}

#[derive(Serialize)]
struct Resolved {
    project: Option<String>,
    title: String,
    desc: String,
    author: String,
    downloads: u64,
    icon: String,
}

/// Details for a file already in an instance: found on Modrinth by SHA-1, else what the file itself says.
#[tauri::command]
async fn resolve_installed(id: String, folder: String, name: String) -> Result<Resolved, String> {
    blocking(move || {
        let p = content_path(&id, &folder, &name)?;
        let meta = jarmeta::read(&p, &folder);
        Ok(match modrinth::sha1_of(&p).and_then(|h| modrinth::hit_by_hash(&h)) {
            Ok(h) => Resolved {
                project: Some(h.id),
                title: h.title,
                desc: if h.desc.is_empty() { meta.desc } else { h.desc },
                author: h.author,
                downloads: h.downloads,
                icon: h.icon,
            },
            Err(_) => Resolved { project: None, title: meta.name, desc: meta.desc, author: String::new(), downloads: 0, icon: String::new() },
        })
    })
    .await
}

/// "+ Add file": copies the picked files into the instance's content folder.
#[tauri::command(async)]
fn add_content(id: String, folder: String, paths: Vec<String>) -> Result<usize, String> {
    if !["mods", "resourcepacks", "shaderpacks", "datapacks"].contains(&folder.as_str()) {
        return Err("Invalid folder".into());
    }
    let dir = store::instance_dir(&id).join(&folder);
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let mut n = 0;
    for p in paths {
        let p = std::path::PathBuf::from(p);
        if let Some(name) = p.file_name() {
            if std::fs::copy(&p, dir.join(name)).is_ok() {
                n += 1;
            }
        }
    }
    Ok(n)
}

/// Multi-select file picker.
#[tauri::command]
async fn pick_files(name: String, exts: Vec<String>) -> Vec<String> {
    tauri::async_runtime::spawn_blocking(move || {
        let mut d = rfd::FileDialog::new();
        if !exts.is_empty() {
            let e: Vec<&str> = exts.iter().map(String::as_str).collect();
            d = d.add_filter(&name, &e);
        }
        d.pick_files().unwrap_or_default().into_iter().map(|p| p.to_string_lossy().to_string()).collect()
    })
    .await
    .unwrap_or_default()
}

// ---------- Seed map (embedded WKD World Explorer) ----------

#[derive(Serialize)]
struct WorldOut {
    /// directory name under `saves/` (the display name may differ or repeat)
    folder: String,
    name: String,
    /// string: seeds exceed JS safe integers
    seed: Option<String>,
    version: Option<String>,
    last_played: i64,
    player: Option<([f64; 3], i32)>,
}

#[tauri::command(async)]
fn instance_worlds(id: String) -> Vec<WorldOut> {
    nbt::instance_worlds(&store::instance_dir(&id))
        .into_iter()
        .map(|w| WorldOut { folder: w.folder.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default(), name: w.name, seed: w.seed.map(|s| s.to_string()), version: w.version, last_played: w.last_played, player: w.player })
        .collect()
}

/// Asks where to save, then writes the world as a WorldCard PNG. `None` when the dialog is cancelled.
#[tauri::command]
async fn export_world(state: State<'_, AppState>, id: String, folder: String) -> Result<Option<String>, String> {
    if state.running.lock().unwrap().contains_key(&id) {
        return Err("Stop the instance before exporting a world".into());
    }
    let world = content_path(&id, "saves", &folder)?;
    let version = store::load().into_iter().find(|i| i.id == id).map(|i| i.version).unwrap_or_default();
    blocking(move || {
        let Some(dest) = rfd::FileDialog::new().add_filter("WorldCard PNG", &["png"]).set_file_name(format!("{folder}.png")).save_file() else {
            return Ok(None);
        };
        worldcard::export(&world, &version, &dest)?;
        Ok(Some(dest.to_string_lossy().into_owned()))
    })
    .await
}

/// Fills the site's own seed form from the URL fragment (`#lbseed=..&lbver=..`); the seed form cannot be reached from the app page.
const MAP_INIT_JS: &str = r#"(function(){
if(window.top!==window)return;
var last=null;
function arg(k){var m=location.hash.match(new RegExp('[#&]'+k+'=([^&]*)'));return m?decodeURIComponent(m[1]):null;}
function setv(el,v){var proto=el.tagName==='SELECT'?HTMLSelectElement.prototype:HTMLInputElement.prototype;Object.getOwnPropertyDescriptor(proto,'value').set.call(el,v);el.dispatchEvent(new Event('input',{bubbles:true}));el.dispatchEvent(new Event('change',{bubbles:true}));}
function hasTok(t,v){var i=t.indexOf(v);while(i>=0){var a=i===0||/\s/.test(t[i-1]),b=i+v.length>=t.length||/\s/.test(t[i+v.length]);if(a&&b)return true;i=t.indexOf(v,i+1);}return false;}
window.lbApply=function(){
 var seed=arg('lbseed'),ver=arg('lbver'),key=(seed||'')+'|'+(ver||'');
 if(seed===null||key===last)return;
 var tries=0;
 (function t(){
  var inp=document.querySelector('input[aria-label*="seed" i],input[name*="seed" i],input[id*="seed" i],input[placeholder*="seed" i]');
  var btn=[].slice.call(document.querySelectorAll('button')).find(function(b){return /^\s*load\s*$/i.test(b.textContent);});
  var sel=null,opt=null;
  if(ver){[].slice.call(document.querySelectorAll('select')).some(function(s){var o=[].slice.call(s.options).find(function(o){return hasTok(o.text,ver);});if(o){sel=s;opt=o;return true;}return false;});}
  if(inp&&btn&&(!ver||opt||tries>=40)){if(sel)setv(sel,opt.value);setv(inp,seed);btn.click();last=key;return;}
  if(++tries<120)setTimeout(t,200);
 })();
};
if(document.readyState==='loading')document.addEventListener('DOMContentLoaded',window.lbApply);else window.lbApply();
window.addEventListener('hashchange',window.lbApply);
/* Full page: the explorer box (common ancestor of the seed form and the map canvas) is pinned over the whole
   webview, and every box between it and the canvas is stretched, so the map fills the view instead of a strip. */
function imp(el,k,v){el.style.setProperty(k,v,'important');}
var fitted=null;
function lbFit(){
 var cvs=[].slice.call(document.querySelectorAll('canvas')).filter(function(c){var r=c.getBoundingClientRect();return r.width>150&&r.height>80;});
 if(!cvs.length)return;
 var area=function(c){var r=c.getBoundingClientRect();return r.width*r.height;};
 cvs.sort(function(a,b){return area(b)-area(a);});
 var cv=cvs[0];
 if(fitted&&fitted.cv===cv&&fitted.root.isConnected)return;
 var inp=document.querySelector('input[aria-label*="seed" i],input[name*="seed" i],input[id*="seed" i],input[placeholder*="seed" i]');
 var root=cv.parentElement;
 if(inp){while(root&&!root.contains(inp))root=root.parentElement;}
 if(!root||root===document.body||root===document.documentElement){root=cv.parentElement;for(var i=0;i<3&&root.parentElement&&root.parentElement!==document.body;i++)root=root.parentElement;}
 imp(document.documentElement,'overflow','hidden');imp(document.body,'overflow','hidden');
 imp(root,'position','fixed');imp(root,'inset','0');imp(root,'width','100vw');imp(root,'height','100vh');
 imp(root,'max-width','none');imp(root,'max-height','none');imp(root,'margin','0');imp(root,'z-index','2147483000');
 imp(root,'overflow','hidden');imp(root,'box-sizing','border-box');
 var chain=[],e=cv.parentElement;
 while(e&&e!==root){chain.unshift(e);e=e.parentElement;}
 var parent=root;
 chain.forEach(function(el){
  var cs=getComputedStyle(parent);
  if(cs.display.indexOf('grid')>=0){
   var rows=cs.gridTemplateRows.split(/\s+/).filter(Boolean);
   if(rows.length>1){var top=el.getBoundingClientRect().top-parent.getBoundingClientRect().top,acc=0,idx=rows.length-1,gap=parseFloat(cs.rowGap)||0;
    for(var j=0;j<rows.length;j++){if(top<acc+(parseFloat(rows[j])||0)-1){idx=j;break;}acc+=(parseFloat(rows[j])||0)+gap;}
    imp(parent,'grid-template-rows',rows.map(function(r,k){return k===idx?'minmax(0,1fr)':'auto';}).join(' '));}
   imp(el,'height','auto');imp(el,'align-self','stretch');}
  else if(cs.display.indexOf('flex')>=0&&cs.flexDirection.indexOf('row')===0){imp(el,'align-self','stretch');imp(el,'height','auto');}
  else{if(cs.display.indexOf('flex')<0){imp(parent,'display','flex');imp(parent,'flex-direction','column');}imp(el,'flex','1 1 0');imp(el,'height','auto');}
  imp(el,'min-height','0');imp(el,'max-height','none');
  parent=el;
 });
 fitted={cv:cv,root:root};
 setTimeout(function(){window.dispatchEvent(new Event('resize'));},50);
}
setInterval(lbFit,1000);
window.addEventListener('load',lbFit);
})();"#;

fn map_url_ok(u: &tauri::Url) -> bool {
    u.scheme() == "about" || (u.scheme() == "https" && matches!(u.host_str(), Some("wkd.gg") | Some("www.wkd.gg")))
}

/// Same trick as the Modrinth App's ads webview (`apps/app/src/api/ads.rs`): Tauri's `hide()` alone leaves the
/// WebView2 controller alive and able to keep input focus, so the main UI can stop receiving clicks. Toggling the
/// controller's own visibility (and parking the view off-screen) releases it for real.
fn set_webview_visible<R: tauri::Runtime>(webview: &tauri::Webview<R>, visible: bool) {
    #[cfg(not(windows))]
    {
        let _ = visible;
    }
    let _ = webview.with_webview(move |wv| {
        #[cfg(windows)]
        {
            use webview2_com::Microsoft::Web::WebView2::Win32::{ICoreWebView2_19, COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_LOW, COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_NORMAL};
            use windows_core::Interface;
            let controller = wv.controller();
            unsafe { controller.SetIsVisible(visible) }.ok();
            // hidden: let WebView2 trim its renderer (caches, GPU memory) — what Edge does for background tabs.
            // Needs WebView2 runtime 114+; older runtimes simply don't have the interface.
            let level = if visible { COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_NORMAL } else { COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_LOW };
            if let Ok(core) = unsafe { controller.CoreWebView2() } {
                if let Ok(c19) = core.cast::<ICoreWebView2_19>() {
                    let _ = unsafe { c19.SetMemoryUsageTargetLevel(level) };
                }
            }
        }
        #[cfg(not(windows))]
        {
            let _ = (&wv, visible);
        }
    });
}

/// One map call at a time: overlapping `map_show`s (resize bursts) used to both see "no webview yet" and both try to
/// create the label `map`.
static MAP_LOCK: Mutex<()> = Mutex::new(());
/// Whether the map is meant to be on screen (so a window restore never reveals a parked map).
static MAP_SHOWN: AtomicBool = AtomicBool::new(false);

fn map_show_blocking(app: AppHandle, target: tauri::Url, x: f64, y: f64, w: f64, h: f64) -> Result<(), String> {
    use tauri::{LogicalPosition, LogicalSize, WebviewBuilder, WebviewUrl};
    let _g = MAP_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let (pos, size) = (LogicalPosition::new(x.max(0.0), y.max(0.0)), LogicalSize::new(w.max(10.0), h.max(10.0)));
    if let Some(wv) = app.get_webview("map") {
        wv.set_position(pos).map_err(|e| e.to_string())?;
        wv.set_size(size).map_err(|e| e.to_string())?;
        // Only the fragment changes between seeds: the page applies it itself, no reload.
        let same_page = wv.url().map(|c| c.as_str().split('#').next() == target.as_str().split('#').next()).unwrap_or(false);
        if !same_page || wv.url().map(|c| c.fragment() != target.fragment()).unwrap_or(true) {
            wv.navigate(target).map_err(|e| e.to_string())?;
        }
        wv.show().map_err(|e| e.to_string())?;
        set_webview_visible(&wv, true);
        MAP_SHOWN.store(true, Ordering::SeqCst);
        Ok(())
    } else {
        let win = app.get_window("main").ok_or("No main window")?;
        let b = WebviewBuilder::new("map", WebviewUrl::External(target)).initialization_script(MAP_INIT_JS).on_navigation(map_url_ok);
        let wv = win.add_child(b, pos, size).map_err(|e| e.to_string())?;
        set_webview_visible(&wv, true);
        MAP_SHOWN.store(true, Ordering::SeqCst);
        Ok(())
    }
}

/// Shows the WKD map as a child webview over the given rectangle (CSS px, relative to the window).
/// `async` on purpose: a sync command runs on the main thread, and creating a webview from there deadlocks the
/// whole UI on Windows (Tauri docs); `spawn_blocking` keeps the UI thread free while the main thread builds it.
#[tauri::command]
async fn map_show(app: AppHandle, url: String, x: f64, y: f64, w: f64, h: f64) -> Result<(), String> {
    let target: tauri::Url = url.parse().map_err(|e: <tauri::Url as std::str::FromStr>::Err| e.to_string())?;
    if !map_url_ok(&target) {
        return Err("Only wkd.gg can be shown here".into());
    }
    if !(x.is_finite() && y.is_finite() && w.is_finite() && h.is_finite()) || w < 10.0 || h < 10.0 {
        return Ok(()); // layout not ready yet: never size the native view from garbage
    }
    tauri::async_runtime::spawn_blocking(move || map_show_blocking(app, target, x, y, w, h)).await.map_err(|e| e.to_string())?
}

/// Hides the map (never touches focus: forcing it caused a focus ping-pong and flicker).
#[tauri::command]
async fn map_hide(app: AppHandle) {
    let _ = tauri::async_runtime::spawn_blocking(move || {
        let _g = MAP_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        MAP_SHOWN.store(false, Ordering::SeqCst);
        if let Some(wv) = app.get_webview("map") {
            let _ = wv.set_position(tauri::PhysicalPosition::new(-10000, -10000));
            let _ = wv.hide();
            set_webview_visible(&wv, false);
        }
    })
    .await;
}

/// Modrinth App (`apps/app/src/api/ads.rs`, `sync_webview_visibility_for_main_window`): whenever the window is
/// minimized / restored, every webview's WebView2 controller is switched invisible / visible. Without this, a
/// WebView2 that was minimized or covered by another app can come back alive but deaf to mouse and keyboard.
fn sync_webview_visibility(app: &AppHandle, win: &tauri::Window, was_minimized: &AtomicBool) {
    let minimized = win.is_minimized().unwrap_or(false);
    if minimized == was_minimized.swap(minimized, Ordering::SeqCst) {
        return;
    }
    let mut seen = std::collections::HashSet::new();
    let mut all = Vec::new();
    for wv in win.webviews() {
        seen.insert(wv.label().to_string());
        all.push(wv);
    }
    for (_, wv) in app.webviews() {
        if seen.insert(wv.label().to_string()) {
            all.push(wv);
        }
    }
    for wv in all {
        let visible = !minimized && (wv.label() != "map" || MAP_SHOWN.load(Ordering::SeqCst));
        set_webview_visible(&wv, visible);
    }
}

/// Windows native glass (window-vibrancy): Mica on Windows 11, Acrylic fallback on Windows 10. Returns whether an
/// effect is on, so the UI only turns its own background transparent when something real shows behind it.
#[tauri::command]
fn set_win_glass(app: AppHandle, on: bool) -> bool {
    #[cfg(windows)]
    {
        let Some(win) = app.get_window("main") else { return false };
        let _ = window_vibrancy::clear_mica(&win);
        let _ = window_vibrancy::clear_acrylic(&win);
        if !on {
            return false;
        }
        window_vibrancy::apply_mica(&win, Some(true)).is_ok()
            || window_vibrancy::apply_acrylic(&win, Some((16, 18, 36, 140))).is_ok()
    }
    #[cfg(not(windows))]
    {
        let _ = (app, on);
        false
    }
}

/// Like Modrinth's `show_window`: the window starts hidden and is shown (and focused, once) after Vue has mounted.
#[tauri::command]
fn show_window(app: AppHandle) {
    if let Some(win) = app.get_window("main") {
        let _ = win.show();
        let _ = win.set_focus();
    }
}

// ---------- Downloads ----------

#[tauri::command(async)]
fn downloads(state: State<'_, AppState>) -> Vec<mojang::Download> {
    state.downloads.lock().unwrap().clone()
}

#[tauri::command(async)]
fn clear_finished_downloads(state: State<'_, AppState>) {
    state.downloads.lock().unwrap().retain(|d| d.status == mojang::Status::Running);
}

// ---------- Settings ----------

#[tauri::command(async)]
fn get_settings() -> settings::Settings {
    settings::load()
}

#[tauri::command(async)]
fn save_settings(s: settings::Settings) {
    settings::save(&s);
}

pub fn run() {
    tauri::Builder::default()
        // macOS 26 Liquid Glass (NSGlassEffectView, vibrancy fallback); no-op elsewhere
        .plugin(tauri_plugin_liquid_glass::init())
        .manage(AppState {
            downloads: Arc::new(Mutex::new(Vec::new())),
            logs: Arc::new(Mutex::new(HashMap::new())),
            running: Arc::new(Mutex::new(HashMap::new())),
            manifest: Mutex::new(None),
            pack_manifest: Arc::new(Mutex::new(None)),
            pending: Arc::new(Mutex::new(Vec::new())),
            account: Arc::new(Mutex::new(auth::load())),
            auth: Arc::new(Mutex::new(auth::Auth::Idle)),
            updater: updater::new_state(),
            mig: Arc::new(Mutex::new(appdata::Mig::default())),
            loader_games: Mutex::new(HashMap::new()),
            project_cache: Mutex::new(HashMap::new()),
        })
        .setup(|app| {
            config::ensure_file();
            emeraldlauncher_core::discord::init();
            if let Some(main_window) = app.get_window("main") {
                let app_handle = app.handle().clone();
                let event_window = main_window.clone();
                let was_minimized = Arc::new(AtomicBool::new(false));
                let follow_up = Arc::new(AtomicBool::new(false));
                main_window.on_window_event(move |_| {
                    sync_webview_visibility(&app_handle, &event_window, &was_minimized);
                    // second pass after the OS finished the transition (same as Modrinth's 100 ms follow-up).
                    // One pending pass at a time: this handler fires on every move/resize event, and it used to
                    // spawn an OS thread for each of them.
                    if follow_up.swap(true, Ordering::SeqCst) {
                        return;
                    }
                    let (a, w, m, f) = (app_handle.clone(), event_window.clone(), was_minimized.clone(), follow_up.clone());
                    std::thread::spawn(move || {
                        std::thread::sleep(Duration::from_millis(100));
                        f.store(false, Ordering::SeqCst);
                        sync_webview_visibility(&a, &w, &m);
                    });
                });
                // safety net: if the UI never reports ready, still show the window
                let a = app.handle().clone();
                std::thread::spawn(move || {
                    std::thread::sleep(Duration::from_secs(10));
                    show_window(a);
                });
            }
            updater::cleanup();
            let st = app.state::<AppState>();
            updater::check(app.package_info().version.to_string(), st.updater.clone(), notifier(app.handle()));
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            search_projects,
            search_categories,
            show_window,
            project_info,
            prefetch_project,
            project_members,
            project_version_rows,
            project_versions,
            game_versions,
            loader_list,
            loader_versions,
            loader_support,
            list_instances,
            create_instance,
            update_instance,
            set_instance_icon,
            instance_icon,
            instance_icons,
            total_ram,
            reinstall_instance,
            delete_instance,
            duplicate_instance,
            play,
            stop,
            running_instances,
            instance_logs,
            instance_content,
            open_instance_folder,
            install_content,
            open_url,
            downloads,
            clear_finished_downloads,
            curseforge_available,
            install_modpack,
            install_content_version,
            check_updates,
            import_modpack,
            account_state,
            login_start,
            login_webview,
            set_win_glass,
            login_cancel,
            sign_out,
            skins_list,
            skin_texture,
            skin_upsert,
            skin_delete,
            skin_select,
            skin_import,
            skin_mark_imported,
            skin_profile,
            skin_apply,
            scan_storage,
            delete_paths,
            test_java,
            migrate_data,
            migration_state,
            locations,
            open_path,
            pick_file,
            pick_folder,
            update_state,
            install_update,
            restart_app,
            app_version,
            instance_thumb,
            loader_preferred,
            path_exists,
            default_root,
            migration_target,
            content_toggle,
            content_delete,
            read_file_b64,
            instance_worlds,
            export_world,
            instance_info,
            content_meta,
            resolve_installed,
            add_content,
            pick_files,
            map_show,
            map_hide,
            get_settings,
            save_settings,
        ])
        .run(tauri::generate_context!())
        .expect("error while running EmeraldLauncher");
}
