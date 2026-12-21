//! Updater commands: status, check, download/install and postpone.

use std::sync::Arc;

use tauri::{AppHandle, State};

use crate::database::Database;
use crate::updater::{self, UpdateStatus};

#[tauri::command]
pub fn update_status(app: AppHandle, db: State<'_, Arc<Database>>) -> UpdateStatus {
    updater::status(&app, &db)
}

#[tauri::command]
pub async fn update_check(app: AppHandle, db: State<'_, Arc<Database>>) -> Result<UpdateStatus, String> {
    let db = db.inner().clone();
    Ok(updater::check(&app, &db, false).await)
}

#[tauri::command]
pub async fn update_download_and_install(
    app: AppHandle,
    db: State<'_, Arc<Database>>,
) -> Result<UpdateStatus, String> {
    let db = db.inner().clone();
    updater::download_and_install(&app, &db).await
}

#[tauri::command]
pub fn update_postpone(
    app: AppHandle,
    db: State<'_, Arc<Database>>,
    version: String,
) -> Result<UpdateStatus, String> {
    updater::postpone(&app, &db, &version)
}
