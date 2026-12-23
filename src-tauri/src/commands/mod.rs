//! Tauri commands exposed to the React frontend.

pub mod applications;
pub mod clipboard;
pub mod extensions;
pub mod files;
pub mod indexing;
pub mod quicklook;
pub mod search;
pub mod settings;
pub mod smart;
pub mod syscmd;
pub mod updater;
pub mod websearch;

use std::path::Path;
use std::sync::Arc;

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, WebviewWindow};

use crate::database::Database;
use crate::indexing::IndexManager;
use crate::{hotkeys, system, window};

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Bootstrap {
    pub window_visible: bool,
    pub hotkey: hotkeys::HotkeyStatus,
    pub index_status: crate::indexing::IndexStatus,
    pub welcome_pending: bool,
}

#[derive(Debug, Deserialize)]
pub struct OpenRequest {
    pub label: String,
    pub target: String,
}

#[derive(Debug, Serialize)]
pub struct OpenOutcome {
    pub opened: bool,
    pub message: Option<String>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TextCopyOutcome {
    pub ok: bool,
    pub message: Option<String>,
}

/// Copy plain text (for example a calculator or conversion result) to the
/// Windows clipboard.
#[tauri::command]
pub fn copy_text(text: String) -> TextCopyOutcome {
    if text.len() > 2 * 1024 * 1024 {
        return TextCopyOutcome {
            ok: false,
            message: Some("The text is too large to copy.".into()),
        };
    }
    match system::copy_text_to_clipboard(&text) {
        Ok(()) => TextCopyOutcome {
            ok: true,
            message: None,
        },
        Err(message) => TextCopyOutcome {
            ok: false,
            message: Some(message),
        },
    }
}

/// Called by the frontend once its listeners are installed. This closes the
/// startup race between the webview loading and the first shortcut press.
#[tauri::command]
pub fn frontend_ready(
    window: WebviewWindow,
    app: AppHandle,
    manager: tauri::State<'_, Arc<IndexManager>>,
    db: tauri::State<'_, Arc<Database>>,
) -> Bootstrap {
    let welcome_pending = {
        let conn = db.reader();
        !crate::preferences::load_general(&conn).welcome_completed
    };
    Bootstrap {
        window_visible: window.is_visible().unwrap_or(false),
        hotkey: hotkeys::status(&app),
        index_status: manager.status(),
        welcome_pending,
    }
}

/// Fit the native window to the React panel's current height.
#[tauri::command]
pub fn resize_window(app: AppHandle, height: f64) -> Result<(), String> {
    if !height.is_finite() {
        return Ok(());
    }
    window::resize_to_content(&app, height)
}

/// Hide Lumen after its closing animation completes.
#[tauri::command]
pub fn hide_window(app: AppHandle) {
    window::hide(&app);
}

/// Open a web result (or a legacy demo target) using the Windows shell.
#[tauri::command]
pub fn open_result(request: OpenRequest) -> OpenOutcome {
    let expanded = expand_target(&request.target);

    if is_file_system_path(&request.target) && !Path::new(&expanded).exists() {
        return OpenOutcome {
            opened: false,
            message: Some(format!(
                "“{}” is not on this PC anymore.",
                request.label
            )),
        };
    }

    match system::shell_open(&expanded) {
        Ok(()) => OpenOutcome {
            opened: true,
            message: None,
        },
        Err(_) => OpenOutcome {
            opened: false,
            message: Some(format!("Could not open “{}”.", request.label)),
        },
    }
}

fn expand_target(target: &str) -> String {
    if target.starts_with("{home}") {
        let home = std::env::var("USERPROFILE").unwrap_or_default();
        target.replacen("{home}", &home, 1)
    } else {
        target.to_string()
    }
}

fn is_file_system_path(target: &str) -> bool {
    let lower = target.to_ascii_lowercase();
    if lower.starts_with("http://") || lower.starts_with("https://") {
        return false;
    }
    target.starts_with("{home}") || target.contains('\\') || target.contains('/')
}

#[allow(dead_code)]
pub fn _db_state_marker(_: &tauri::State<'_, Arc<Database>>) {}
