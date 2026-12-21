//! Application actions: open (native process/packaged/protocol launch),
//! open as administrator, open file location.

use std::path::Path;
use std::sync::Arc;

use serde::Serialize;
use tauri::State;

use crate::database::repository::{self, AppRow};
use crate::database::Database;
use crate::system;

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ActionOutcome {
    pub ok: bool,
    pub message: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AppActionInfo {
    pub can_launch: bool,
    pub can_reveal: bool,
    pub can_copy_executable_path: bool,
    pub can_show_properties: bool,
}

fn fail(message: impl Into<String>) -> ActionOutcome {
    ActionOutcome {
        ok: false,
        message: Some(message.into()),
    }
}

fn ok() -> ActionOutcome {
    ActionOutcome {
        ok: true,
        message: None,
    }
}

/// A real file location for an application. Packaged apps and protocol
/// handlers have no meaningful filesystem target and return `None`.
fn app_location(app: &AppRow) -> Option<String> {
    if let Some(shortcut) = app
        .shortcut_path
        .clone()
        .filter(|path| Path::new(path).exists())
    {
        return Some(shortcut);
    }
    let launchable_target = matches!(app.launch_kind.as_str(), "executable" | "shortcut" | "");
    if launchable_target && Path::new(&app.target_path).exists() {
        return Some(app.target_path.clone());
    }
    if launchable_target
        && app.launch_kind == "executable"
        && !app.install_location.is_empty()
        && Path::new(&app.install_location).exists()
    {
        return Some(app.install_location.clone());
    }
    None
}

fn app_executable_path(app: &AppRow) -> Option<String> {
    if !matches!(app.launch_kind.as_str(), "executable" | "shortcut" | "") {
        return None;
    }
    let path = Path::new(&app.target_path);
    if !path.is_file() {
        return None;
    }
    let extension = path
        .extension()
        .map(|ext| ext.to_string_lossy().to_lowercase())
        .unwrap_or_default();
    if extension == "exe" || extension == "com" {
        Some(app.target_path.clone())
    } else {
        None
    }
}

/// Pure availability helper, also used by tests.
pub(crate) fn action_info_for(app: &AppRow) -> AppActionInfo {
    let location = app_location(app);
    AppActionInfo {
        can_launch: true,
        can_reveal: location.is_some(),
        can_copy_executable_path: app_executable_path(app).is_some(),
        can_show_properties: location.is_some(),
    }
}

pub(crate) fn action_info_for_id(conn: &rusqlite::Connection, app_id: i64) -> Option<AppActionInfo> {
    repository::app_by_id(conn, app_id).map(|app| action_info_for(&app))
}

#[tauri::command]
pub fn app_actions(
    app_id: i64,
    db: State<'_, Arc<Database>>,
) -> Result<AppActionInfo, String> {
    let conn = db.reader();
    action_info_for_id(&conn, app_id)
        .ok_or_else(|| "That application is no longer in the catalog.".to_string())
}

#[tauri::command]
pub async fn copy_app_executable_path(
    app_id: i64,
    db: State<'_, Arc<Database>>,
) -> Result<ActionOutcome, String> {
    let db = db.inner().clone();
    let result = tauri::async_runtime::spawn_blocking(move || {
        let executable = {
            let conn = db.reader();
            repository::app_by_id(&conn, app_id).and_then(|app| app_executable_path(&app))
        };
        let Some(executable) = executable else {
            return Err("This application has no executable path to copy.".to_string());
        };
        system::copy_text_to_clipboard(&executable).map_err(|e| e.to_string())
    })
    .await;
    Ok(match result {
        Ok(Ok(())) => ok(),
        Ok(Err(message)) => fail(message),
        Err(error) => fail(format!("The action could not run: {error}")),
    })
}

#[tauri::command]
pub async fn show_app_properties(
    app_id: i64,
    db: State<'_, Arc<Database>>,
) -> Result<ActionOutcome, String> {
    let db = db.inner().clone();
    let result = tauri::async_runtime::spawn_blocking(move || {
        let location = {
            let conn = db.reader();
            repository::app_by_id(&conn, app_id).and_then(|app| app_location(&app))
        };
        let Some(location) = location else {
            return Err("This application has no file location to show properties for.".to_string());
        };
        system::show_properties(&location).map_err(|e| e.to_string())
    })
    .await;
    Ok(match result {
        Ok(Ok(())) => ok(),
        Ok(Err(message)) => fail(message),
        Err(error) => fail(format!("The action could not run: {error}")),
    })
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
    let Some(location) = app_location(&app) else {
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
