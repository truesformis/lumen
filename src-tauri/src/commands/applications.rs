//! Application actions: open (native process/packaged/protocol launch),
//! open as administrator, open file location.

use std::path::Path;
use std::sync::Arc;

use serde::Serialize;
use tauri::State;

use crate::database::repository;
use crate::database::Database;
use crate::system;

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ActionOutcome {
    pub ok: bool,
    pub message: Option<String>,
}

fn fail(message: impl Into<String>) -> ActionOutcome {
    ActionOutcome {
        ok: false,
        message: Some(message.into()),
    }
}

/// Launch the selected application off the main thread. The command returns
/// only after the launch attempt, so the UI gets a useful error when a target
/// is missing or activation fails, while typing and results stay responsive.
#[tauri::command]
pub async fn open_app(
    app_id: i64,
    as_admin: bool,
    db: State<'_, Arc<Database>>,
) -> Result<ActionOutcome, String> {
    let db = db.inner().clone();
    let app = {
        let conn = db.reader();
        repository::app_by_id(&conn, app_id)
    };
    let Some(app) = app else {
        return Ok(fail("That application is no longer in the catalog."));
    };
    if as_admin && !app.can_elevate {
        return Ok(fail("This application cannot be elevated safely."));
    }

    let launch_app = app.clone();
    let launch_result = tauri::async_runtime::spawn_blocking(move || {
        system::launch_application(
            &launch_app.launch_kind,
            &launch_app.target_path,
            &launch_app.arguments,
            launch_app.working_dir.as_deref(),
            as_admin,
        )
    })
    .await
    .map_err(|e| format!("launch task failed: {e}"))?;

    match launch_result {
        Ok(()) => {
            let conn = db.writer();
            let _ = repository::record_usage(
                &conn,
                &format!("app:{}", app.app_key),
                "application",
                &app.name,
                &app.target_path,
            );
            Ok(ActionOutcome {
                ok: true,
                message: None,
            })
        }
        Err(error) => Ok(fail(format!(
            "Could not open “{}”. {}",
            app.name,
            error.trim()
        ))),
    }
}

#[tauri::command]
pub fn open_app_location(app_id: i64, db: State<'_, Arc<Database>>) -> ActionOutcome {
    let app = {
        let conn = db.reader();
        repository::app_by_id(&conn, app_id)
    };
    let Some(app) = app else {
        return fail("That application is no longer in the catalog.");
    };
    let location = app
        .shortcut_path
        .clone()
        .filter(|p| Path::new(p).exists())
        .or_else(|| {
            if Path::new(&app.target_path).exists() {
                Some(app.target_path.clone())
            } else {
                None
            }
        })
        .or_else(|| {
            if !app.install_location.is_empty() && Path::new(&app.install_location).exists() {
                Some(app.install_location.clone())
            } else {
                None
            }
        });
    let Some(location) = location else {
        return fail("This application has no file location on disk.");
    };
    match system::reveal_in_explorer(&location) {
        Ok(()) => ActionOutcome {
            ok: true,
            message: None,
        },
        Err(_) => fail("Could not open the file location."),
    }
}
