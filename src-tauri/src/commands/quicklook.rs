//! Quick Look preview command. Preview generation is blocking work, so it runs
//! on Tauri's blocking pool and never on the UI thread.

use std::sync::Arc;

use tauri::State;

use crate::database::Database;
use crate::quicklook::{self, QuickLookError, QuickLookPreview, QuickLookService};

#[tauri::command]
pub async fn quicklook_preview(
    path: String,
    db: State<'_, Arc<Database>>,
    service: State<'_, Arc<QuickLookService>>,
) -> Result<QuickLookPreview, QuickLookError> {
    let db = db.inner().clone();
    let service = service.inner().clone();
    let token = service.begin_request();
    tauri::async_runtime::spawn_blocking(move || {
        quicklook::preview_for_path(&db, &service, &path, token)
    })
    .await
    .map_err(|_| QuickLookError::new("internal", "The preview could not be prepared."))?
}
