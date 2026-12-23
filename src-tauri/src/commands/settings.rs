//! Application settings commands: general behaviour, search tuning, reset,
//! logs and exit.

use std::sync::Arc;

use tauri::{AppHandle, State};

use crate::database::Database;
use crate::hotkeys::{self, HotkeyConfig};
use crate::indexing::IndexManager;
use crate::preferences::{
    self, GeneralPatch, GeneralSettings, SearchPatch, SearchSettings, SettingsOverview,
};

fn overview(app: &AppHandle, db: &Database) -> SettingsOverview {
    let conn = db.reader();
    SettingsOverview {
        general: preferences::load_general(&conn),
        search: preferences::load_search(&conn),
        hotkey: hotkeys::status(app),
    }
}

#[tauri::command]
pub fn app_settings_get(app: AppHandle, db: State<'_, Arc<Database>>) -> SettingsOverview {
    overview(&app, &db)
}

/// Arm or disarm native capture of Alt+Space while the shortcut recorder is
/// listening (Chromium does not forward Alt+Space keydown to the page).
#[tauri::command]
pub fn shortcut_recorder_set(active: bool) {
    #[cfg(target_os = "windows")]
    crate::system::set_shortcut_recording(active);
    #[cfg(not(target_os = "windows"))]
    let _ = active;
}

#[tauri::command]
pub fn app_settings_update_general(
    app: AppHandle,
    db: State<'_, Arc<Database>>,
    patch: GeneralPatch,
) -> Result<SettingsOverview, String> {
    let db = db.inner().clone();
    let previous: GeneralSettings = {
        let conn = db.reader();
        preferences::load_general(&conn)
    };
    let mut next = previous.clone();

    if let Some(theme) = patch.theme {
        next.theme = preferences::normalize_theme(&theme)?;
    }
    if let Some(language) = patch.language {
        next.language = preferences::normalize_language(&language)?;
    }
    if let Some(close_behavior) = patch.close_behavior {
        next.close_behavior = preferences::normalize_close_behavior(&close_behavior)?;
    }
    if let Some(value) = patch.start_minimized {
        next.start_minimized = value;
    }
    if let Some(value) = patch.reset_query_on_open {
        next.reset_query_on_open = value;
    }
    if let Some(value) = patch.welcome_completed {
        next.welcome_completed = value;
    }

    let mut shortcut_changed = false;
    if let Some(shortcut) = patch.shortcut {
        let trimmed = shortcut.trim().to_string();
        hotkeys::validate_accelerator(&trimmed)?;
        if trimmed != next.shortcut {
            next.shortcut = trimmed;
            shortcut_changed = true;
        }
    }
    if let Some(shortcut) = patch.clipboard_shortcut {
        let trimmed = shortcut.trim().to_string();
        if !trimmed.is_empty() {
            hotkeys::validate_accelerator(&trimmed)?;
        }
        if trimmed != next.clipboard_shortcut {
            next.clipboard_shortcut = trimmed;
            shortcut_changed = true;
        }
    }
    if let Some(shortcut) = patch.toggle_shortcut {
        let trimmed = shortcut.trim().to_string();
        if !trimmed.is_empty() {
            hotkeys::validate_accelerator(&trimmed)?;
        }
        if trimmed != next.toggle_shortcut {
            next.toggle_shortcut = trimmed;
            shortcut_changed = true;
        }
    }

    // Duplicate combinations across roles are rejected before registering.
    if shortcut_changed {
        let mut seen = vec![next.shortcut.clone()];
        for (label, value) in [
            ("Clipboard History shortcut", &next.clipboard_shortcut),
            ("second toggle shortcut", &next.toggle_shortcut),
        ] {
            if !value.is_empty() {
                if seen.contains(value) {
                    return Err(format!(
                        "The {label} uses the same keys as another Lumen shortcut. Choose a different combination."
                    ));
                }
                seen.push(value.clone());
            }
        }
    }

    // Windows startup registration first: when Windows refuses, no preference
    // is saved and the switch stays off.
    if let Some(enabled) = patch.start_with_windows {
        if enabled != previous.start_with_windows || enabled != preferences::startup_registered() {
            preferences::set_startup_registry(enabled)?;
        }
        next.start_with_windows = enabled;
    }

    if shortcut_changed {
        let config = HotkeyConfig {
            shortcut: next.shortcut.clone(),
            clipboard_shortcut: next.clipboard_shortcut.clone(),
            toggle_shortcut: next.toggle_shortcut.clone(),
        };
        if let Err(error) = hotkeys::apply(&app, &config) {
            return Err(error);
        }
    }

    let saved = {
        let conn = db.writer();
        preferences::save_general(&conn, &next)
    };
    if let Err(error) = saved {
        if shortcut_changed {
            let old = HotkeyConfig {
                shortcut: previous.shortcut.clone(),
                clipboard_shortcut: previous.clipboard_shortcut.clone(),
                toggle_shortcut: previous.toggle_shortcut.clone(),
            };
            let _ = hotkeys::apply(&app, &old);
        }
        return Err(error);
    }

    if next.language != previous.language {
        crate::tray::refresh_language(&app, &next.language);
    }
    crate::elog!("lumen: general settings updated");
    Ok(overview(&app, &db))
}

#[tauri::command]
pub fn app_settings_update_search(
    app: AppHandle,
    db: State<'_, Arc<Database>>,
    manager: State<'_, Arc<IndexManager>>,
    patch: SearchPatch,
) -> Result<SettingsOverview, String> {
    let db = db.inner().clone();
    let current: SearchSettings = {
        let conn = db.reader();
        preferences::load_search(&conn)
    };
    let mut next = current.clone();
    if let Some(limit) = patch.result_limit {
        next.result_limit = limit;
    }
    if let Some(types) = patch.excluded_types {
        next.excluded_types = preferences::normalize_excluded_types(&types)?;
    }
    if let Some(value) = patch.ranking_usage {
        next.ranking_usage = value;
    }
    if let Some(value) = patch.ranking_recency {
        next.ranking_recency = value;
    }
    if let Some(value) = patch.ranking_fuzzy {
        next.ranking_fuzzy = value;
    }
    if let Some(value) = patch.duplicate_excludes {
        next.duplicate_excludes = preferences::normalize_duplicate_excludes(&value)?;
    }
    if let Some(value) = patch.duplicate_max_file_mb {
        next.duplicate_max_file_mb = value;
    }
    {
        let conn = db.writer();
        preferences::save_search(&conn, &next)?;
    }
    if next.excluded_types != current.excluded_types {
        // Reconcile roots so newly excluded file types disappear from the
        // index and removed exclusions return.
        manager.exclusions_changed();
    }
    crate::elog!("lumen: search settings updated");
    Ok(overview(&app, &db))
}

#[tauri::command]
pub fn app_settings_reset(
    app: AppHandle,
    db: State<'_, Arc<Database>>,
    manager: State<'_, Arc<IndexManager>>,
) -> Result<SettingsOverview, String> {
    let db = db.inner().clone();
    preferences::reset_and_reapply(&db, &manager)?;
    let defaults = HotkeyConfig::default();
    if let Err(error) = hotkeys::apply(&app, &defaults) {
        hotkeys::set_error(&app, error);
    }
    crate::tray::refresh_language(&app, "en");
    crate::elog!("lumen: settings reset to defaults");
    Ok(overview(&app, &db))
}

#[tauri::command]
pub fn app_open_logs() -> Result<(), String> {
    let log_path = crate::logging::path()
        .ok_or_else(|| "The log file is not available yet.".to_string())?;
    if let Some(dir) = log_path.parent() {
        crate::system::reveal_in_explorer(&dir.to_string_lossy())?;
    }
    Ok(())
}

#[tauri::command]
pub fn app_exit(app: AppHandle) {
    crate::exit_app(&app);
}

#[tauri::command]
pub fn app_version(app: AppHandle) -> String {
    crate::updater::current_version(&app)
}
