//! Extension registry, toggle, search and command commands.

use std::sync::Arc;

use tauri::{AppHandle, State};

use crate::database::Database;
use crate::extensions::{self, ExtensionInfo, ExtensionsState};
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
pub fn extension_command_execute(
    db: State<'_, Arc<Database>>,
    state: State<'_, Arc<ExtensionsState>>,
    id: String,
    lang: Option<String>,
) -> Result<String, String> {
    let language = lang.unwrap_or_else(|| "en".into());
    extensions::execute_command(&db, &state, &id, &language)
}
