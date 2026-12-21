//! Extension manager commands: registry, install/remove, permissions,
//! configuration, search and command execution.

use std::path::PathBuf;
use std::sync::Arc;

use tauri::{AppHandle, State};

use crate::database::Database;
use crate::extensions::{
    self, ConfigUpdate, ExtensionConfigView, ExtensionInfo, ExtensionInstallOutcome,
    ExtensionsState, ExtensionCommandOutcome,
};
use crate::websearch::WebResult;

#[tauri::command]
pub fn extensions_list(
    db: State<'_, Arc<Database>>,
    state: State<'_, Arc<ExtensionsState>>,
) -> Vec<ExtensionInfo> {
    state.list(&db)
}

#[tauri::command]
pub fn extensions_set_enabled(
    db: State<'_, Arc<Database>>,
    state: State<'_, Arc<ExtensionsState>>,
    id: String,
    enabled: bool,
) -> Result<Vec<ExtensionInfo>, String> {
    state.set_enabled(&db, &id, enabled)
}

#[tauri::command]
pub fn extensions_reload(
    db: State<'_, Arc<Database>>,
    state: State<'_, Arc<ExtensionsState>>,
) -> Vec<ExtensionInfo> {
    state.reload(&db)
}

#[tauri::command]
pub fn extensions_open_folder(
    app: AppHandle,
    state: State<'_, Arc<ExtensionsState>>,
) -> Result<(), String> {
    let root = state.root();
    std::fs::create_dir_all(root)
        .map_err(|error| format!("Could not create the extensions folder: {error}"))?;
    let path = root.to_string_lossy().to_string();
    crate::system::shell_open(&path)?;
    let _ = app;
    Ok(())
}

#[tauri::command]
pub fn extensions_pick_zip() -> Option<String> {
    rfd::FileDialog::new()
        .set_title("Install extension from ZIP")
        .add_filter("Lumen extension archive", &["zip"])
        .pick_file()
        .map(|path| path.to_string_lossy().to_string())
}

#[tauri::command]
pub async fn extensions_install_zip(
    db: State<'_, Arc<Database>>,
    state: State<'_, Arc<ExtensionsState>>,
    path: String,
    confirm_replace: bool,
    accept_new_permissions: bool,
) -> Result<ExtensionInstallOutcome, String> {
    let db = db.inner().clone();
    let state = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        state.install_from_zip(&db, &PathBuf::from(path), confirm_replace, accept_new_permissions)
    })
    .await
    .map_err(|error| format!("Extension installation failed: {error}"))?
}

#[tauri::command]
pub async fn extensions_install_folder(
    db: State<'_, Arc<Database>>,
    state: State<'_, Arc<ExtensionsState>>,
    path: String,
    confirm_replace: bool,
    accept_new_permissions: bool,
) -> Result<ExtensionInstallOutcome, String> {
    let db = db.inner().clone();
    let state = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        state.install_from_folder(
            &db,
            &PathBuf::from(path),
            confirm_replace,
            accept_new_permissions,
        )
    })
    .await
    .map_err(|error| format!("Extension installation failed: {error}"))?
}

#[tauri::command]
pub fn extensions_remove(
    db: State<'_, Arc<Database>>,
    state: State<'_, Arc<ExtensionsState>>,
    id: String,
    confirmed: bool,
) -> Result<Vec<ExtensionInfo>, String> {
    state.remove(&db, &id, confirmed)
}

#[tauri::command]
pub fn extensions_approve_permissions(
    db: State<'_, Arc<Database>>,
    state: State<'_, Arc<ExtensionsState>>,
    id: String,
) -> Result<Vec<ExtensionInfo>, String> {
    state.approve_permissions(&db, &id)
}

#[tauri::command]
pub fn extensions_get_config(
    db: State<'_, Arc<Database>>,
    state: State<'_, Arc<ExtensionsState>>,
    id: String,
) -> Result<ExtensionConfigView, String> {
    extensions::get_config(&db, &state, &id)
}

#[tauri::command]
pub fn extensions_update_config(
    db: State<'_, Arc<Database>>,
    state: State<'_, Arc<ExtensionsState>>,
    id: String,
    update: ConfigUpdate,
) -> Result<ExtensionConfigView, String> {
    extensions::update_config(&db, &state, &id, update)
}

#[tauri::command]
pub async fn extensions_search(
    db: State<'_, Arc<Database>>,
    state: State<'_, Arc<ExtensionsState>>,
    query: String,
    lang: Option<String>,
) -> Result<Vec<WebResult>, String> {
    let db = db.inner().clone();
    let state = state.inner().clone();
    let language = lang.unwrap_or_else(|| "en".into());
    tauri::async_runtime::spawn_blocking(move || {
        extensions::search(&db, &state, &query, &language)
    })
    .await
    .map_err(|error| format!("Extension search failed: {error}"))
}

#[tauri::command]
pub async fn extension_command_execute(
    db: State<'_, Arc<Database>>,
    state: State<'_, Arc<ExtensionsState>>,
    id: String,
    lang: Option<String>,
    query: Option<String>,
) -> Result<ExtensionCommandOutcome, String> {
    let db = db.inner().clone();
    let state = state.inner().clone();
    let language = lang.unwrap_or_else(|| "en".into());
    tauri::async_runtime::spawn_blocking(move || {
        extensions::execute_command(&db, &state, &id, &language, query.as_deref())
    })
    .await
    .map_err(|error| format!("Extension command failed: {error}"))?
}
