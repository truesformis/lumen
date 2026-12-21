//! Integrated web-search settings and search commands.

use std::sync::Arc;

use tauri::State;

use crate::database::Database;
use crate::websearch::{self, WebSearchResponse, WebSettings, WebShared};

#[tauri::command]
pub fn web_get_settings(db: State<'_, Arc<Database>>) -> WebSettings {
    let conn = db.reader();
    websearch::load_settings(&conn)
}

#[tauri::command]
pub fn web_update_settings(
    enabled: bool,
    provider: String,
    language: String,
    db: State<'_, Arc<Database>>,
) -> Result<WebSettings, String> {
    let conn = db.writer();
    websearch::save_settings(&conn, enabled, &provider, &language)?;
    Ok(websearch::load_settings(&conn))
}

#[tauri::command]
pub fn web_set_api_key(
    api_key: String,
    db: State<'_, Arc<Database>>,
) -> Result<WebSettings, String> {
    let conn = db.writer();
    websearch::set_api_key(&conn, Some(&api_key))?;
    Ok(websearch::load_settings(&conn))
}

#[tauri::command]
pub fn web_clear_api_key(db: State<'_, Arc<Database>>) -> Result<WebSettings, String> {
    let conn = db.writer();
    websearch::set_api_key(&conn, None)?;
    Ok(websearch::load_settings(&conn))
}

#[tauri::command]
pub fn web_clear_cache(db: State<'_, Arc<Database>>) -> Result<WebSettings, String> {
    let conn = db.writer();
    websearch::clear_cache(&conn)?;
    Ok(websearch::load_settings(&conn))
}

#[tauri::command]
pub async fn web_search(
    query: String,
    db: State<'_, Arc<Database>>,
    shared: State<'_, Arc<WebShared>>,
) -> Result<WebSearchResponse, String> {
    let db = db.inner().clone();
    let shared = shared.inner().clone();
    tauri::async_runtime::spawn_blocking(move || websearch::search(&db, &shared, &query))
        .await
        .map_err(|error| format!("Web search failed: {error}"))
}
