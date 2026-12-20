//! Search command: real local applications, files and folders.

use std::sync::Arc;

use tauri::State;

use crate::database::Database;
use crate::search::engine;
use crate::search::SearchResultItem;

#[tauri::command]
pub fn search_local(query: String, db: State<'_, Arc<Database>>) -> Vec<SearchResultItem> {
    engine::search(&db, &query)
}
