//! Clipboard History commands.

use std::sync::Arc;

use base64::Engine;
use serde::Serialize;
use tauri::State;

use crate::clipboard::{self, ClipboardEntry, ClipboardSettings, ClipboardShared};
use crate::database::Database;

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ClipboardCopyOutcome {
    pub ok: bool,
    /// "text", "image" or "files" when the copy succeeded.
    pub kind: Option<String>,
    pub message: Option<String>,
}

#[tauri::command]
pub fn clipboard_get_settings(db: State<'_, Arc<Database>>) -> ClipboardSettings {
    let conn = db.reader();
    clipboard::load_settings(&conn)
}

#[tauri::command]
pub fn clipboard_update_settings(
    settings: ClipboardSettings,
    db: State<'_, Arc<Database>>,
    shared: State<'_, Arc<ClipboardShared>>,
) -> Result<ClipboardSettings, String> {
    let saved = {
        let conn = db.writer();
        let saved = clipboard::save_settings(&conn, &settings)?;
        let _ = clipboard::purge_with_retention(&conn, saved.retention_days);
        saved
    };
    shared.apply(&saved);
    Ok(saved)
}

#[tauri::command]
pub fn clipboard_history_list(
    query: Option<String>,
    db: State<'_, Arc<Database>>,
) -> Vec<ClipboardEntry> {
    let conn = db.reader();
    clipboard::list_entries(&conn, query.as_deref())
}

#[tauri::command]
pub fn clipboard_entry_image(id: i64, db: State<'_, Arc<Database>>) -> Option<String> {
    let conn = db.reader();
    let png = clipboard::get_entry_image(&conn, id)?;
    let encoded = base64::engine::general_purpose::STANDARD.encode(png);
    Some(format!("data:image/png;base64,{encoded}"))
}

#[tauri::command]
pub fn clipboard_entry_copy(id: i64, db: State<'_, Arc<Database>>) -> ClipboardCopyOutcome {
    let conn = db.writer();
    match clipboard::copy_entry_back(&conn, id) {
        Ok(kind) => ClipboardCopyOutcome {
            ok: true,
            kind: Some(kind),
            message: None,
        },
        Err(message) => ClipboardCopyOutcome {
            ok: false,
            kind: None,
            message: Some(message),
        },
    }
}

#[tauri::command]
pub fn clipboard_entry_set_pinned(
    id: i64,
    pinned: bool,
    db: State<'_, Arc<Database>>,
) -> Result<(), String> {
    let conn = db.writer();
    if clipboard::set_pinned(&conn, id, pinned)? {
        Ok(())
    } else {
        Err("This clipboard entry no longer exists.".into())
    }
}

#[tauri::command]
pub fn clipboard_entry_delete(id: i64, db: State<'_, Arc<Database>>) -> Result<(), String> {
    let conn = db.writer();
    if clipboard::delete_entry(&conn, id)? {
        Ok(())
    } else {
        Err("This clipboard entry no longer exists.".into())
    }
}

#[tauri::command]
pub fn clipboard_history_clear(db: State<'_, Arc<Database>>) -> Result<(), String> {
    let conn = db.writer();
    clipboard::clear_all(&conn)
}
