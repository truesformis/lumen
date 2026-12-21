//! Clipboard History: a local, privacy-aware clipboard monitor with SQLite
//! persistence. Text, images and file references are captured, deduplicated,
//! searchable and can be copied back to the Windows clipboard.

use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter};

use crate::database::{settings, Database};
use crate::system::{self, CapturedContent, ClipboardSnapshot};

pub const EVENT_CLIPBOARD_UPDATED: &str = "lumen://clipboard-updated";

const MAX_ENTRIES: i64 = 500;
const LIST_LIMIT: i64 = 300;
const MAX_TEXT_CHARS_IN_LIST: usize = 4000;
const MAX_PREVIEW_CHARS: usize = 240;
const POLL_INTERVAL: Duration = Duration::from_millis(350);
const SETTLE_DELAY: Duration = Duration::from_millis(90);
const PURGE_INTERVAL_SECS: i64 = 300;

const KEY_ENABLED: &str = "clipboard.enabled";
const KEY_RETENTION: &str = "clipboard.retention_days";
const KEY_EXCLUDED: &str = "clipboard.excluded_apps";

pub const MIN_RETENTION_DAYS: u32 = 1;
pub const MAX_RETENTION_DAYS: u32 = 3650;

/// Password managers excluded by default. Users can edit this list in Settings.
pub const DEFAULT_EXCLUDED_APPS: &[&str] = &[
    "keepass.exe",
    "keepassxc.exe",
    "keepassxc-proxy.exe",
    "1password.exe",
    "bitwarden.exe",
    "lastpass.exe",
    "dashlane.exe",
    "nordpass.exe",
    "keeper.exe",
    "enpass.exe",
    "roboform.exe",
    "protonpass.exe",
    "stickypassword.exe",
];

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ClipboardSettings {
    pub enabled: bool,
    pub retention_days: u32,
    pub excluded_apps: Vec<String>,
}

impl Default for ClipboardSettings {
    fn default() -> Self {
        Self {
            enabled: true,
            retention_days: 30,
            excluded_apps: DEFAULT_EXCLUDED_APPS.iter().map(|s| s.to_string()).collect(),
        }
    }
}

pub fn normalize_settings(settings: ClipboardSettings) -> ClipboardSettings {
    let retention_days = settings
        .retention_days
        .clamp(MIN_RETENTION_DAYS, MAX_RETENTION_DAYS);
    let mut excluded: Vec<String> = Vec::new();
    for app in settings.excluded_apps {
        let raw = app.trim().to_lowercase();
        if raw.is_empty() || raw.chars().count() > 120 {
            continue;
        }
        // Store every entry with the .exe suffix so "keepass" and
        // "KeePass.exe" are recognized as the same application.
        let value = if raw.ends_with(".exe") {
            raw
        } else {
            format!("{raw}.exe")
        };
        if !excluded.contains(&value) {
            excluded.push(value);
        }
        if excluded.len() >= 100 {
            break;
        }
    }
    ClipboardSettings {
        enabled: settings.enabled,
        retention_days,
        excluded_apps: excluded,
    }
}

pub fn load_settings(conn: &Connection) -> ClipboardSettings {
    let defaults = ClipboardSettings::default();
    let excluded = settings::get(conn, KEY_EXCLUDED)
        .and_then(|raw| serde_json::from_str::<Vec<String>>(&raw).ok())
        .unwrap_or(defaults.excluded_apps);
    let retention = settings::get(conn, KEY_RETENTION)
        .and_then(|raw| raw.parse::<u32>().ok())
        .unwrap_or(defaults.retention_days);
    normalize_settings(ClipboardSettings {
        enabled: settings::get_bool(conn, KEY_ENABLED, defaults.enabled),
        retention_days: retention,
        excluded_apps: excluded,
    })
}

pub fn save_settings(conn: &Connection, value: &ClipboardSettings) -> Result<ClipboardSettings, String> {
    let normalized = normalize_settings(value.clone());
    settings::set_bool(conn, KEY_ENABLED, normalized.enabled)?;
    settings::set(conn, KEY_RETENTION, &normalized.retention_days.to_string())?;
    let excluded_json = serde_json::to_string(&normalized.excluded_apps)
        .map_err(|e| format!("Could not save excluded applications: {e}"))?;
    settings::set(conn, KEY_EXCLUDED, &excluded_json)?;
    Ok(normalized)
}

/// Shared settings cache read by the monitor thread without database locks.
pub struct ClipboardShared {
    enabled: AtomicBool,
    retention_days: AtomicU32,
    excluded_apps: Mutex<Vec<String>>,
    stop: AtomicBool,
}

impl ClipboardShared {
    fn from_settings(settings: &ClipboardSettings) -> Self {
        Self {
            enabled: AtomicBool::new(settings.enabled),
            retention_days: AtomicU32::new(settings.retention_days),
            excluded_apps: Mutex::new(settings.excluded_apps.clone()),
            stop: AtomicBool::new(false),
        }
    }

    /// Ask the monitor thread to stop (used when Lumen exits from the tray).
    pub fn stop(&self) {
        self.stop.store(true, Ordering::SeqCst);
    }

    pub fn apply(&self, settings: &ClipboardSettings) {
        self.enabled.store(settings.enabled, Ordering::Relaxed);
        self.retention_days
            .store(settings.retention_days, Ordering::Relaxed);
        *self.excluded_apps.lock().unwrap_or_else(|e| e.into_inner()) =
            settings.excluded_apps.clone();
    }

    pub fn is_excluded(&self, app: &str) -> bool {
        let list = self.excluded_apps.lock().unwrap_or_else(|e| e.into_inner());
        is_app_excluded(app, &list)
    }
}

/// True when `app` (an executable name such as `KeePass.exe`) is in the
/// exclusion list. Names match with or without the `.exe` suffix.
pub fn is_app_excluded(app: &str, excluded: &[String]) -> bool {
    let app = app.trim().to_lowercase();
    if app.is_empty() {
        return false;
    }
    let app_stem = app.strip_suffix(".exe").unwrap_or(&app);
    excluded.iter().any(|entry| {
        let entry = entry.trim().to_lowercase();
        let entry_stem = entry.strip_suffix(".exe").unwrap_or(&entry).to_string();
        !entry.is_empty() && (entry == app || entry_stem == app_stem)
    })
}

fn unix_now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

fn fnv1a(parts: &[&[u8]]) -> String {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for part in parts {
        for byte in *part {
            hash ^= *byte as u64;
            hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
        }
    }
    format!("{hash:016x}")
}

fn collapse_preview(text: &str) -> String {
    let collapsed: String = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if collapsed.chars().count() <= MAX_PREVIEW_CHARS {
        return collapsed;
    }
    let mut cut: String = collapsed.chars().take(MAX_PREVIEW_CHARS).collect();
    cut.push('…');
    cut
}

fn file_name_of(path: &str) -> String {
    Path::new(path)
        .file_name()
        .map(|name| name.to_string_lossy().to_string())
        .unwrap_or_else(|| path.to_string())
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ClipboardEntry {
    pub id: i64,
    /// "text", "image" or "files"
    pub kind: String,
    pub preview: String,
    /// Text content for preview (bounded); the copy action uses the database.
    pub text: Option<String>,
    pub file_paths: Vec<String>,
    pub image_width: u32,
    pub image_height: u32,
    pub has_image: bool,
    pub byte_size: i64,
    pub source_app: String,
    pub pinned: bool,
    pub created_at: i64,
    pub updated_at: i64,
}

struct NewEntry {
    kind: &'static str,
    text: Option<String>,
    file_paths: Option<String>,
    image_png: Option<Vec<u8>>,
    image_width: u32,
    image_height: u32,
    preview: String,
    byte_size: i64,
    hash: String,
}

fn build_entry(snapshot: &ClipboardSnapshot) -> Option<NewEntry> {
    let content = snapshot.content.as_ref()?;
    match content {
        CapturedContent::Text(text) => {
            if text.trim().is_empty() {
                return None;
            }
            Some(NewEntry {
                kind: "text",
                text: Some(text.clone()),
                file_paths: None,
                image_png: None,
                image_width: 0,
                image_height: 0,
                preview: collapse_preview(text),
                byte_size: text.len() as i64,
                hash: fnv1a(&[b"text", text.as_bytes()]),
            })
        }
        CapturedContent::Files(paths) => {
            if paths.is_empty() {
                return None;
            }
            let json = serde_json::to_string(paths).ok()?;
            let names: Vec<String> = paths.iter().map(|p| file_name_of(p)).collect();
            let preview = collapse_preview(&names.join(", "));
            Some(NewEntry {
                kind: "files",
                text: None,
                file_paths: Some(json.clone()),
                image_png: None,
                image_width: 0,
                image_height: 0,
                preview,
                byte_size: json.len() as i64,
                hash: fnv1a(&[b"files", json.as_bytes()]),
            })
        }
        CapturedContent::Image {
            png,
            width,
            height,
        } => Some(NewEntry {
            kind: "image",
            text: None,
            file_paths: None,
            image_png: Some(png.clone()),
            image_width: *width,
            image_height: *height,
            preview: format!("Image {width} × {height}"),
            byte_size: png.len() as i64,
            hash: fnv1a(&[b"image", png.as_slice()]),
        }),
    }
}

/// Insert a captured entry, or move an identical existing entry to the top
/// instead of creating a duplicate. Returns true when the history changed.
pub fn insert_snapshot(
    conn: &Connection,
    snapshot: &ClipboardSnapshot,
    now: i64,
) -> Result<bool, String> {
    let Some(entry) = build_entry(snapshot) else {
        return Ok(false);
    };
    if !snapshot.source_app.is_empty() {
        // Remember the source only for newly captured content.
    }
    let existing: Option<i64> = conn
        .query_row(
            "SELECT id FROM clipboard_entries WHERE hash = ?1 LIMIT 1",
            params![entry.hash],
            |row| row.get(0),
        )
        .optional()
        .map_err(|e| e.to_string())?;
    if let Some(id) = existing {
        conn.execute(
            "UPDATE clipboard_entries
             SET created_at = ?1, updated_at = ?1,
                 source_app = CASE WHEN ?2 != '' THEN ?2 ELSE source_app END
             WHERE id = ?3",
            params![now, snapshot.source_app, id],
        )
        .map_err(|e| e.to_string())?;
        return Ok(true);
    }
    conn.execute(
        "INSERT INTO clipboard_entries
            (kind, text_content, file_paths, image_png, image_width, image_height,
             preview, byte_size, hash, source_app, pinned, created_at, updated_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, 0, ?11, ?11)",
        params![
            entry.kind,
            entry.text,
            entry.file_paths,
            entry.image_png,
            entry.image_width,
            entry.image_height,
            entry.preview,
            entry.byte_size,
            entry.hash,
            snapshot.source_app,
            now,
        ],
    )
    .map_err(|e| format!("Could not save the clipboard entry: {e}"))?;
    // Keep history bounded: drop the oldest non-pinned entries above the cap.
    conn.execute(
        "DELETE FROM clipboard_entries
         WHERE pinned = 0 AND id NOT IN (
             SELECT id FROM clipboard_entries WHERE pinned = 0
             ORDER BY created_at DESC, id DESC LIMIT ?1
         )",
        params![MAX_ENTRIES],
    )
    .map_err(|e| e.to_string())?;
    Ok(true)
}

/// Delete non-pinned entries older than the configured retention period.
pub fn purge_expired(conn: &Connection, retention_days: u32, now: i64) -> Result<usize, String> {
    let cutoff = now.saturating_sub(retention_days as i64 * 86_400);
    conn.execute(
        "DELETE FROM clipboard_entries WHERE pinned = 0 AND created_at < ?1",
        params![cutoff],
    )
    .map_err(|e| e.to_string())
}

/// Purge with the current time (used after a settings change).
pub fn purge_with_retention(conn: &Connection, retention_days: u32) -> Result<usize, String> {
    purge_expired(conn, retention_days, unix_now())
}

fn escape_like(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    for ch in value.chars() {
        match ch {
            '\\' | '%' | '_' => {
                out.push('\\');
                out.push(ch);
            }
            _ => out.push(ch),
        }
    }
    out
}

pub fn list_entries(conn: &Connection, filter: Option<&str>) -> Vec<ClipboardEntry> {
    let filter = filter.map(|f| f.trim().to_lowercase()).unwrap_or_default();
    let mut entries: Vec<ClipboardEntry> = Vec::new();
    let map_row = |row: &rusqlite::Row<'_>| -> rusqlite::Result<ClipboardEntry> {
        let text: Option<String> = row.get(2)?;
        let file_json: Option<String> = row.get(3)?;
        let preview: String = row.get(4)?;
        let byte_size: i64 = row.get(5)?;
        let image_width: u32 = row.get(6)?;
        let image_height: u32 = row.get(7)?;
        let source_app: String = row.get(8)?;
        let pinned: i64 = row.get(9)?;
        let created_at: i64 = row.get(10)?;
        let updated_at: i64 = row.get(11)?;
        let has_image: i64 = row.get(12)?;
        let file_paths: Vec<String> = file_json
            .and_then(|raw| serde_json::from_str::<Vec<String>>(&raw).ok())
            .unwrap_or_default();
        let text = text.map(|value| {
            if value.chars().count() > MAX_TEXT_CHARS_IN_LIST {
                let mut cut: String = value.chars().take(MAX_TEXT_CHARS_IN_LIST).collect();
                cut.push('…');
                cut
            } else {
                value
            }
        });
        Ok(ClipboardEntry {
            id: row.get(0)?,
            kind: row.get(1)?,
            preview,
            text,
            file_paths,
            image_width,
            image_height,
            has_image: has_image != 0,
            byte_size,
            source_app,
            pinned: pinned != 0,
            created_at,
            updated_at,
        })
    };
    const COLUMNS: &str = "id, kind, text_content, file_paths, preview, byte_size, image_width, image_height, source_app, pinned, created_at, updated_at, CASE WHEN image_png IS NOT NULL THEN 1 ELSE 0 END";
    if filter.is_empty() {
        let sql = format!(
            "SELECT {COLUMNS} FROM clipboard_entries ORDER BY pinned DESC, created_at DESC, id DESC LIMIT ?1"
        );
        if let Ok(mut stmt) = conn.prepare(&sql) {
            if let Ok(rows) = stmt.query_map(params![LIST_LIMIT], map_row) {
                entries.extend(rows.filter_map(Result::ok));
            }
        }
    } else {
        let pattern = format!("%{}%", escape_like(&filter));
        let sql = format!(
            "SELECT {COLUMNS} FROM clipboard_entries
             WHERE lower(COALESCE(text_content, '')) LIKE ?1 ESCAPE '\\'
                OR lower(preview) LIKE ?1 ESCAPE '\\'
                OR lower(COALESCE(file_paths, '')) LIKE ?1 ESCAPE '\\'
                OR lower(source_app) LIKE ?1 ESCAPE '\\'
             ORDER BY pinned DESC, created_at DESC, id DESC LIMIT ?2"
        );
        if let Ok(mut stmt) = conn.prepare(&sql) {
            if let Ok(rows) = stmt.query_map(params![pattern, LIST_LIMIT], map_row) {
                entries.extend(rows.filter_map(Result::ok));
            }
        }
    }
    entries
}

pub fn get_entry_image(conn: &Connection, id: i64) -> Option<Vec<u8>> {
    conn.query_row(
        "SELECT image_png FROM clipboard_entries WHERE id = ?1 AND kind = 'image'",
        params![id],
        |row| row.get::<_, Option<Vec<u8>>>(0),
    )
    .optional()
    .ok()
    .flatten()
    .flatten()
}

pub fn set_pinned(conn: &Connection, id: i64, pinned: bool) -> Result<bool, String> {
    let changed = conn
        .execute(
            "UPDATE clipboard_entries SET pinned = ?1 WHERE id = ?2",
            params![if pinned { 1 } else { 0 }, id],
        )
        .map_err(|e| e.to_string())?;
    Ok(changed > 0)
}

pub fn delete_entry(conn: &Connection, id: i64) -> Result<bool, String> {
    let changed = conn
        .execute("DELETE FROM clipboard_entries WHERE id = ?1", params![id])
        .map_err(|e| e.to_string())?;
    Ok(changed > 0)
}

pub fn clear_all(conn: &Connection) -> Result<(), String> {
    conn.execute("DELETE FROM clipboard_entries", [])
        .map(|_| ())
        .map_err(|e| e.to_string())
}

/// Put a stored entry back on the clipboard. Returns its kind ("text",
/// "image" or "files") so the UI can show a specific confirmation.
pub fn copy_entry_back(conn: &Connection, id: i64) -> Result<String, String> {
    let row: Option<(String, Option<String>, Option<String>, Option<Vec<u8>>)> = conn
        .query_row(
            "SELECT kind, text_content, file_paths, image_png FROM clipboard_entries WHERE id = ?1",
            params![id],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?)),
        )
        .optional()
        .map_err(|e| e.to_string())?;
    let Some((kind, text, file_json, image)) = row else {
        return Err("This clipboard entry no longer exists.".into());
    };
    match kind.as_str() {
        "text" => {
            let text = text.ok_or_else(|| "This entry has no text.".to_string())?;
            system::copy_text_to_clipboard(&text)?;
            Ok("text".into())
        }
        "files" => {
            let paths: Vec<String> = file_json
                .and_then(|raw| serde_json::from_str::<Vec<String>>(&raw).ok())
                .unwrap_or_default();
            let existing: Vec<String> = paths
                .into_iter()
                .filter(|path| Path::new(path).exists())
                .collect();
            if existing.is_empty() {
                return Err("The copied files are no longer in this location.".into());
            }
            system::copy_files_to_clipboard(&existing, false)?;
            Ok("files".into())
        }
        "image" => {
            let png = image.ok_or_else(|| "This entry has no image.".to_string())?;
            system::write_png_to_clipboard(&png)?;
            Ok("image".into())
        }
        _ => Err("This clipboard entry has an unknown type.".into()),
    }
}

/// Start the background clipboard monitor. Polling the clipboard sequence
/// number is very cheap and never opens the clipboard unless it changed.
pub fn start_monitor(app: AppHandle, db: Arc<Database>) -> Arc<ClipboardShared> {
    let initial = {
        let conn = db.reader();
        load_settings(&conn)
    };
    let shared = Arc::new(ClipboardShared::from_settings(&initial));
    {
        let conn = db.writer();
        let _ = purge_expired(&conn, initial.retention_days, unix_now());
    }

    let thread_shared = shared.clone();
    let spawn = std::thread::Builder::new()
        .name("lumen-clipboard-monitor".into())
        .spawn(move || {
            let mut last_sequence = system::clipboard_sequence();
            let mut last_purge = unix_now();
            loop {
                std::thread::sleep(POLL_INTERVAL);
                if thread_shared.stop.load(Ordering::SeqCst) {
                    break;
                }
                let sequence = system::clipboard_sequence();
                if !thread_shared.enabled.load(Ordering::Relaxed) {
                    // While monitoring is off, follow the sequence so enabling
                    // it again does not capture old clipboard content.
                    last_sequence = sequence;
                    continue;
                }
                let now = unix_now();
                if now - last_purge >= PURGE_INTERVAL_SECS {
                    last_purge = now;
                    let conn = db.writer();
                    let _ = purge_expired(
                        &conn,
                        thread_shared.retention_days.load(Ordering::Relaxed),
                        now,
                    );
                }
                if sequence == 0 || sequence == last_sequence {
                    continue;
                }
                last_sequence = sequence;
                std::thread::sleep(SETTLE_DELAY);
                let snapshot = system::read_clipboard_snapshot();
                if snapshot.sensitive || snapshot.content.is_none() {
                    continue;
                }
                if thread_shared.is_excluded(&snapshot.source_app) {
                    continue;
                }
                let changed = {
                    let conn = db.writer();
                    insert_snapshot(&conn, &snapshot, unix_now())
                };
                if matches!(changed, Ok(true)) {
                    let _ = app.emit(EVENT_CLIPBOARD_UPDATED, ());
                }
            }
        });
    if let Err(error) = spawn {
        crate::elog!("lumen: clipboard monitor did not start: {error}");
    }
    shared
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::database::schema;

    fn memory_db() -> Connection {
        let conn = Connection::open_in_memory().expect("memory db");
        schema::init(&conn).expect("schema");
        conn
    }

    fn text_snapshot(text: &str, app: &str) -> ClipboardSnapshot {
        ClipboardSnapshot {
            content: Some(CapturedContent::Text(text.into())),
            source_app: app.into(),
            sensitive: false,
        }
    }

    #[test]
    fn captures_text_dedupes_and_moves_to_top() {
        let conn = memory_db();
        assert!(insert_snapshot(&conn, &text_snapshot("hello world", "notepad.exe"), 100).unwrap());
        assert!(insert_snapshot(&conn, &text_snapshot("second entry", "chrome.exe"), 200).unwrap());
        // Re-copying the first text must not create a duplicate.
        assert!(insert_snapshot(&conn, &text_snapshot("hello world", "notepad.exe"), 300).unwrap());
        let entries = list_entries(&conn, None);
        assert_eq!(entries.len(), 2);
        assert_eq!(entries[0].preview, "hello world");
        assert_eq!(entries[0].created_at, 300);
        assert_eq!(entries[1].preview, "second entry");
        assert_eq!(entries[0].kind, "text");
        assert_eq!(entries[0].source_app, "notepad.exe");
    }

    #[test]
    fn ignores_empty_and_sensitive_snapshots() {
        let conn = memory_db();
        assert!(!insert_snapshot(&conn, &text_snapshot("   \n ", ""), 10).unwrap());
        let sensitive = ClipboardSnapshot {
            content: None,
            source_app: "keepass.exe".into(),
            sensitive: true,
        };
        assert!(!insert_snapshot(&conn, &sensitive, 10).unwrap());
        assert!(list_entries(&conn, None).is_empty());
    }

    #[test]
    fn stores_files_and_images_and_copies_files_back() {
        let conn = memory_db();
        let files = ClipboardSnapshot {
            content: Some(CapturedContent::Files(vec![
                r"C:\Users\andry\Desktop\alpha.txt".into(),
                r"C:\Users\andry\Desktop\beta.txt".into(),
            ])),
            source_app: "explorer.exe".into(),
            sensitive: false,
        };
        assert!(insert_snapshot(&conn, &files, 10).unwrap());
        let image = ClipboardSnapshot {
            content: Some(CapturedContent::Image {
                png: vec![1, 2, 3, 4],
                width: 640,
                height: 480,
            }),
            source_app: "snippingtool.exe".into(),
            sensitive: false,
        };
        assert!(insert_snapshot(&conn, &image, 20).unwrap());
        let entries = list_entries(&conn, None);
        assert_eq!(entries.len(), 2);
        assert_eq!(entries[0].kind, "image");
        assert_eq!(entries[0].preview, "Image 640 × 480");
        assert!(entries[0].has_image);
        assert_eq!(get_entry_image(&conn, entries[0].id).unwrap(), vec![1, 2, 3, 4]);
        assert_eq!(entries[1].kind, "files");
        assert_eq!(entries[1].file_paths.len(), 2);
        assert_eq!(entries[1].preview, "alpha.txt, beta.txt");
        // Missing files are reported, not pasted silently.
        let err = copy_entry_back(&conn, entries[1].id).unwrap_err();
        assert!(err.contains("no longer"));
    }

    #[test]
    fn search_filter_matches_and_escapes_wildcards() {
        let conn = memory_db();
        insert_snapshot(&conn, &text_snapshot("Invoice 100% paid", ""), 1).unwrap();
        insert_snapshot(&conn, &text_snapshot("monthly_report_final", ""), 2).unwrap();
        insert_snapshot(&conn, &text_snapshot("Ciao mondo", ""), 3).unwrap();
        assert_eq!(list_entries(&conn, Some("100%")).len(), 1);
        assert_eq!(list_entries(&conn, Some("_report_")).len(), 1);
        assert_eq!(list_entries(&conn, Some("%")).len(), 1);
        assert_eq!(list_entries(&conn, Some("ciao")).len(), 1);
        assert_eq!(list_entries(&conn, Some("nope")).len(), 0);
    }

    #[test]
    fn pinning_retention_and_clear_behave_as_expected() {
        let conn = memory_db();
        let now = 1_800_000_000i64;
        insert_snapshot(&conn, &text_snapshot("old pinned", ""), 100).unwrap();
        insert_snapshot(&conn, &text_snapshot("old plain", ""), 110).unwrap();
        insert_snapshot(&conn, &text_snapshot("fresh", ""), now).unwrap();
        let entries = list_entries(&conn, None);
        let old_pinned = entries.iter().find(|e| e.preview == "old pinned").unwrap();
        assert!(entries.iter().any(|e| e.preview == "old plain"));
        assert!(set_pinned(&conn, old_pinned.id, true).unwrap());
        assert_eq!(list_entries(&conn, None)[0].preview, "old pinned");
        let removed = purge_expired(&conn, 1, now).unwrap();
        assert_eq!(removed, 1);
        let remaining = list_entries(&conn, None);
        assert!(remaining.iter().all(|e| e.preview != "old plain"));
        assert!(remaining.iter().any(|e| e.preview == "old pinned"));
        let fresh = remaining.iter().find(|e| e.preview == "fresh").unwrap();
        assert!(delete_entry(&conn, fresh.id).unwrap());
        assert!(!delete_entry(&conn, fresh.id).unwrap());
        clear_all(&conn).unwrap();
        assert!(list_entries(&conn, None).is_empty());
    }

    #[test]
    fn history_size_is_bounded_for_non_pinned_entries() {
        let conn = memory_db();
        for i in 0..(MAX_ENTRIES + 5) {
            insert_snapshot(&conn, &text_snapshot(&format!("entry {i}"), ""), i).unwrap();
        }
        let count: i64 = conn
            .query_row("SELECT COUNT(*) FROM clipboard_entries", [], |row| row.get(0))
            .unwrap();
        assert_eq!(count, MAX_ENTRIES);
        let oldest: String = conn
            .query_row(
                "SELECT preview FROM clipboard_entries ORDER BY created_at ASC LIMIT 1",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(oldest, "entry 5");
    }

    #[test]
    fn settings_roundtrip_clamps_and_matches_excluded_apps() {
        let conn = memory_db();
        let defaults = load_settings(&conn);
        assert!(defaults.enabled);
        assert_eq!(defaults.retention_days, 30);
        assert!(defaults.excluded_apps.contains(&"keepass.exe".to_string()));

        let saved = save_settings(
            &conn,
            &ClipboardSettings {
                enabled: false,
                retention_days: 0,
                excluded_apps: vec![
                    "  KeePassXC.EXE ".into(),
                    "custom.exe".into(),
                    "".into(),
                    "keepassxc".into(),
                ],
            },
        )
        .unwrap();
        assert_eq!(saved.retention_days, MIN_RETENTION_DAYS);
        assert_eq!(saved.excluded_apps, vec!["keepassxc.exe", "custom.exe"]);
        let loaded = load_settings(&conn);
        assert_eq!(loaded, saved);
        assert!(is_app_excluded("KeePassXC.exe", &loaded.excluded_apps));
        assert!(is_app_excluded("custom", &loaded.excluded_apps));
        assert!(!is_app_excluded("notepad.exe", &loaded.excluded_apps));
        assert!(!is_app_excluded("", &loaded.excluded_apps));
    }
}
