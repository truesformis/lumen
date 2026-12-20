//! Application actions: open, open as administrator, open file location.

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

#[tauri::command]
pub fn open_app(
    app_id: i64,
    as_admin: bool,
    db: State<'_, Arc<Database>>,
) -> ActionOutcome {
    let app = {
        let conn = db.reader();
        repository::app_by_id(&conn, app_id)
    };
    let Some(app) = app else {
        return fail("That application is no longer in the catalog.");
    };
    if as_admin && !app.can_elevate {
        return fail("This application cannot be elevated safely.");
    }

    let result = if as_admin {
        system::open_executable(&app.target_path, &app.arguments, app.working_dir.as_deref(), true)
    } else if let Some(shortcut) = app
        .shortcut_path
        .as_deref()
        .filter(|p| std::path::Path::new(p).is_file())
    {
        system::open_shortcut(shortcut, app.working_dir.as_deref())
    } else if app.target_path.to_lowercase().ends_with(".exe")
        || app.target_path.to_lowercase().ends_with(".com")
        || app.target_path.to_lowercase().ends_with(".bat")
        || app.target_path.to_lowercase().ends_with(".cmd")
    {
        system::open_executable(&app.target_path, &app.arguments, app.working_dir.as_deref(), false)
    } else {
        system::shell_open(&app.target_path)
    };

    match result {
        Ok(()) => {
            let conn = db.writer();
            let _ = repository::record_usage(
                &conn,
                &format!("app:{}", app.app_key),
                "application",
                &app.name,
                &app.target_path,
            );
            ActionOutcome {
                ok: true,
                message: None,
            }
        }
        Err(_) => fail(format!("Could not open “{}”.", app.name)),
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
        .filter(|p| std::path::Path::new(p).exists())
        .unwrap_or(app.target_path.clone());
    if !std::path::Path::new(&location).exists() {
        return fail("This application has no file location on disk.");
    }
    match system::reveal_in_explorer(&location) {
        Ok(()) => ActionOutcome {
            ok: true,
            message: None,
        },
        Err(_) => fail("Could not open the file location."),
    }
}
