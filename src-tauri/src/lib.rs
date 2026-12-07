//! Tauri shell. Every command is a thin wrapper over `lightlauncher-core`; blocking work runs on
//! Tauri's async runtime threads (`async` commands + `spawn_blocking`) so the UI never freezes.
//! Long jobs (downloads, launch) run on core threads and report through the `progress` event.
use lightlauncher_core::{content, launch, loader, modrinth, mojang, runtime, settings, store, Notify};
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tauri::{AppHandle, Emitter, State};

/// Shared state, same three maps the egui app kept in `App`.
struct AppState {
    downloads: mojang::Downloads,
    logs: launch::Logs,
    running: launch::Running,
    manifest: Mutex<Option<Vec<mojang::VersionEntry>>>,
}

/// Runs a blocking core call off the UI thread and flattens the join error into the `String` errors the core uses.
async fn blocking<T: Send + 'static>(f: impl FnOnce() -> Result<T, String> + Send + 'static) -> Result<T, String> {
    tauri::async_runtime::spawn_blocking(f).await.map_err(|e| e.to_string())?
}

/// Core -> UI callback: emits `progress`, at most one event per 100 ms (the last call in a burst is never lost).
fn notifier(app: &AppHandle) -> Notify {
    let app = app.clone();
    let pending = Arc::new(AtomicBool::new(false));
    Notify::new(move || {
        if pending.swap(true, Ordering::SeqCst) {
            return;
        }
        let (app, pending) = (app.clone(), pending.clone());
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(100));
            pending.store(false, Ordering::SeqCst);
            let _ = app.emit("progress", ());
        });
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
async fn search_projects(q: String, ptype: String, mc: Option<String>, loaders: Vec<String>) -> Result<Vec<modrinth::Hit>, String> {
    blocking(move || {
        let l: Vec<&str> = loaders.iter().map(String::as_str).collect();
        modrinth::search(&q, &ptype, mc.as_deref(), &l)
    })
    .await
}

#[tauri::command]
async fn project_info(id: String) -> Result<modrinth::Info, String> {
    blocking(move || modrinth::project(&id)).await
}

#[tauri::command]
async fn project_versions(project: String, mc: Option<String>, loaders: Vec<String>) -> Result<Vec<modrinth::Version>, String> {
    blocking(move || {
        let l: Vec<&str> = loaders.iter().map(String::as_str).collect();
        modrinth::versions(&project, mc.as_deref(), &l)
    })
    .await
}

// ---------- Minecraft versions / loaders ----------

#[tauri::command]
async fn game_versions(state: State<'_, AppState>) -> Result<Vec<mojang::VersionEntry>, String> {
    ensure_manifest(state.inner()).await
}

#[tauri::command]
fn loader_list() -> Vec<(String, String)> {
    loader::LOADERS.iter().map(|(id, label)| (id.to_string(), label.to_string())).collect()
}

#[tauri::command]
async fn loader_versions(loader: String, mc: String) -> Result<Vec<String>, String> {
    blocking(move || loader::versions(&loader, &mc)).await
}

// ---------- Instances ----------

#[tauri::command]
fn list_instances() -> Vec<store::Instance> {
    store::load()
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
        extra: Default::default(),
    };
    let _ = std::fs::create_dir_all(store::instance_dir(&inst.id).join("mods"));
    let mut all = store::load();
    all.push(inst.clone());
    store::save(&all);
    install_instance(&app, state.inner(), inst.clone(), entry);
    Ok(inst)
}

/// Client jar download + loader install; mirrors `App::install_instance` of the egui app.
fn install_instance(app: &AppHandle, state: &AppState, inst: store::Instance, entry: mojang::VersionEntry) {
    let ctx = notifier(app);
    if inst.loader == "vanilla" {
        launch::push_log(&state.logs, &inst.id, format!("Downloading client jar {}…", inst.version));
        mojang::start_client_download(entry, state.downloads.clone(), ctx);
        return;
    }
    // Marked as busy so Play cannot start a second install.
    state.running.lock().unwrap().insert(inst.id.clone(), None);
    let (dls, logs, running) = (state.downloads.clone(), state.logs.clone(), state.running.clone());
    std::thread::spawn(move || {
        let log = |m: String| {
            launch::push_log(&logs, &inst.id, m);
            ctx.request_repaint();
        };
        let res = runtime::major_for(&entry)
            .and_then(|m| runtime::ensure(&inst.java, m, &dls, &ctx, &log))
            .and_then(|java| loader::ensure(&inst.loader, &entry, &inst.loader_version, &java, &dls, &ctx, &log));
        if let Err(e) = res {
            log(format!("ERROR: {e}"));
        }
        running.lock().unwrap().remove(&inst.id);
        ctx.request_repaint();
    });
}

#[tauri::command]
fn update_instance(inst: store::Instance) -> Result<(), String> {
    let mut all = store::load();
    let slot = all.iter_mut().find(|i| i.id == inst.id).ok_or("Instance not found")?;
    *slot = inst;
    store::save(&all);
    Ok(())
}

#[tauri::command]
fn delete_instance(state: State<'_, AppState>, id: String) -> Result<(), String> {
    if state.running.lock().unwrap().contains_key(&id) {
        return Err("Stop the instance before deleting it".into());
    }
    let _ = std::fs::remove_dir_all(store::instance_dir(&id));
    let mut all = store::load();
    all.retain(|i| i.id != id);
    store::save(&all);
    state.logs.lock().unwrap().remove(&id);
    Ok(())
}

#[tauri::command]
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
    if state.running.lock().unwrap().contains_key(&id) {
        return Ok(());
    }
    let st = state.inner();
    let entry = find_entry(st, &inst.version).await?;
    launch::push_log(&st.logs, &id, format!("Preparing {}…", inst.version));
    launch::launch(inst, entry, st.downloads.clone(), notifier(&app), st.logs.clone(), st.running.clone());
    Ok(())
}

#[tauri::command]
fn stop(state: State<'_, AppState>, id: String) {
    launch::stop(&state.running, &id);
}

/// Ids that are busy (installing or running) and whether the game process exists yet.
#[tauri::command]
fn running_instances(state: State<'_, AppState>) -> HashMap<String, bool> {
    state.running.lock().unwrap().iter().map(|(k, v)| (k.clone(), v.is_some())).collect()
}

#[tauri::command]
fn instance_logs(state: State<'_, AppState>, id: String) -> Vec<String> {
    state.logs.lock().unwrap().get(&id).cloned().unwrap_or_default()
}

#[tauri::command]
fn instance_content(id: String, folder: String) -> Result<Vec<String>, String> {
    match folder.as_str() {
        "mods" | "resourcepacks" | "shaderpacks" | "datapacks" => Ok(store::content(&id, &folder)),
        "saves" => Ok(store::worlds(&id)),
        _ => Err(format!("Unknown folder {folder}")),
    }
}

#[tauri::command]
fn open_instance_folder(id: String) {
    store::open_folder(&store::instance_dir(&id));
}

/// Installs a Modrinth project (mod, resource pack, shader) into an instance, with dependencies.
#[tauri::command]
fn install_content(app: AppHandle, state: State<'_, AppState>, id: String, project: String, title: String, ptype: String) -> Result<(), String> {
    let inst = store::load().into_iter().find(|i| i.id == id).ok_or("Instance not found")?;
    launch::push_log(&state.logs, &id, format!("Installing {title}…"));
    content::install(inst, project, title, ptype, state.downloads.clone(), notifier(&app), state.logs.clone());
    Ok(())
}

/// Opens an http(s) link in the system browser (description links must never navigate the app webview).
#[tauri::command]
fn open_url(url: String) -> Result<(), String> {
    if !(url.starts_with("https://") || url.starts_with("http://")) {
        return Err("Only http(s) links can be opened".into());
    }
    store::open_url(&url);
    Ok(())
}

// ---------- Downloads ----------

#[tauri::command]
fn downloads(state: State<'_, AppState>) -> Vec<mojang::Download> {
    state.downloads.lock().unwrap().clone()
}

#[tauri::command]
fn clear_finished_downloads(state: State<'_, AppState>) {
    state.downloads.lock().unwrap().retain(|d| d.status == mojang::Status::Running);
}

// ---------- Settings ----------

#[tauri::command]
fn get_settings() -> settings::Settings {
    settings::load()
}

#[tauri::command]
fn save_settings(s: settings::Settings) {
    settings::save(&s);
}

pub fn run() {
    tauri::Builder::default()
        .manage(AppState {
            downloads: Arc::new(Mutex::new(Vec::new())),
            logs: Arc::new(Mutex::new(HashMap::new())),
            running: Arc::new(Mutex::new(HashMap::new())),
            manifest: Mutex::new(None),
        })
        .invoke_handler(tauri::generate_handler![
            search_projects,
            project_info,
            project_versions,
            game_versions,
            loader_list,
            loader_versions,
            list_instances,
            create_instance,
            update_instance,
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
            get_settings,
            save_settings,
        ])
        .run(tauri::generate_context!())
        .expect("error while running LightLauncher");
}
