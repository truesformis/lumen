//! Global shortcut handling.
//!
//! Shortcuts are registered through Tauri's global-shortcut plugin
//! (`RegisterHotKey` on Windows). The main shortcut toggles Lumen, an optional
//! shortcut opens Clipboard History and an optional second shortcut toggles
//! visibility. Registration is all-or-nothing: when a new shortcut conflicts
//! with another application, the previous shortcuts are restored and a clear
//! error is returned so the settings UI can explain the conflict.

use std::sync::Mutex;
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Manager};
use tauri_plugin_global_shortcut::{GlobalShortcutExt, Shortcut, ShortcutState};

use crate::window;

/// Default accelerator for opening and closing Lumen.
pub const DEFAULT_SHORTCUT: &str = "Alt+Space";

/// Minimum time between two toggle events. Protects against key auto-repeat.
const TOGGLE_DEBOUNCE: Duration = Duration::from_millis(220);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Role {
    Main,
    Clipboard,
    ToggleExtra,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct HotkeyConfig {
    pub shortcut: String,
    pub clipboard_shortcut: String,
    pub toggle_shortcut: String,
}

impl Default for HotkeyConfig {
    fn default() -> Self {
        Self {
            shortcut: DEFAULT_SHORTCUT.to_string(),
            clipboard_shortcut: String::new(),
            toggle_shortcut: String::new(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HotkeyStatus {
    pub registered: bool,
    pub shortcut: String,
    pub error: Option<String>,
    pub clipboard_registered: bool,
    pub clipboard_shortcut: String,
    pub clipboard_error: Option<String>,
    pub toggle_registered: bool,
    pub toggle_shortcut: String,
    pub toggle_error: Option<String>,
}

impl Default for HotkeyStatus {
    fn default() -> Self {
        Self {
            registered: false,
            shortcut: DEFAULT_SHORTCUT.to_string(),
            error: None,
            clipboard_registered: false,
            clipboard_shortcut: String::new(),
            clipboard_error: None,
            toggle_registered: false,
            toggle_shortcut: String::new(),
            toggle_error: None,
        }
    }
}

#[derive(Default)]
pub struct HotkeyState {
    active: Mutex<Vec<(Shortcut, Role)>>,
    status: Mutex<Option<HotkeyStatus>>,
    last_trigger: Mutex<Option<Instant>>,
}

fn trigger_toggle(app: &AppHandle, role: Role) {
    let state = app.state::<HotkeyState>();
    if role == Role::Clipboard {
        window::show_clipboard(app);
        return;
    }
    let mut last_trigger = state.last_trigger.lock().unwrap_or_else(|e| e.into_inner());
    let now = Instant::now();
    if let Some(previous) = *last_trigger {
        if now.duration_since(previous) < TOGGLE_DEBOUNCE {
            return;
        }
    }
    *last_trigger = Some(now);
    drop(last_trigger);
    window::toggle(app);
}

/// Build the global-shortcut plugin with Lumen's handler.
pub fn plugin() -> tauri::plugin::TauriPlugin<tauri::Wry> {
    tauri_plugin_global_shortcut::Builder::new()
        .with_handler(|app, shortcut, event| {
            if event.state() != ShortcutState::Pressed {
                return;
            }
            let role = {
                let state = app.state::<HotkeyState>();
                let active = state.active.lock().unwrap_or_else(|e| e.into_inner());
                active
                    .iter()
                    .find(|(registered, _)| registered == shortcut)
                    .map(|(_, role)| *role)
            };
            if let Some(role) = role {
                trigger_toggle(app, role);
            }
        })
        .build()
}

/// Tokens that belong to the Windows key. The Windows key is reserved for
/// system shortcuts (Win+L, Win+D, ...) and must not be captured globally.
fn windows_key_tokens() -> &'static [&'static str] {
    &["super", "win", "windows", "meta", "cmd", "command"]
}

fn is_modifier(token: &str) -> bool {
    matches!(
        token,
        "ctrl" | "control" | "alt" | "shift" | "super" | "win" | "windows" | "meta" | "cmd"
            | "command" | "commandorcontrol" | "cmdorctrl"
    )
}

fn reserved_reason(accelerator: &str) -> Option<String> {
    let tokens: Vec<String> = accelerator
        .split('+')
        .map(|part| part.trim().to_lowercase())
        .filter(|part| !part.is_empty())
        .collect();
    if tokens.is_empty() {
        return Some("Enter a shortcut.".into());
    }
    if tokens.iter().any(|t| windows_key_tokens().contains(&t.as_str())) {
        return Some(
            "Shortcuts that use the Windows key are reserved by Windows. Choose another combination."
                .into(),
        );
    }
    let has_all = |parts: &[&str]| parts.iter().all(|part| tokens.iter().any(|t| t == part));
    let reserved = has_all(&["alt", "tab"])
        || has_all(&["alt", "esc"])
        || has_all(&["alt", "f4"])
        || has_all(&["ctrl", "esc"])
        || has_all(&["ctrl", "shift", "esc"])
        || has_all(&["ctrl", "alt", "delete"])
        || has_all(&["ctrl", "alt", "del"]);
    if reserved {
        return Some("This shortcut is reserved by Windows. Choose another combination.".into());
    }
    let modifiers = tokens.iter().filter(|t| is_modifier(t)).count();
    let keys = tokens.iter().filter(|t| !is_modifier(t)).count();
    if keys == 0 || modifiers == 0 {
        return Some(
            "The shortcut needs at least one modifier key (Ctrl, Alt or Shift) and one other key."
                .into(),
        );
    }
    None
}

/// Parse and validate a user-supplied accelerator string.
pub fn validate_accelerator(accelerator: &str) -> Result<Shortcut, String> {
    let trimmed = accelerator.trim();
    if trimmed.is_empty() {
        return Err("Enter a shortcut.".into());
    }
    if trimmed.len() > 64 {
        return Err("The shortcut is too long.".into());
    }
    if let Some(reason) = reserved_reason(trimmed) {
        return Err(reason);
    }
    let parsed: Shortcut = trimmed
        .parse()
        .map_err(|_| format!("“{trimmed}” is not a valid shortcut."))?;
    Ok(parsed)
}

fn describe_register_error(accelerator: &str, error: &str) -> String {
    format!(
        "“{accelerator}” is already in use by another application or Windows and could not be registered ({error}). The previous shortcut is still active."
    )
}

fn unregister_all(app: &AppHandle) {
    let _ = app.global_shortcut().unregister_all();
    let state = app.state::<HotkeyState>();
    state
        .active
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .clear();
}

fn register_role(
    app: &AppHandle,
    shortcut: Shortcut,
    accelerator: &str,
    role: Role,
    entries: &mut Vec<(Shortcut, Role)>,
) -> Result<(), String> {
    app.global_shortcut()
        .register(shortcut)
        .map_err(|error| describe_register_error(accelerator, &error.to_string()))?;
    entries.push((shortcut, role));
    Ok(())
}

fn register_entries(app: &AppHandle, entries: &[(Shortcut, Role)]) {
    let state = app.state::<HotkeyState>();
    let mut active = state.active.lock().unwrap_or_else(|e| e.into_inner());
    active.clear();
    for (shortcut, role) in entries {
        if app.global_shortcut().register(*shortcut).is_ok() {
            active.push((*shortcut, *role));
        }
    }
}

fn store_status(app: &AppHandle, status: HotkeyStatus) {
    let state = app.state::<HotkeyState>();
    *state.status.lock().unwrap_or_else(|e| e.into_inner()) = Some(status);
}

/// Register the configured shortcuts. Old registrations are released first;
/// when any new registration fails, the previous shortcuts are restored and an
/// error is returned. Nothing is persisted here.
pub fn apply(app: &AppHandle, config: &HotkeyConfig) -> Result<HotkeyStatus, String> {
    let main = config.shortcut.trim();
    let clipboard = config.clipboard_shortcut.trim();
    let toggle = config.toggle_shortcut.trim();

    let main_shortcut = validate_accelerator(main)?;
    let clipboard_shortcut = if clipboard.is_empty() {
        None
    } else {
        Some(validate_accelerator(clipboard)?)
    };
    let toggle_shortcut = if toggle.is_empty() {
        None
    } else {
        Some(validate_accelerator(toggle)?)
    };

    // Reject duplicates before touching the OS registrations.
    let mut seen: Vec<Shortcut> = vec![main_shortcut];
    for (label, candidate) in [
        ("Clipboard History shortcut", clipboard_shortcut),
        ("second toggle shortcut", toggle_shortcut),
    ] {
        if let Some(shortcut) = candidate {
            if seen.contains(&shortcut) {
                return Err(format!(
                    "The {label} uses the same keys as another Lumen shortcut. Choose a different combination."
                ));
            }
            seen.push(shortcut);
        }
    }

    let state = app.state::<HotkeyState>();
    let previous: Vec<(Shortcut, Role)> = state
        .active
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .clone();

    unregister_all(app);

    let mut entries: Vec<(Shortcut, Role)> = Vec::new();
    let mut failure: Option<String> = None;

    if let Err(error) = register_role(app, main_shortcut, main, Role::Main, &mut entries) {
        failure = Some(error);
    }
    if failure.is_none() {
        if let Some(shortcut) = clipboard_shortcut {
            if let Err(error) =
                register_role(app, shortcut, clipboard, Role::Clipboard, &mut entries)
            {
                failure = Some(error.replace(
                    "The previous shortcut is still active.",
                    "The previous shortcuts are still active.",
                ));
            }
        }
    }
    if failure.is_none() {
        if let Some(shortcut) = toggle_shortcut {
            if let Err(error) =
                register_role(app, shortcut, toggle, Role::ToggleExtra, &mut entries)
            {
                failure = Some(error.replace(
                    "The previous shortcut is still active.",
                    "The previous shortcuts are still active.",
                ));
            }
        }
    }

    if let Some(error) = failure {
        unregister_all(app);
        register_entries(app, &previous);
        let mut status = status(app);
        status.error = Some(error.clone());
        store_status(app, status);
        return Err(error);
    }

    {
        let mut active = state.active.lock().unwrap_or_else(|e| e.into_inner());
        *active = entries;
    }

    let status = HotkeyStatus {
        registered: true,
        shortcut: main.to_string(),
        error: None,
        clipboard_registered: clipboard_shortcut.is_some(),
        clipboard_shortcut: clipboard.to_string(),
        clipboard_error: None,
        toggle_registered: toggle_shortcut.is_some(),
        toggle_shortcut: toggle.to_string(),
        toggle_error: None,
    };
    store_status(app, status.clone());
    Ok(status)
}

/// Record an error without changing the registered shortcuts.
pub fn set_error(app: &AppHandle, error: String) {
    let mut status = status(app);
    status.error = Some(error);
    store_status(app, status);
}

pub fn status(app: &AppHandle) -> HotkeyStatus {
    let state = app.state::<HotkeyState>();
    let current = state
        .status
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .clone();
    current.unwrap_or_default()
}

/// Show Lumen with Clipboard History open (used by the optional shortcut and
/// by the tray menu).
pub fn emit_open_clipboard(app: &AppHandle) {
    window::show_clipboard(app);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepts_common_shortcuts() {
        assert!(validate_accelerator("Alt+Space").is_ok());
        assert!(validate_accelerator("Ctrl+Shift+KeyK").is_ok());
        assert!(validate_accelerator("Ctrl+Alt+Space").is_ok());
        assert!(validate_accelerator("Ctrl+Shift+F5").is_ok());
        assert!(validate_accelerator("Alt+Digit1").is_ok());
    }

    #[test]
    fn rejects_reserved_shortcuts_and_bare_keys() {
        for bad in [
            "Super+L",
            "Win+D",
            "Alt+Tab",
            "Alt+F4",
            "Ctrl+Shift+Esc",
            "Ctrl+Alt+Delete",
            "Space",
            "K",
            "Alt",
            "",
            "Alt+NotAKey",
        ] {
            assert!(
                validate_accelerator(bad).is_err(),
                "{bad} should be rejected"
            );
        }
        assert!(validate_accelerator("Win+L")
            .unwrap_err()
            .contains("Windows key"));
    }

    #[test]
    fn default_config_uses_alt_space() {
        let config = HotkeyConfig::default();
        assert_eq!(config.shortcut, "Alt+Space");
        assert!(config.clipboard_shortcut.is_empty());
        assert!(config.toggle_shortcut.is_empty());
    }
}
