//! Tauri shell. Every command is a thin wrapper over `lightlauncher-core`; blocking work runs on
//! Tauri's async runtime threads (`async` commands + `spawn_blocking`) so the UI never freezes.
use lightlauncher_core::modrinth;

/// Runs a blocking core call off the UI thread and flattens the join error into the `String` errors the core uses.
async fn blocking<T: Send + 'static>(f: impl FnOnce() -> Result<T, String> + Send + 'static) -> Result<T, String> {
    tauri::async_runtime::spawn_blocking(f).await.map_err(|e| e.to_string())?
}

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

pub fn run() {
    tauri::Builder::default()
        .invoke_handler(tauri::generate_handler![search_projects, project_info, project_versions])
        .run(tauri::generate_context!())
        .expect("error while running LightLauncher");
}
