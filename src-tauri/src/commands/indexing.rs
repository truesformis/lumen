//! Indexing, folder configuration, exclusions and usage-history commands.

use std::sync::Arc;

use serde::Serialize;
use tauri::State;

use crate::database::repository::{self, RootRecord};
use crate::database::Database;
use crate::indexing::{IndexManager, IndexStatus};
use crate::system;

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SettingsSnapshot {
    pub roots: Vec<RootRecord>,
    pub exclusions: Vec<String>,
    pub status: IndexStatus,
}

fn snapshot(db: &Database, manager: &IndexManager) -> SettingsSnapshot {
    let conn = db.reader();
    SettingsSnapshot {
        roots: repository::list_roots(&conn),
        exclusions: repository::list_exclusions(&conn),
        status: manager.status(),
    }
}

#[tauri::command]
pub fn index_status(manager: State<'_, Arc<IndexManager>>) -> IndexStatus {
    manager.status()
}

#[tauri::command]
pub fn get_settings(
    db: State<'_, Arc<Database>>,
    manager: State<'_, Arc<IndexManager>>,
) -> SettingsSnapshot {
    snapshot(&db, &manager)
}

#[tauri::command]
pub async fn pick_folder(app: tauri::AppHandle) -> Option<String> {
    // The native folder picker takes focus away from Lumen. Keep the window
    // open while it is shown so click-outside-to-close does not hide Lumen.
    crate::window::begin_modal(&app);
    let picked = tauri::async_runtime::spawn_blocking(system::pick_folder_dialog)
        .await
        .ok()
        .flatten();
    crate::window::end_modal(&app);
    picked
}

#[tauri::command]
pub fn add_root(
    path: String,
    db: State<'_, Arc<Database>>,
    manager: State<'_, Arc<IndexManager>>,
) -> Result<SettingsSnapshot, String> {
    let id = {
        let conn = db.writer();
        repository::add_root(&conn, &path, None)?
    };
    manager.reload_roots_cache();
    manager.root_added(id);
    Ok(snapshot(&db, &manager))
}

#[tauri::command]
pub fn remove_root(
    root_id: i64,
    db: State<'_, Arc<Database>>,
    manager: State<'_, Arc<IndexManager>>,
) -> Result<SettingsSnapshot, String> {
    let path = {
        let conn = db.reader();
        repository::list_roots(&conn)
            .into_iter()
            .find(|r| r.id == root_id)
            .map(|r| r.path)
    };
    {
        let conn = db.writer();
        repository::remove_root(&conn, root_id)?;
    }
    if let Some(path) = path {
        manager.root_removed(root_id, path);
    }
    Ok(snapshot(&db, &manager))
}

#[tauri::command]
pub fn add_exclusion(
    pattern: String,
    db: State<'_, Arc<Database>>,
    manager: State<'_, Arc<IndexManager>>,
) -> Result<SettingsSnapshot, String> {
    {
        let conn = db.writer();
        repository::add_exclusion(&conn, &pattern)?;
    }
    manager.exclusions_changed();
    Ok(snapshot(&db, &manager))
}

#[tauri::command]
pub fn remove_exclusion(
    pattern: String,
    db: State<'_, Arc<Database>>,
    manager: State<'_, Arc<IndexManager>>,
) -> Result<SettingsSnapshot, String> {
    {
        let conn = db.writer();
        repository::remove_exclusion(&conn, &pattern)?;
    }
    manager.exclusions_changed();
    Ok(snapshot(&db, &manager))
}

#[tauri::command]
pub fn rebuild_index(
    db: State<'_, Arc<Database>>,
    manager: State<'_, Arc<IndexManager>>,
) -> Result<(), String> {
    {
        let conn = db.writer();
        conn.execute("DELETE FROM files", [])
            .map_err(|e| e.to_string())?;
        conn.execute(
            "UPDATE root_state SET indexed_count = 0, status = 'pending'",
            [],
        )
        .map_err(|e| e.to_string())?;
    }
    manager.reload_roots_cache();
    manager.exclusions_changed();
    manager.refresh_apps();
    Ok(())
}

#[tauri::command]
pub fn reindex_now(manager: State<'_, Arc<IndexManager>>) {
    manager.refresh_apps();
    manager.reindex_all();
}

#[tauri::command]
pub fn cancel_indexing(manager: State<'_, Arc<IndexManager>>) {
    manager.cancel();
}

#[tauri::command]
pub fn clear_usage_history(db: State<'_, Arc<Database>>) -> Result<(), String> {
    let conn = db.writer();
    repository::clear_usage(&conn)
}
