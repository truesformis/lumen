//! File and folder actions: open, containing folder, copy path/file, rename,
//! delete to Recycle Bin, with usage recording.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use serde::Serialize;
use tauri::State;

use crate::database::repository;
use crate::database::Database;
use crate::indexing::IndexManager;
use crate::system;

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FileActionOutcome {
    pub ok: bool,
    pub message: Option<String>,
    pub new_path: Option<String>,
}

fn ok() -> FileActionOutcome {
    FileActionOutcome {
        ok: true,
        message: None,
        new_path: None,
    }
}

fn fail(message: impl Into<String>) -> FileActionOutcome {
    FileActionOutcome {
        ok: false,
        message: Some(message.into()),
        new_path: None,
    }
}

fn existing_path(path: &str) -> Result<PathBuf, FileActionOutcome> {
    let p = PathBuf::from(path);
    if !p.exists() {
        return Err(fail("This item no longer exists on disk."));
    }
    Ok(p)
}

#[tauri::command]
pub fn open_file(path: String, db: State<'_, Arc<Database>>) -> FileActionOutcome {
    let p = match existing_path(&path) {
        Ok(p) => p,
        Err(outcome) => return outcome,
    };
    match system::shell_open(&path) {
        Ok(()) => {
            let label = p
                .file_name()
                .map(|n| n.to_string_lossy().to_string())
                .unwrap_or_else(|| path.clone());
            let kind = if p.is_dir() { "folder" } else { "file" };
            let conn = db.writer();
            let _ = repository::record_usage(
                &conn,
                &format!("file:{}", path.to_lowercase()),
                kind,
                &label,
                &path,
            );
            ok()
        }
        Err(_) => fail("Could not open this item."),
    }
}

#[tauri::command]
pub fn open_file_location(path: String) -> FileActionOutcome {
    if existing_path(&path).is_err() {
        return fail("This item no longer exists on disk.");
    }
    match system::reveal_in_explorer(&path) {
        Ok(()) => ok(),
        Err(_) => fail("Could not open the containing folder."),
    }
}

#[tauri::command]
pub fn copy_path(path: String) -> FileActionOutcome {
    match system::copy_text_to_clipboard(&path) {
        Ok(()) => ok(),
        Err(message) => fail(message),
    }
}

#[tauri::command]
pub fn copy_file(path: String) -> FileActionOutcome {
    if existing_path(&path).is_err() {
        return fail("This item no longer exists on disk.");
    }
    match system::copy_file_to_clipboard(&path) {
        Ok(()) => ok(),
        Err(message) => fail(message),
    }
}

#[tauri::command]
pub fn rename_file(
    path: String,
    new_name: String,
    db: State<'_, Arc<Database>>,
    manager: State<'_, Arc<IndexManager>>,
) -> FileActionOutcome {
    let p = match existing_path(&path) {
        Ok(p) => p,
        Err(outcome) => return outcome,
    };
    let name = new_name.trim();
    if name.is_empty() {
        return fail("The name cannot be empty.");
    }
    if name == "." || name == ".." || name.contains(['\\', '/', ':', '*', '?', '"', '<', '>', '|']) {
        return fail("That name contains characters Windows does not allow.");
    }
    let Some(parent) = p.parent() else {
        return fail("This item cannot be renamed.");
    };
    let new_path = parent.join(name);
    if new_path.as_os_str().len() == 0 {
        return fail("The name cannot be empty.");
    }
    if new_path.exists() && !new_path.to_string_lossy().eq_ignore_ascii_case(&path) {
        return fail("An item with that name already exists in this folder.");
    }
    if let Err(error) = std::fs::rename(&p, &new_path) {
        return fail(format!("Could not rename: {error}"));
    }
    let new_path_text = repository::strip_verbatim(&new_path.to_string_lossy());
    {
        let conn = db.writer();
        if let Err(error) = repository::rename_file_path(&conn, &path, &new_path_text) {
            // The filesystem rename succeeded; force an index refresh so the
            // index catches up even if the direct update failed.
            eprintln!("lumen: rename index update failed: {error}");
            drop(conn);
            manager.path_changed(p.clone());
            manager.path_changed(new_path.clone());
        }
    }
    FileActionOutcome {
        ok: true,
        message: None,
        new_path: Some(new_path_text),
    }
}

#[tauri::command]
pub fn delete_file(
    path: String,
    db: State<'_, Arc<Database>>,
    manager: State<'_, Arc<IndexManager>>,
) -> FileActionOutcome {
    if let Err(outcome) = existing_path(&path) {
        return outcome;
    }
    match system::recycle_path(&path) {
        Ok(()) => {
            {
                let conn = db.writer();
                let _ = repository::delete_file_prefix(&conn, &path);
                // Folders also carry usage entries under their own path.
                let _ = conn.execute(
                    "DELETE FROM usage WHERE item_key = ?1",
                    [format!("file:{}", path.to_lowercase())],
                );
            }
            manager.path_changed(Path::new(&path).to_path_buf());
            ok()
        }
        Err(error) => fail(format!("Could not delete: {error}")),
    }
}
