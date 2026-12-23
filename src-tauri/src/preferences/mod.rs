//! Application preferences stored in `app_settings`: general behaviour,
//! search tuning, Windows startup registration and validation helpers.

use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};
use rusqlite::Connection;

use crate::database::{settings, Database};
use crate::hotkeys::{self, HotkeyConfig, HotkeyStatus};
use crate::indexing::IndexManager;

pub const KEY_STARTUP: &str = "general.start_with_windows";
pub const KEY_START_MINIMIZED: &str = "general.start_minimized";
pub const KEY_SHORTCUT: &str = "general.shortcut";
pub const KEY_CLIPBOARD_SHORTCUT: &str = "general.clipboard_shortcut";
pub const KEY_TOGGLE_SHORTCUT: &str = "general.toggle_shortcut";
pub const KEY_THEME: &str = "general.theme";
pub const KEY_LANGUAGE: &str = "general.language";
pub const KEY_CLOSE_BEHAVIOR: &str = "general.close_behavior";
pub const KEY_RESET_QUERY: &str = "general.reset_query_on_open";
/// First-run welcome state. It lives under a prefix outside SETTINGS_PREFIXES
/// so Reset settings does not replay the onboarding screen.
pub const KEY_WELCOME_COMPLETED: &str = "onboarding.welcome_completed";

pub const KEY_RESULT_LIMIT: &str = "search.result_limit";
pub const KEY_EXCLUDED_TYPES: &str = "search.excluded_types";
pub const KEY_RANK_USAGE: &str = "search.ranking_usage";
pub const KEY_RANK_RECENCY: &str = "search.ranking_recency";
pub const KEY_RANK_FUZZY: &str = "search.ranking_fuzzy";
pub const KEY_DUPLICATE_EXCLUDES: &str = "search.duplicate_excludes";
pub const KEY_DUPLICATE_MAX_MB: &str = "search.duplicate_max_file_mb";
pub const DUPLICATE_MAX_MB_MIN: u32 = 1;
pub const DUPLICATE_MAX_MB_MAX: u32 = 1024;
pub const DUPLICATE_MAX_MB_DEFAULT: u32 = 1024;
const MAX_DUPLICATE_EXCLUDES: usize = 32;

pub const RESULT_LIMIT_MIN: u32 = 5;
pub const RESULT_LIMIT_MAX: u32 = 40;
pub const RESULT_LIMIT_DEFAULT: u32 = 10;
const MAX_EXCLUDED_TYPES: usize = 100;

const SETTINGS_PREFIXES: &[&str] = &[
    "general.%",
    "search.%",
    "clipboard.%",
    "currency.%",
    "web.%",
    "updates.%",
    "extensions.%",
];

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct GeneralSettings {
    pub start_with_windows: bool,
    /// True when the HKCU Run entry exists and points to a command.
    pub start_with_windows_registered: bool,
    pub start_minimized: bool,
    pub shortcut: String,
    pub clipboard_shortcut: String,
    pub toggle_shortcut: String,
    /// "system", "dark" or "light"
    pub theme: String,
    /// "en", "it" or "de"
    pub language: String,
    /// "hide" (stay in background) or "quit"
    pub close_behavior: String,
    pub reset_query_on_open: bool,
    /// True after the first-run welcome screen has been completed.
    #[serde(default)]
    pub welcome_completed: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct SearchSettings {
    pub result_limit: u32,
    pub excluded_types: Vec<String>,
    pub ranking_usage: bool,
    pub ranking_recency: bool,
    pub ranking_fuzzy: bool,
    /// Absolute folder prefixes skipped by the duplicate finder.
    pub duplicate_excludes: Vec<String>,
    /// Files larger than this many MiB are never hashed (1..=1024).
    pub duplicate_max_file_mb: u32,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SettingsOverview {
    pub general: GeneralSettings,
    pub search: SearchSettings,
    pub hotkey: HotkeyStatus,
}

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GeneralPatch {
    pub start_with_windows: Option<bool>,
    pub start_minimized: Option<bool>,
    pub shortcut: Option<String>,
    pub clipboard_shortcut: Option<String>,
    pub toggle_shortcut: Option<String>,
    pub theme: Option<String>,
    pub language: Option<String>,
    pub close_behavior: Option<String>,
    pub reset_query_on_open: Option<bool>,
    pub welcome_completed: Option<bool>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SearchPatch {
    pub result_limit: Option<u32>,
    pub excluded_types: Option<Vec<String>>,
    pub ranking_usage: Option<bool>,
    pub ranking_recency: Option<bool>,
    pub ranking_fuzzy: Option<bool>,
    pub duplicate_excludes: Option<Vec<String>>,
    pub duplicate_max_file_mb: Option<u32>,
}

// ---------------------------------------------------------------------------
// Validation
// ---------------------------------------------------------------------------

pub fn normalize_theme(value: &str) -> Result<String, String> {
    match value.trim().to_lowercase().as_str() {
        "system" | "dark" | "light" => Ok(value.trim().to_lowercase()),
        _ => Err("Unknown theme. Choose System, Dark or Light.".into()),
    }
}

pub fn normalize_language(value: &str) -> Result<String, String> {
    match value.trim().to_lowercase().as_str() {
        "en" | "it" | "de" => Ok(value.trim().to_lowercase()),
        _ => Err("Unknown interface language.".into()),
    }
}

pub fn normalize_close_behavior(value: &str) -> Result<String, String> {
    match value.trim().to_lowercase().as_str() {
        "hide" | "quit" => Ok(value.trim().to_lowercase()),
        _ => Err("Unknown close behavior.".into()),
    }
}

/// Clean a list of file extension filter entries ("log", ".tmp").
pub fn normalize_excluded_types(list: &[String]) -> Result<Vec<String>, String> {
    let mut out: BTreeSet<String> = BTreeSet::new();
    for raw in list {
        let cleaned = raw.trim().trim_start_matches('.').to_lowercase();
        if cleaned.is_empty() {
            continue;
        }
        if cleaned.len() > 16
            || !cleaned
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
        {
            return Err(format!(
                "“{raw}” is not a valid file type. Use letters and digits, for example log or tmp."
            ));
        }
        out.insert(cleaned);
        if out.len() > MAX_EXCLUDED_TYPES {
            return Err("Too many excluded file types.".into());
        }
    }
    Ok(out.into_iter().collect())
}

fn parse_excluded_types(raw: Option<String>) -> Vec<String> {
    raw.and_then(|text| serde_json::from_str::<Vec<String>>(&text).ok())
        .map(|list| normalize_excluded_types(&list).unwrap_or_default())
        .unwrap_or_default()
}

// ---------------------------------------------------------------------------
// Load / save
// ---------------------------------------------------------------------------

pub fn load_general(conn: &Connection) -> GeneralSettings {
    let shortcut = settings::get(conn, KEY_SHORTCUT)
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| hotkeys::DEFAULT_SHORTCUT.to_string());
    let clipboard_shortcut = settings::get(conn, KEY_CLIPBOARD_SHORTCUT)
        .map(|s| s.trim().to_string())
        .unwrap_or_default();
    let toggle_shortcut = settings::get(conn, KEY_TOGGLE_SHORTCUT)
        .map(|s| s.trim().to_string())
        .unwrap_or_default();
    let theme = settings::get(conn, KEY_THEME)
        .and_then(|v| normalize_theme(&v).ok())
        .unwrap_or_else(|| "system".to_string());
    let language = settings::get(conn, KEY_LANGUAGE)
        .and_then(|v| normalize_language(&v).ok())
        .unwrap_or_else(|| "en".to_string());
    let close_behavior = settings::get(conn, KEY_CLOSE_BEHAVIOR)
        .and_then(|v| normalize_close_behavior(&v).ok())
        .unwrap_or_else(|| "hide".to_string());
    GeneralSettings {
        start_with_windows: settings::get_bool(conn, KEY_STARTUP, false),
        start_with_windows_registered: startup_registered(),
        start_minimized: settings::get_bool(conn, KEY_START_MINIMIZED, true),
        shortcut,
        clipboard_shortcut,
        toggle_shortcut,
        theme,
        language,
        close_behavior,
        reset_query_on_open: settings::get_bool(conn, KEY_RESET_QUERY, true),
        welcome_completed: settings::get_bool(conn, KEY_WELCOME_COMPLETED, false),
    }
}

pub fn save_general(conn: &Connection, value: &GeneralSettings) -> Result<(), String> {
    settings::set_bool(conn, KEY_STARTUP, value.start_with_windows)?;
    settings::set_bool(conn, KEY_START_MINIMIZED, value.start_minimized)?;
    settings::set(conn, KEY_SHORTCUT, value.shortcut.trim())?;
    settings::set(conn, KEY_CLIPBOARD_SHORTCUT, value.clipboard_shortcut.trim())?;
    settings::set(conn, KEY_TOGGLE_SHORTCUT, value.toggle_shortcut.trim())?;
    settings::set(conn, KEY_THEME, &normalize_theme(&value.theme)?)?;
    settings::set(conn, KEY_LANGUAGE, &normalize_language(&value.language)?)?;
    settings::set(
        conn,
        KEY_CLOSE_BEHAVIOR,
        &normalize_close_behavior(&value.close_behavior)?,
    )?;
    settings::set_bool(conn, KEY_RESET_QUERY, value.reset_query_on_open)?;
    settings::set_bool(conn, KEY_WELCOME_COMPLETED, value.welcome_completed)?;
    Ok(())
}

pub fn load_search(conn: &Connection) -> SearchSettings {
    let limit = settings::get_i64(conn, KEY_RESULT_LIMIT, RESULT_LIMIT_DEFAULT as i64)
        .clamp(RESULT_LIMIT_MIN as i64, RESULT_LIMIT_MAX as i64) as u32;
    SearchSettings {
        result_limit: limit,
        excluded_types: parse_excluded_types(settings::get(conn, KEY_EXCLUDED_TYPES)),
        ranking_usage: settings::get_bool(conn, KEY_RANK_USAGE, true),
        ranking_recency: settings::get_bool(conn, KEY_RANK_RECENCY, true),
        ranking_fuzzy: settings::get_bool(conn, KEY_RANK_FUZZY, true),
        duplicate_excludes: parse_duplicate_excludes(settings::get(conn, KEY_DUPLICATE_EXCLUDES)),
        duplicate_max_file_mb: settings::get_i64(
            conn,
            KEY_DUPLICATE_MAX_MB,
            DUPLICATE_MAX_MB_DEFAULT as i64,
        )
        .clamp(DUPLICATE_MAX_MB_MIN as i64, DUPLICATE_MAX_MB_MAX as i64) as u32,
    }
}

pub fn normalize_duplicate_excludes(list: &[String]) -> Result<Vec<String>, String> {
    if list.len() > MAX_DUPLICATE_EXCLUDES {
        return Err("Too many duplicate-exclusion folders.".into());
    }
    let mut out: Vec<String> = Vec::new();
    for raw in list {
        let trimmed = raw.trim().trim_end_matches(['\\', '/']).to_string();
        if trimmed.len() < 3 || trimmed.len() > 500 || trimmed.contains(['\n', '\r', '\0']) {
            return Err("Enter a valid absolute folder path.".into());
        }
        if !out.iter().any(|p| p.eq_ignore_ascii_case(&trimmed)) {
            out.push(trimmed);
        }
    }
    out.sort_by(|a, b| a.to_lowercase().cmp(&b.to_lowercase()));
    Ok(out)
}

fn parse_duplicate_excludes(raw: Option<String>) -> Vec<String> {
    let Some(text) = raw else {
        return Vec::new();
    };
    serde_json::from_str::<Vec<String>>(&text)
        .ok()
        .and_then(|list| normalize_duplicate_excludes(&list).ok())
        .unwrap_or_default()
}

pub fn load_search_from_db(db: &Database) -> SearchSettings {
    let conn = db.reader();
    load_search(&conn)
}

pub fn save_search(conn: &Connection, value: &SearchSettings) -> Result<(), String> {
    if !(RESULT_LIMIT_MIN..=RESULT_LIMIT_MAX).contains(&value.result_limit) {
        return Err(format!(
            "The result limit must be between {RESULT_LIMIT_MIN} and {RESULT_LIMIT_MAX}."
        ));
    }
    let types = normalize_excluded_types(&value.excluded_types)?;
    settings::set_i64(conn, KEY_RESULT_LIMIT, value.result_limit as i64)?;
    settings::set(
        conn,
        KEY_EXCLUDED_TYPES,
        &serde_json::to_string(&types).map_err(|e| e.to_string())?,
    )?;
    settings::set_bool(conn, KEY_RANK_USAGE, value.ranking_usage)?;
    settings::set_bool(conn, KEY_RANK_RECENCY, value.ranking_recency)?;
    settings::set_bool(conn, KEY_RANK_FUZZY, value.ranking_fuzzy)?;
    if !(DUPLICATE_MAX_MB_MIN..=DUPLICATE_MAX_MB_MAX).contains(&value.duplicate_max_file_mb) {
        return Err(format!(
            "The duplicate size limit must be between {DUPLICATE_MAX_MB_MIN} and {DUPLICATE_MAX_MB_MAX} MiB."
        ));
    }
    let duplicate_excludes = normalize_duplicate_excludes(&value.duplicate_excludes)?;
    settings::set(
        conn,
        KEY_DUPLICATE_EXCLUDES,
        &serde_json::to_string(&duplicate_excludes).map_err(|e| e.to_string())?,
    )?;
    settings::set_i64(
        conn,
        KEY_DUPLICATE_MAX_MB,
        value.duplicate_max_file_mb as i64,
    )?;
    Ok(())
}

pub fn hotkey_config(conn: &Connection) -> HotkeyConfig {
    let general = load_general(conn);
    HotkeyConfig {
        shortcut: general.shortcut,
        clipboard_shortcut: general.clipboard_shortcut,
        toggle_shortcut: general.toggle_shortcut,
    }
}

/// True when closing the main window should exit the process.
pub fn quit_on_close(app: &tauri::AppHandle) -> bool {
    use tauri::Manager;
    let Some(db) = app.try_state::<std::sync::Arc<Database>>() else {
        return false;
    };
    let conn = db.reader();
    load_general(&conn).close_behavior == "quit"
}

/// Delete every application setting (keeps index, usage, clipboard entries and
/// cached rates) and reset the startup registration.
pub fn reset_all(conn: &Connection) -> Result<(), String> {
    {
        let tx = conn
            .unchecked_transaction()
            .map_err(|e| format!("Could not reset settings: {e}"))?;
        for prefix in SETTINGS_PREFIXES {
            tx.execute("DELETE FROM app_settings WHERE key LIKE ?1", [prefix])
                .map_err(|e| format!("Could not reset settings: {e}"))?;
        }
        tx.commit()
            .map_err(|e| format!("Could not reset settings: {e}"))?;
    }
    // Startup registration follows the default (off).
    let _ = set_startup_registry(false);
    Ok(())
}

pub fn reset_and_reapply(
    db: &Database,
    manager: &IndexManager,
) -> Result<(), String> {
    {
        let conn = db.writer();
        reset_all(&conn)?;
    }
    manager.reload_roots_cache();
    manager.exclusions_changed();
    Ok(())
}

// ---------------------------------------------------------------------------
// Windows startup (HKCU\Software\Microsoft\Windows\CurrentVersion\Run)
// ---------------------------------------------------------------------------

#[cfg(target_os = "windows")]
const RUN_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
const APP_VALUE_NAME: &str = "Lumen";

fn startup_command() -> Result<String, String> {
    let exe = std::env::current_exe()
        .map_err(|e| format!("The Lumen executable path is not available: {e}"))?;
    Ok(format!("\"{}\" --autostart", exe.display()))
}

#[cfg(target_os = "windows")]
pub fn startup_registered() -> bool {
    use winreg::enums::HKEY_CURRENT_USER;
    use winreg::RegKey;
    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    hkcu.open_subkey(RUN_KEY)
        .and_then(|key| key.get_value::<String, _>(APP_VALUE_NAME))
        .map(|value| !value.trim().is_empty())
        .unwrap_or(false)
}

#[cfg(not(target_os = "windows"))]
pub fn startup_registered() -> bool {
    false
}

/// Add or remove the current user's Run entry. Returns an error when Windows
/// rejects the change, so the saved preference never claims a false state.
#[cfg(target_os = "windows")]
pub fn set_startup_registry(enabled: bool) -> Result<(), String> {
    use winreg::enums::{HKEY_CURRENT_USER, KEY_QUERY_VALUE, KEY_SET_VALUE};
    use winreg::RegKey;

    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    let key = hkcu
        .open_subkey_with_flags(RUN_KEY, KEY_QUERY_VALUE | KEY_SET_VALUE)
        .map_err(|e| format!("Windows startup could not be changed: {e}"))?;
    if enabled {
        let command = startup_command()?;
        key.set_value(APP_VALUE_NAME, &command)
            .map_err(|e| format!("Windows startup could not be enabled: {e}"))?;
        if !startup_registered() {
            return Err("Windows did not keep the startup entry.".into());
        }
    } else {
        match key.delete_value(APP_VALUE_NAME) {
            Ok(()) => {}
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            Err(error) => {
                return Err(format!("Windows startup could not be disabled: {error}"));
            }
        }
        if startup_registered() {
            return Err("Windows did not remove the startup entry.".into());
        }
    }
    Ok(())
}

#[cfg(not(target_os = "windows"))]
pub fn set_startup_registry(_enabled: bool) -> Result<(), String> {
    Err("Starting with Windows is only available on Windows.".into())
}

/// True when the process was started by the Windows Run entry.
pub fn launched_by_autostart() -> bool {
    std::env::args().any(|arg| arg == "--autostart")
}

/// True when the main window should open on startup. The first-run welcome
/// opens once even when "Start minimized" is on; a background autostart task
/// never opens the window.
pub fn should_show_on_startup(general: &GeneralSettings, launched_by_autostart: bool) -> bool {
    !launched_by_autostart && (!general.welcome_completed || !general.start_minimized)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validates_enums_and_extension_filters() {
        assert_eq!(normalize_theme(" Dark ").unwrap(), "dark");
        assert!(normalize_theme("blue").is_err());
        assert_eq!(normalize_language("IT").unwrap(), "it");
        assert!(normalize_language("fr").is_err());
        assert_eq!(normalize_close_behavior("quit").unwrap(), "quit");
        assert!(normalize_close_behavior("explode").is_err());
        let list = normalize_excluded_types(&[
            " .LOG ".into(),
            "tmp".into(),
            "log".into(),
            String::new(),
        ])
        .unwrap();
        assert_eq!(list, vec!["log".to_string(), "tmp".to_string()]);
        assert!(normalize_excluded_types(&["bad/ext".into()]).is_err());
        assert!(normalize_excluded_types(&["../x".into()]).is_err());
    }

    #[test]
    fn result_limit_is_validated_and_stored() {
        let conn = Connection::open_in_memory().unwrap();
        crate::database::schema::init(&conn).unwrap();
        let defaults = load_search(&conn);
        assert_eq!(defaults.result_limit, RESULT_LIMIT_DEFAULT);
        assert!(defaults.ranking_usage && defaults.ranking_recency && defaults.ranking_fuzzy);

        let mut next = defaults.clone();
        next.result_limit = 25;
        next.excluded_types = vec!["tmp".into()];
        next.ranking_fuzzy = false;
        save_search(&conn, &next).unwrap();
        assert_eq!(load_search(&conn), next);

        next.result_limit = 1;
        assert!(save_search(&conn, &next).is_err());
        next.result_limit = 999;
        assert!(save_search(&conn, &next).is_err());
        let invalid = SearchSettings {
            result_limit: 10,
            excluded_types: vec!["no spaces".into()],
            ranking_usage: true,
            ranking_recency: true,
            ranking_fuzzy: true,
            duplicate_excludes: Vec::new(),
            duplicate_max_file_mb: 1024,
        };
        assert!(save_search(&conn, &invalid).is_err());
    }

    #[test]
    fn general_defaults_and_roundtrip() {
        let conn = Connection::open_in_memory().unwrap();
        crate::database::schema::init(&conn).unwrap();
        let defaults = load_general(&conn);
        assert_eq!(defaults.shortcut, hotkeys::DEFAULT_SHORTCUT);
        assert_eq!(defaults.theme, "system");
        assert_eq!(defaults.language, "en");
        assert_eq!(defaults.close_behavior, "hide");
        assert!(defaults.start_minimized);
        assert!(defaults.reset_query_on_open);
        assert!(defaults.clipboard_shortcut.is_empty());
        assert!(!defaults.welcome_completed);

        let mut next = defaults.clone();
        next.theme = "light".into();
        next.welcome_completed = true;
        next.language = "de".into();
        next.close_behavior = "quit".into();
        next.start_minimized = false;
        next.shortcut = "Ctrl+Shift+KeyK".into();
        next.clipboard_shortcut = "Ctrl+Alt+KeyC".into();
        next.toggle_shortcut = "Ctrl+Alt+Space".into();
        save_general(&conn, &next).unwrap();
        let loaded = load_general(&conn);
        assert_eq!(loaded.theme, "light");
        assert_eq!(loaded.language, "de");
        assert_eq!(loaded.close_behavior, "quit");
        assert!(!loaded.start_minimized);
        assert_eq!(loaded.shortcut, "Ctrl+Shift+KeyK");
        assert_eq!(loaded.clipboard_shortcut, "Ctrl+Alt+KeyC");
        assert_eq!(loaded.toggle_shortcut, "Ctrl+Alt+Space");
        assert!(loaded.welcome_completed);
    }

    #[test]
    fn first_run_welcome_controls_startup_visibility() {
        let conn = Connection::open_in_memory().unwrap();
        crate::database::schema::init(&conn).unwrap();
        let mut general = load_general(&conn);

        // First run: the welcome opens even when "Start minimized" is on.
        assert!(general.start_minimized);
        assert!(!general.welcome_completed);
        assert!(should_show_on_startup(&general, false));
        // A background autostart task never opens the window.
        assert!(!should_show_on_startup(&general, true));

        // After the welcome, a minimized launch stays hidden.
        general.welcome_completed = true;
        assert!(!should_show_on_startup(&general, false));
        general.start_minimized = false;
        assert!(should_show_on_startup(&general, false));
        assert!(!should_show_on_startup(&general, true));
    }
}
