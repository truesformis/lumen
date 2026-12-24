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

/// Only plain http/https URLs can be opened through `open_result`. The
/// command must never become a generic ShellExecute bridge for files,
/// scripts or custom protocol handlers if the webview is compromised.
fn safe_external_url(target: &str) -> Option<&str> {
    let trimmed = target.trim();
    if trimmed.is_empty() || trimmed.len() > 4096 {
        return None;
    }
    if trimmed.chars().any(|c| {
        c.is_control()
            || c.is_whitespace()
            || matches!(c, '"' | '\\' | '<' | '>' | '^' | '|' | '`')
    }) {
        return None;
    }
    let lower = trimmed.to_ascii_lowercase();
    let rest = if lower.starts_with("https://") {
        &trimmed[8..]
    } else if lower.starts_with("http://") {
        &trimmed[7..]
    } else {
        return None;
    };
    let authority = rest.split(['/', '?', '#']).next().unwrap_or("");
    if authority.is_empty() || authority.len() > 300 || authority.contains('@') {
        return None;
    }
    let (host, port) = match authority.split_once(':') {
        Some((host, port)) => (host, Some(port)),
        None => (authority, None),
    };
    if let Some(port) = port {
        if port.is_empty() || port.len() > 5 || !port.chars().all(|c| c.is_ascii_digit()) {
            return None;
        }
    }
    let host = host.to_ascii_lowercase();
    if host.len() > 253
        || !host.contains('.')
        || host.starts_with('.')
        || host.ends_with('.')
        || host.contains("..")
    {
        return None;
    }
    let labels_ok = host.split('.').all(|label| {
        !label.is_empty()
            && label.len() <= 63
            && !label.starts_with('-')
            && !label.ends_with('-')
            && label
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '-')
    });
    if !labels_ok {
        return None;
    }
    Some(trimmed)
}

/// Open an external web result in the default browser.
#[tauri::command]
pub fn open_result(request: OpenRequest) -> OpenOutcome {
    let Some(url) = safe_external_url(&request.target) else {
        return OpenOutcome {
            opened: false,
            message: Some(format!("“{}” is not a valid web link.", request.label)),
        };
    };
    match system::shell_open(url) {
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

#[allow(dead_code)]
pub fn _db_state_marker(_: &tauri::State<'_, Arc<Database>>) {}

#[cfg(test)]
mod tests {
    use super::safe_external_url;

    #[test]
    fn open_result_accepts_only_plain_web_links() {
        assert_eq!(
            safe_external_url("https://en.wikipedia.org/wiki/Test"),
            Some("https://en.wikipedia.org/wiki/Test")
        );
        assert_eq!(
            safe_external_url("  HTTP://example.com/a?b=1#c  "),
            Some("HTTP://example.com/a?b=1#c")
        );
        assert_eq!(
            safe_external_url("https://example.com:8443/path"),
            Some("https://example.com:8443/path")
        );
        for blocked in [
            "file:///C:/Windows/System32/calc.exe",
            "ms-settings:network-wifi",
            "C:\\Windows\\System32\\calc.exe",
            "{home}\\Documents",
            "https://user@example.com/",
            "https://example.com/\" & calc",
            "https://example.com\\@evil.example",
            "javascript:alert(1)",
            "https://localhost/",
            "https://",
            "https://example..com/",
            "https://example.com:abc/",
        ] {
            assert!(safe_external_url(blocked).is_none(), "should block: {blocked}");
        }
    }
}