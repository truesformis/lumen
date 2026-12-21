//! Search command: real local applications, files and folders.

use std::sync::Arc;

use tauri::State;

use crate::database::Database;
use crate::search::duplicates::{self, DuplicateScanResult};
use crate::search::engine;
use crate::search::SearchResultItem;

#[tauri::command]
pub fn search_local(query: String, db: State<'_, Arc<Database>>) -> Vec<SearchResultItem> {
    engine::search(&db, &query)
}

/// Run the duplicate finder on a blocking worker. Uses cached SHA-256 hashes
/// when the file has not changed; never deletes anything.
#[tauri::command]
pub async fn duplicates_scan(
    db: State<'_, Arc<Database>>,
    max_file_bytes: Option<i64>,
) -> Result<DuplicateScanResult, String> {
    let db = db.inner().clone();
    tauri::async_runtime::spawn_blocking(move || duplicates::scan_with_prefs(&db, max_file_bytes))
        .await
        .map_err(|e| format!("duplicate scan failed: {e}"))?
}
