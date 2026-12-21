//! File and folder actions. Every command validates the item through the
//! indexed roots in `fileops`, runs filesystem work on a blocking worker, and
//! returns a typed outcome for the interface.

use std::path::Path;
use std::sync::Arc;

use serde::Serialize;
use tauri::State;

use crate::database::repository;
use crate::database::Database;
use crate::fileops::{self, OpOutcome};
use crate::indexing::IndexManager;
use crate::system;

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FileActionOutcome {
    pub ok: bool,
    pub message: Option<String>,
    pub info: Option<String>,
    pub new_path: Option<String>,
    pub new_paths: Vec<String>,
}

impl FileActionOutcome {
    fn success(outcome: OpOutcome) -> Self {
        Self {
            ok: true,
            message: None,
            info: (!outcome.info.is_empty()).then_some(outcome.info),
            new_path: outcome.new_path,
            new_paths: outcome.paths,
        }
    }

    fn plain() -> Self {
        Self::success(OpOutcome {
            info: String::new(),
            new_path: None,
            paths: Vec::new(),
        })
    }

    fn failure(message: impl Into<String>) -> Self {
        Self {
            ok: false,
            message: Some(message.into()),
            info: None,
            new_path: None,
            new_paths: Vec::new(),
        }
    }
}

async fn run_task<T, F>(task: F) -> Result<T, String>
where
    T: Send + 'static,
    F: FnOnce() -> Result<T, String> + Send + 'static,
{
    match tauri::async_runtime::spawn_blocking(task).await {
        Ok(result) => result,
        Err(error) => Err(format!("The file action could not run: {error}")),
    }
}

async fn run_outcome<F>(task: F) -> Result<FileActionOutcome, String>
where
    F: FnOnce() -> Result<OpOutcome, String> + Send + 'static,
{
    Ok(match run_task(task).await {
        Ok(outcome) => FileActionOutcome::success(outcome),
        Err(message) => FileActionOutcome::failure(message),
    })
}

async fn run_plain<F>(task: F) -> Result<FileActionOutcome, String>
where
    F: FnOnce() -> Result<(), String> + Send + 'static,
{
    Ok(match run_task(task).await {
        Ok(()) => FileActionOutcome::plain(),
        Err(message) => FileActionOutcome::failure(message),
    })
}

#[tauri::command]
pub async fn open_file(path: String, db: State<'_, Arc<Database>>) -> Result<FileActionOutcome, String> {
    let db = db.inner().clone();
    let result = run_task(move || {
        let item = fileops::resolve_indexed_item(&db, &path)?;
        system::shell_open(&item.stored_path)
            .map_err(|e| format!("Could not open this item. {e}"))?;
        let label = Path::new(&item.stored_path)
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_else(|| item.stored_path.clone());
        let kind = if item.is_dir { "folder" } else { "file" };
        let conn = db.writer();
        let _ = repository::record_usage(
            &conn,
            &format!("file:{}", item.stored_path.to_lowercase()),
            kind,
            &label,
            &item.stored_path,
        );
        Ok(())
    })
    .await;
    Ok(match result {
        Ok(()) => FileActionOutcome::plain(),
        Err(message) => FileActionOutcome::failure(message),
    })
}

#[tauri::command]
pub async fn open_file_location(path: String, db: State<'_, Arc<Database>>) -> Result<FileActionOutcome, String> {
    let db = db.inner().clone();
    run_plain(move || fileops::reveal_item(&db, &path)).await
}

#[tauri::command]
pub async fn open_containing_folder(
    path: String,
    db: State<'_, Arc<Database>>,
) -> Result<FileActionOutcome, String> {
    let db = db.inner().clone();
    run_plain(move || fileops::open_containing_folder(&db, &path)).await
}

#[tauri::command]
pub async fn copy_path(path: String, db: State<'_, Arc<Database>>) -> Result<FileActionOutcome, String> {
    let db = db.inner().clone();
    run_plain(move || fileops::copy_path_text(&db, &path)).await
}

#[tauri::command]
pub async fn copy_filename(path: String, db: State<'_, Arc<Database>>) -> Result<FileActionOutcome, String> {
    let db = db.inner().clone();
    run_plain(move || fileops::copy_filename_text(&db, &path)).await
}

#[tauri::command]
pub async fn copy_file(
    path: String,
    cut: bool,
    db: State<'_, Arc<Database>>,
) -> Result<FileActionOutcome, String> {
    let db = db.inner().clone();
    run_outcome(move || fileops::copy_clipboard(&db, &path, cut)).await
}

#[tauri::command]
pub async fn paste_files(
    selected_path: String,
    db: State<'_, Arc<Database>>,
    manager: State<'_, Arc<IndexManager>>,
) -> Result<FileActionOutcome, String> {
    let db = db.inner().clone();
    let manager = manager.inner().clone();
    run_outcome(move || fileops::paste_items(&db, Some(manager.as_ref()), &selected_path)).await
}

#[tauri::command]
pub async fn rename_file(
    path: String,
    new_name: String,
    db: State<'_, Arc<Database>>,
    manager: State<'_, Arc<IndexManager>>,
) -> Result<FileActionOutcome, String> {
    let db = db.inner().clone();
    let manager = manager.inner().clone();
    run_outcome(move || {
        fileops::rename_indexed(&db, Some(manager.as_ref()), &path, &new_name)
    })
    .await
}

#[tauri::command]
pub async fn delete_file(
    path: String,
    permanent: bool,
    confirmed: bool,
    db: State<'_, Arc<Database>>,
    manager: State<'_, Arc<IndexManager>>,
) -> Result<FileActionOutcome, String> {
    let db = db.inner().clone();
    let manager = manager.inner().clone();
    run_outcome(move || {
        fileops::delete_indexed(&db, Some(manager.as_ref()), &path, permanent, confirmed)
    })
    .await
}

#[tauri::command]
pub async fn open_terminal(path: String, db: State<'_, Arc<Database>>) -> Result<FileActionOutcome, String> {
    let db = db.inner().clone();
    run_plain(move || fileops::open_terminal_for_item(&db, &path)).await
}

#[tauri::command]
pub async fn show_properties(path: String, db: State<'_, Arc<Database>>) -> Result<FileActionOutcome, String> {
    let db = db.inner().clone();
    run_plain(move || fileops::show_properties_for_item(&db, &path)).await
}

#[tauri::command]
pub async fn open_with(path: String, db: State<'_, Arc<Database>>) -> Result<FileActionOutcome, String> {
    let db = db.inner().clone();
    run_plain(move || fileops::open_with_for_item(&db, &path)).await
}

#[tauri::command]
pub async fn duplicate_file(
    path: String,
    db: State<'_, Arc<Database>>,
    manager: State<'_, Arc<IndexManager>>,
) -> Result<FileActionOutcome, String> {
    let db = db.inner().clone();
    let manager = manager.inner().clone();
    run_outcome(move || fileops::duplicate_item(&db, Some(manager.as_ref()), &path)).await
}

#[tauri::command]
pub async fn create_shortcut(
    path: String,
    db: State<'_, Arc<Database>>,
    manager: State<'_, Arc<IndexManager>>,
) -> Result<FileActionOutcome, String> {
    let db = db.inner().clone();
    let manager = manager.inner().clone();
    run_outcome(move || fileops::create_shortcut_item(&db, Some(manager.as_ref()), &path)).await
}

#[tauri::command]
pub async fn compress_to_zip(
    path: String,
    db: State<'_, Arc<Database>>,
    manager: State<'_, Arc<IndexManager>>,
) -> Result<FileActionOutcome, String> {
    let db = db.inner().clone();
    let manager = manager.inner().clone();
    run_outcome(move || fileops::compress_to_zip(&db, Some(manager.as_ref()), &path)).await
}

#[tauri::command]
pub async fn extract_zip(
    path: String,
    db: State<'_, Arc<Database>>,
    manager: State<'_, Arc<IndexManager>>,
) -> Result<FileActionOutcome, String> {
    let db = db.inner().clone();
    let manager = manager.inner().clone();
    run_outcome(move || fileops::extract_zip_file(&db, Some(manager.as_ref()), &path)).await
}

#[tauri::command]
pub fn clipboard_has_files() -> bool {
    fileops::clipboard_has_files()
}
