//! Data access helpers shared by the indexer, app discovery and commands.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use rusqlite::{params, Connection, OptionalExtension};
use serde::Serialize;

pub fn now_secs() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RootRecord {
    pub id: i64,
    pub path: String,
    pub label: String,
    pub is_default: bool,
    pub indexed_count: i64,
    pub status: String,
    pub last_scan_completed: Option<i64>,
}

pub fn default_roots() -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = Vec::new();
    let candidates: [(&str, Option<PathBuf>); 6] = [
        ("Desktop", dirs::desktop_dir()),
        ("Documents", dirs::document_dir()),
        ("Downloads", dirs::download_dir()),
        ("Pictures", dirs::picture_dir()),
        ("Music", dirs::audio_dir()),
        ("Videos", dirs::video_dir()),
    ];
    for (label, path) in candidates {
        let Some(path) = path else { continue };
        if !path.is_dir() {
            continue;
        }
        let text = path.to_string_lossy().to_string();
        if out.iter().any(|(_, p)| p.eq_ignore_ascii_case(&text)) {
            continue;
        }
        out.push((text, label.to_string()));
    }
    out
}

pub fn seed_default_roots(conn: &Connection) -> rusqlite::Result<()> {
    let count: i64 = conn.query_row("SELECT COUNT(*) FROM roots", [], |r| r.get(0))?;
    if count > 0 {
        return Ok(());
    }
    let now = now_secs();
    for (path, label) in default_roots() {
        conn.execute(
            "INSERT OR IGNORE INTO roots(path, label, is_default, added_at) VALUES (?1, ?2, 1, ?3)",
            params![path, label, now],
        )?;
    }
    let _: i64 = conn.query_row("SELECT COUNT(*) FROM roots", [], |r| r.get(0))?;
    conn.execute(
        "INSERT OR IGNORE INTO root_state(root_id, status) SELECT id, 'pending' FROM roots",
        [],
    )?;
    Ok(())
}

pub fn list_roots(conn: &Connection) -> Vec<RootRecord> {
    let mut stmt = conn
        .prepare(
            "SELECT r.id, r.path, r.label, r.is_default, COALESCE(s.indexed_count, 0),
                    COALESCE(s.status, 'pending'), s.last_scan_completed
             FROM roots r LEFT JOIN root_state s ON s.root_id = r.id
             ORDER BY r.is_default DESC, r.label COLLATE NOCASE",
        )
        .unwrap();
    let rows = stmt
        .query_map([], |row| {
            Ok(RootRecord {
                id: row.get(0)?,
                path: row.get(1)?,
                label: row.get(2)?,
                is_default: row.get::<_, i64>(3)? != 0,
                indexed_count: row.get(4)?,
                status: row.get(5)?,
                last_scan_completed: row.get(6)?,
            })
        })
        .unwrap();
    rows.filter_map(|r| r.ok()).collect()
}

pub fn add_root(conn: &Connection, path: &str, label: Option<&str>) -> Result<i64, String> {
    let trimmed = path.trim().trim_matches('"');
    if trimmed.is_empty() {
        return Err("Folder path is empty".into());
    }
    let p = Path::new(trimmed);
    if !p.is_dir() {
        return Err("That folder does not exist".into());
    }
    let canonical = std::fs::canonicalize(p).unwrap_or_else(|_| p.to_path_buf());
    let path_text = strip_verbatim(&canonical.to_string_lossy());
    let label_text = label
        .map(|s| s.to_string())
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| {
            canonical
                .file_name()
                .map(|n| n.to_string_lossy().to_string())
                .unwrap_or_else(|| path_text.clone())
        });
    let now = now_secs();
    conn.execute(
        "INSERT OR IGNORE INTO roots(path, label, is_default, added_at) VALUES (?1, ?2, 0, ?3)",
        params![path_text, label_text, now],
    )
    .map_err(|e| format!("save folder: {e}"))?;
    conn.execute(
        "INSERT OR IGNORE INTO root_state(root_id, status) SELECT id, 'pending' FROM roots WHERE path = ?1",
        params![path_text],
    )
    .map_err(|e| format!("save folder state: {e}"))?;
    conn.query_row("SELECT id FROM roots WHERE path = ?1", params![path_text], |r| r.get(0))
        .map_err(|e| format!("read folder id: {e}"))
}

pub fn remove_root(conn: &Connection, root_id: i64) -> Result<(), String> {
    conn.execute("DELETE FROM files WHERE root_id = ?1", params![root_id])
        .map_err(|e| format!("remove folder files: {e}"))?;
    conn.execute("DELETE FROM roots WHERE id = ?1", params![root_id])
        .map_err(|e| format!("remove folder: {e}"))?;
    Ok(())
}

pub fn strip_verbatim(path: &str) -> String {
    path.strip_prefix(r"\\?\").unwrap_or(path).to_string()
}

pub fn list_exclusions(conn: &Connection) -> Vec<String> {
    let mut stmt = conn.prepare("SELECT pattern FROM exclusions ORDER BY pattern COLLATE NOCASE").unwrap();
    let rows = stmt.query_map([], |r| r.get::<_, String>(0)).unwrap();
    rows.filter_map(|r| r.ok()).collect()
}

pub fn add_exclusion(conn: &Connection, pattern: &str) -> Result<(), String> {
    let clean = pattern.trim().trim_matches(['\\', '/', '"']);
    if clean.is_empty() {
        return Err("Exclusion is empty".into());
    }
    // Keep only the final component so exclusions cannot inject separators.
    let name = clean.rsplit(['\\', '/']).next().unwrap_or(clean).to_lowercase();
    conn.execute("INSERT OR IGNORE INTO exclusions(pattern, builtin) VALUES (?1, 0)", params![name])
        .map_err(|e| format!("save exclusion: {e}"))?;
    Ok(())
}

pub fn remove_exclusion(conn: &Connection, pattern: &str) -> Result<(), String> {
    conn.execute("DELETE FROM exclusions WHERE pattern = ?1 COLLATE NOCASE", params![pattern.trim()])
        .map_err(|e| format!("remove exclusion: {e}"))?;
    Ok(())
}

#[derive(Debug, Clone)]
pub struct AppRecord {
    pub app_key: String,
    pub name: String,
    pub target_path: String,
    pub shortcut_path: Option<String>,
    pub arguments: String,
    pub working_dir: Option<String>,
    /// Human-readable primary discovery source shown in the UI.
    pub source: String,
    /// Machine tokens for every discovery source that merged into this app.
    pub discovery_source: String,
    pub publisher: String,
    pub install_location: String,
    pub app_identifier: String,
    /// `executable`, `packaged`, `protocol` (or legacy `shortcut`).
    pub launch_kind: String,
    /// Alternate or localized names used only for matching.
    pub aliases: Vec<String>,
    /// Windows shell location used once by the background icon worker.
    pub icon_source: String,
    pub icon_png: Option<Vec<u8>>,
    pub can_elevate: bool,
}

fn normalized_aliases(aliases: &[String]) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut seen: HashSet<String> = HashSet::new();
    for alias in aliases {
        let clean = alias.split_whitespace().collect::<Vec<_>>().join(" ");
        let key = clean.to_lowercase();
        if clean.is_empty() || !seen.insert(key) {
            continue;
        }
        out.push(clean);
        if out.len() >= 12 {
            break;
        }
    }
    out
}

fn parse_aliases(raw: &str) -> Vec<String> {
    if raw.trim().is_empty() {
        return Vec::new();
    }
    serde_json::from_str::<Vec<String>>(raw)
        .map(|list| normalized_aliases(&list))
        .unwrap_or_default()
}

#[derive(Debug, Clone, Default)]
pub struct AppSyncReport {
    pub total: usize,
    pub inserted: usize,
    pub updated: usize,
    pub removed: usize,
    pub icons_pending: usize,
}

/// Reconcile the discovered catalog with the stored one. Rows are keyed by
/// the stable identity `app_key`, so ids and usage history survive metadata
/// updates. Icons are cached by `icon_source` and only extracted when the
/// source is new or changed.
pub fn sync_apps(conn: &mut Connection, apps: &[AppRecord]) -> Result<AppSyncReport, String> {
    let existing: HashMap<String, AppRow> = load_apps(conn)
        .into_iter()
        .map(|row| (row.app_key.clone(), row))
        .collect();
    let now = now_secs();
    let tx = conn.transaction().map_err(|e| e.to_string())?;
    let mut seen: HashSet<String> = HashSet::with_capacity(apps.len());
    let mut report = AppSyncReport {
        total: apps.len(),
        ..Default::default()
    };
    for app in apps {
        seen.insert(app.app_key.clone());
        let old = existing.get(&app.app_key);
        let (icon_png, icon_checked_at) = match old {
            _ if app.icon_png.as_ref().map_or(false, |blob| !blob.is_empty()) => {
                (app.icon_png.clone(), now)
            }
            Some(old) if old.icon_source == app.icon_source => {
                (old.icon_png.clone(), old.icon_checked_at)
            }
            _ => (None, 0),
        };
        if icon_checked_at == 0 {
            report.icons_pending += 1;
        }
        let aliases = normalized_aliases(&app.aliases);
        let aliases_json = serde_json::to_string(&aliases).map_err(|e| e.to_string())?;
        match old {
            None => {
                tx.execute(
                    "INSERT INTO apps(app_key, name, name_lower, target_path, shortcut_path, arguments,
                                      working_dir, source, discovery_source, publisher, install_location,
                                      app_identifier, launch_kind, aliases, icon_source, icon_png,
                                      icon_checked_at, can_elevate, updated_at, last_discovered_at)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17, ?18, ?19, ?19)",
                    params![
                        app.app_key,
                        app.name,
                        app.name.to_lowercase(),
                        app.target_path,
                        app.shortcut_path,
                        app.arguments,
                        app.working_dir,
                        app.source,
                        app.discovery_source,
                        app.publisher,
                        app.install_location,
                        app.app_identifier,
                        app.launch_kind,
                        aliases_json,
                        app.icon_source,
                        icon_png,
                        icon_checked_at,
                        app.can_elevate as i64,
                        now
                    ],
                )
                .map_err(|e| format!("save app: {e}"))?;
                report.inserted += 1;
            }
            Some(old) => {
                let changed = old.name != app.name
                    || old.target_path != app.target_path
                    || old.shortcut_path != app.shortcut_path
                    || old.arguments != app.arguments
                    || old.working_dir != app.working_dir
                    || old.source != app.source
                    || old.discovery_source != app.discovery_source
                    || old.publisher != app.publisher
                    || old.install_location != app.install_location
                    || old.app_identifier != app.app_identifier
                    || old.launch_kind != app.launch_kind
                    || old.aliases != aliases
                    || old.icon_source != app.icon_source
                    || old.icon_png != icon_png
                    || old.icon_checked_at != icon_checked_at
                    || old.can_elevate != app.can_elevate;
                if changed {
                    tx.execute(
                        "UPDATE apps SET name=?1, name_lower=?2, target_path=?3, shortcut_path=?4,
                            arguments=?5, working_dir=?6, source=?7, discovery_source=?8,
                            publisher=?9, install_location=?10, app_identifier=?11, launch_kind=?12,
                            aliases=?13, icon_source=?14, icon_png=?15, icon_checked_at=?16,
                            can_elevate=?17, updated_at=?18, last_discovered_at=?18
                         WHERE app_key=?19",
                        params![
                            app.name,
                            app.name.to_lowercase(),
                            app.target_path,
                            app.shortcut_path,
                            app.arguments,
                            app.working_dir,
                            app.source,
                            app.discovery_source,
                            app.publisher,
                            app.install_location,
                            app.app_identifier,
                            app.launch_kind,
                            aliases_json,
                            app.icon_source,
                            icon_png,
                            icon_checked_at,
                            app.can_elevate as i64,
                            now,
                            app.app_key
                        ],
                    )
                    .map_err(|e| format!("save app: {e}"))?;
                    report.updated += 1;
                } else {
                    // Unchanged metadata: refresh only the discovery timestamp.
                    tx.execute(
                        "UPDATE apps SET last_discovered_at = ?1 WHERE app_key = ?2",
                        params![now, app.app_key],
                    )
                    .map_err(|e| format!("touch app: {e}"))?;
                }
            }
        }
    }
    let stale: Vec<String> = existing
        .keys()
        .filter(|key| !seen.contains(*key))
        .cloned()
        .collect();
    for key in stale {
        tx.execute("DELETE FROM apps WHERE app_key = ?1", params![key])
            .map_err(|e| e.to_string())?;
        report.removed += 1;
    }
    tx.commit().map_err(|e| e.to_string())?;
    Ok(report)
}

#[derive(Debug, Clone)]
pub struct AppRow {
    pub id: i64,
    pub app_key: String,
    pub name: String,
    pub target_path: String,
    pub shortcut_path: Option<String>,
    pub arguments: String,
    pub working_dir: Option<String>,
    pub source: String,
    pub discovery_source: String,
    pub publisher: String,
    pub install_location: String,
    pub app_identifier: String,
    pub launch_kind: String,
    pub aliases: Vec<String>,
    pub icon_source: String,
    pub icon_png: Option<Vec<u8>>,
    pub icon_checked_at: i64,
    pub can_elevate: bool,
    #[allow(dead_code)]
    pub last_discovered_at: i64,
}

const APP_SELECT: &str = "SELECT id, app_key, name, target_path, shortcut_path, arguments, working_dir,
    source, discovery_source, publisher, install_location, app_identifier, launch_kind, aliases,
    icon_source, icon_png, icon_checked_at, can_elevate, last_discovered_at FROM apps";

fn map_app_row(r: &rusqlite::Row<'_>) -> rusqlite::Result<AppRow> {
    let aliases_raw: String = r.get(13)?;
    Ok(AppRow {
        id: r.get(0)?,
        app_key: r.get(1)?,
        name: r.get(2)?,
        target_path: r.get(3)?,
        shortcut_path: r.get(4)?,
        arguments: r.get::<_, Option<String>>(5)?.unwrap_or_default(),
        working_dir: r.get(6)?,
        source: r.get(7)?,
        discovery_source: r.get(8)?,
        publisher: r.get(9)?,
        install_location: r.get(10)?,
        app_identifier: r.get(11)?,
        launch_kind: r.get(12)?,
        aliases: parse_aliases(&aliases_raw),
        icon_source: r.get(14)?,
        icon_png: r.get(15)?,
        icon_checked_at: r.get(16)?,
        can_elevate: r.get::<_, i64>(17)? != 0,
        last_discovered_at: r.get(18)?,
    })
}

pub fn load_apps(conn: &Connection) -> Vec<AppRow> {
    let sql = format!("{APP_SELECT} ORDER BY name COLLATE NOCASE");
    let Ok(mut stmt) = conn.prepare(&sql) else {
        return Vec::new();
    };
    let Ok(rows) = stmt.query_map([], map_app_row) else {
        return Vec::new();
    };
    rows.filter_map(|r| r.ok()).collect()
}

pub fn app_by_id(conn: &Connection, id: i64) -> Option<AppRow> {
    let sql = format!("{APP_SELECT} WHERE id = ?1");
    conn.query_row(&sql, params![id], map_app_row)
        .optional()
        .ok()
        .flatten()
}

/// Apps whose icon has never been attempted for the current icon source.
pub fn pending_icon_apps(conn: &Connection) -> Vec<AppRow> {
    let sql = format!("{APP_SELECT} WHERE icon_checked_at = 0 ORDER BY name COLLATE NOCASE");
    let Ok(mut stmt) = conn.prepare(&sql) else {
        return Vec::new();
    };
    let Ok(rows) = stmt.query_map([], map_app_row) else {
        return Vec::new();
    };
    rows.filter_map(|r| r.ok()).collect()
}

/// Store extracted icons (or failures, as NULL) and mark them checked so a
/// missing icon is not extracted again on every catalog refresh.
pub fn save_app_icons(
    conn: &mut Connection,
    updates: &[(i64, Option<Vec<u8>>)],
    checked_at: i64,
) -> Result<(), String> {
    if updates.is_empty() {
        return Ok(());
    }
    let tx = conn.transaction().map_err(|e| e.to_string())?;
    for (id, icon) in updates {
        tx.execute(
            "UPDATE apps SET icon_png = ?1, icon_checked_at = ?2 WHERE id = ?3",
            params![icon, checked_at, id],
        )
        .map_err(|e| format!("save app icon: {e}"))?;
    }
    tx.commit().map_err(|e| e.to_string())?;
    Ok(())
}

#[derive(Debug, Clone)]
pub struct FileRecord {
    pub root_id: i64,
    pub path: String,
    pub name: String,
    pub dir: String,
    pub ext: String,
    pub kind: String,
    pub category: String,
    pub modified: i64,
    pub size: i64,
    pub created: i64,
    pub hidden: bool,
}

fn modified_secs(meta: &std::fs::Metadata) -> i64 {
    meta.modified()
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

fn created_secs(meta: &std::fs::Metadata, fallback: i64) -> i64 {
    meta.created()
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_secs() as i64)
        .unwrap_or(fallback)
}

fn hidden_flag(meta: &std::fs::Metadata) -> bool {
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::fs::MetadataExt;
        (meta.file_attributes() & 0x2) != 0
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = meta;
        false
    }
}

pub fn record_from_path(root_id: i64, path: &Path, meta: &std::fs::Metadata) -> Option<FileRecord> {
    let is_dir = meta.is_dir();
    let full = strip_verbatim(&path.to_string_lossy());
    let name = path.file_name()?.to_string_lossy().to_string();
    if name.is_empty() {
        return None;
    }
    let dir = path
        .parent()
        .map(|p| strip_verbatim(&p.to_string_lossy()))
        .unwrap_or_default();
    let ext = if is_dir {
        String::new()
    } else {
        path.extension()
            .map(|e| e.to_string_lossy().to_lowercase())
            .unwrap_or_default()
    };
    let category = if is_dir {
        "folder".to_string()
    } else {
        crate::search::query_parser::file_category(&ext).to_string()
    };
    let modified = modified_secs(meta);
    Some(FileRecord {
        root_id,
        path: full,
        name,
        dir,
        ext,
        kind: if is_dir { "folder".into() } else { "file".into() },
        category,
        modified,
        size: if is_dir { 0 } else { meta.len().min(i64::MAX as u64) as i64 },
        created: created_secs(meta, modified),
        hidden: hidden_flag(meta),
    })
}

/// Insert or update one file, returning true when the row changed.
pub fn upsert_file(conn: &Connection, rec: &FileRecord) -> Result<bool, String> {
    let existing: Option<(i64, i64, i64, String, i64, i64)> = conn
        .query_row(
            "SELECT id, modified, size, kind, created, hidden FROM files WHERE path = ?1",
            params![rec.path],
            |r| {
                Ok((
                    r.get(0)?,
                    r.get(1)?,
                    r.get(2)?,
                    r.get(3)?,
                    r.get(4)?,
                    r.get(5)?,
                ))
            },
        )
        .optional()
        .map_err(|e| e.to_string())?;
    let hidden = if rec.hidden { 1i64 } else { 0 };
    match existing {
        Some((id, modified, size, kind, created, old_hidden))
            if modified == rec.modified
                && size == rec.size
                && kind == rec.kind
                && created == rec.created
                && old_hidden == hidden =>
        {
            let changed = conn
                .execute(
                    "UPDATE files SET root_id=?1, name=?2, name_lower=?3, dir=?4, dir_lower=?5,
                        ext=?6, category=?7, hidden=?8
                     WHERE id=?9 AND (name != ?2 OR root_id != ?1 OR dir != ?4 OR ext != ?6)",
                    params![
                        rec.root_id,
                        rec.name,
                        rec.name.to_lowercase(),
                        rec.dir,
                        rec.dir.to_lowercase(),
                        rec.ext,
                        rec.category,
                        hidden,
                        id
                    ],
                )
                .map_err(|e| e.to_string())?;
            Ok(changed > 0)
        }
        Some((id, modified, size, _, _, _)) => {
            conn.execute(
                "UPDATE files SET root_id=?1, name=?2, name_lower=?3, dir=?4, dir_lower=?5,
                    ext=?6, kind=?7, category=?8, modified=?9, size=?10, indexed_at=?11,
                    created=?12, hidden=?13
                 WHERE id=?14",
                params![
                    rec.root_id,
                    rec.name,
                    rec.name.to_lowercase(),
                    rec.dir,
                    rec.dir.to_lowercase(),
                    rec.ext,
                    rec.kind,
                    rec.category,
                    rec.modified,
                    rec.size,
                    now_secs(),
                    rec.created,
                    hidden,
                    id
                ],
            )
            .map_err(|e| e.to_string())?;
            if modified != rec.modified || size != rec.size {
                let _ = conn.execute("DELETE FROM file_hashes WHERE file_id = ?1", params![id]);
            }
            Ok(true)
        }
        None => {
            conn.execute(
                "INSERT INTO files(root_id, path, name, name_lower, dir, dir_lower, ext, kind,
                                   category, modified, size, indexed_at, created, hidden)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14)",
                params![
                    rec.root_id,
                    rec.path,
                    rec.name,
                    rec.name.to_lowercase(),
                    rec.dir,
                    rec.dir.to_lowercase(),
                    rec.ext,
                    rec.kind,
                    rec.category,
                    rec.modified,
                    rec.size,
                    now_secs(),
                    rec.created,
                    hidden
                ],
            )
            .map_err(|e| e.to_string())?;
            Ok(true)
        }
    }
}

/// Update an indexed file/folder after a successful filesystem rename.
pub fn rename_file_path(conn: &Connection, old_path: &str, new_path: &str) -> Result<(), String> {
    let root_id: Option<i64> = conn
        .query_row(
            "SELECT root_id FROM files WHERE path = ?1",
            params![old_path],
            |r| r.get(0),
        )
        .optional()
        .map_err(|e| e.to_string())?;
    let is_dir = Path::new(new_path).is_dir();
    let rec = if let Some(meta) = std::fs::metadata(new_path).ok() {
        record_from_path(root_id.unwrap_or(0), Path::new(new_path), &meta)
    } else {
        None
    };
    let Some(rec) = rec else {
        return Err("could not read renamed item".into());
    };
    if let Some(root_id) = root_id {
        let tx = conn.unchecked_transaction().map_err(|e| e.to_string())?;
        if is_dir {
            // Update descendants first (prefix stored with original casing).
            // Fetch and update each descendant path.
            let descendants: Vec<(i64, String)> = {
                let esc = old_path
                    .replace('\\', "\\\\")
                    .replace('%', "\\%")
                    .replace('_', "\\_");
                let pattern = format!("{esc}\\\\%");
                let mut stmt = tx
                    .prepare("SELECT id, path FROM files WHERE path LIKE ?1 ESCAPE '\\'")
                    .map_err(|e| e.to_string())?;
                let rows = stmt
                    .query_map(params![pattern], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?)))
                    .map_err(|e| e.to_string())?;
                rows.filter_map(|r| r.ok()).collect()
            };
            for (id, old_desc) in descendants {
                let suffix = old_desc.get(old_path.len()..).unwrap_or("");
                let new_desc = format!("{new_path}{suffix}");
                let p = Path::new(&new_desc);
                let dir = p
                    .parent()
                    .map(|d| strip_verbatim(&d.to_string_lossy()))
                    .unwrap_or_default();
                let name = p
                    .file_name()
                    .map(|n| n.to_string_lossy().to_string())
                    .unwrap_or_default();
                tx.execute(
                    "UPDATE files SET path=?1, name=?2, name_lower=?3, dir=?4, dir_lower=?5 WHERE id=?6",
                    params![new_desc, name, name.to_lowercase(), dir, dir.to_lowercase(), id],
                )
                .map_err(|e| e.to_string())?;
            }
        }
        tx.execute(
            "UPDATE files SET path=?1, name=?2, name_lower=?3, dir=?4, dir_lower=?5,
                ext=?6, kind=?7, category=?8, modified=?9, size=?10, indexed_at=?11,
                created=?12, hidden=?13
             WHERE path=?14",
            params![
                rec.path,
                rec.name,
                rec.name.to_lowercase(),
                rec.dir,
                rec.dir.to_lowercase(),
                rec.ext,
                rec.kind,
                rec.category,
                rec.modified,
                rec.size,
                now_secs(),
                rec.created,
                if rec.hidden { 1i64 } else { 0 },
                old_path
            ],
        )
        .map_err(|e| e.to_string())?;
        // Root id stays the same; keep it explicitly in case the row was absent.
        tx.execute(
            "UPDATE files SET root_id = ?1 WHERE path = ?2",
            params![root_id, rec.path],
        )
        .map_err(|e| e.to_string())?;
        tx.execute(
            "UPDATE usage SET item_key = ?1, label = ?2, target = ?3
             WHERE item_key = ?4",
            params![
                format!("file:{}", new_path.to_lowercase()),
                rec.name,
                new_path,
                format!("file:{}", old_path.to_lowercase())
            ],
        )
        .map_err(|e| e.to_string())?;
        tx.commit().map_err(|e| e.to_string())?;
    }
    Ok(())
}

pub fn delete_file_exact(conn: &Connection, path: &str) -> Result<(), String> {
    conn.execute("DELETE FROM files WHERE path = ?1", params![path])
        .map_err(|e| e.to_string())?;
    Ok(())
}

pub fn delete_file_prefix(conn: &Connection, path: &str) -> Result<(), String> {
    let escaped = path
        .replace('\\', "\\\\")
        .replace('%', "\\%")
        .replace('_', "\\_");
    let prefix = format!("{escaped}\\\\%");
    conn.execute(
        "DELETE FROM files WHERE path = ?1 OR path LIKE ?2 ESCAPE '\\'",
        params![path, prefix],
    )
    .map_err(|e| e.to_string())?;
    Ok(())
}

/// File extensions whose contents are extracted for full-text search.
pub const CONTENT_EXTENSIONS: &[&str] = &[
    "txt", "md", "log", "csv", "json", "xml", "yaml", "yml", "docx", "pdf",
];

#[derive(Debug, Clone)]
pub struct ContentFile {
    pub path: String,
    pub ext: String,
    pub size: i64,
    pub modified: i64,
}

pub fn content_file(conn: &Connection, file_id: i64) -> Option<ContentFile> {
    conn.query_row(
        "SELECT path, ext, size, modified FROM files WHERE id = ?1 AND kind = 'file'",
        params![file_id],
        |row| {
            Ok(ContentFile {
                path: row.get(0)?,
                ext: row.get(1)?,
                size: row.get(2)?,
                modified: row.get(3)?,
            })
        },
    )
    .optional()
    .ok()
    .flatten()
}

/// Stored (size, modified) fingerprint of a document's content extraction.
pub fn content_fingerprint(conn: &Connection, file_id: i64) -> Option<(i64, i64)> {
    conn.query_row(
        "SELECT size, modified FROM file_content WHERE file_id = ?1",
        params![file_id],
        |row| Ok((row.get::<_, i64>(0)?, row.get::<_, i64>(1)?)),
    )
    .optional()
    .ok()
    .flatten()
}

/// Supported documents with no fresh content extraction: new files, changed
/// files (size or modification time differs) and files never processed yet.
pub fn pending_content_file_ids(conn: &Connection, limit: usize) -> Vec<i64> {
    let allowed = CONTENT_EXTENSIONS
        .iter()
        .map(|ext| format!("'{ext}'"))
        .collect::<Vec<_>>()
        .join(", ");
    let sql = format!(
        "SELECT f.id FROM files f LEFT JOIN file_content c ON c.file_id = f.id
         WHERE f.kind = 'file' AND f.ext IN ({allowed})
           AND (c.file_id IS NULL OR c.size != f.size OR c.modified != f.modified)
         ORDER BY f.modified DESC, f.id ASC LIMIT ?1"
    );
    let mut out = Vec::new();
    if let Ok(mut stmt) = conn.prepare(&sql) {
        if let Ok(rows) = stmt.query_map(params![limit as i64], |row| row.get::<_, i64>(0)) {
            out.extend(rows.filter_map(|r| r.ok()));
        }
    }
    out
}

/// Save an extraction result when the file row still matches the fingerprint
/// read before extraction. Returns Ok(false) when the file changed meanwhile.
pub fn save_file_content(
    conn: &mut Connection,
    file_id: i64,
    size: i64,
    modified: i64,
    status: &str,
    body: &str,
) -> Result<bool, String> {
    let current: Option<(i64, i64)> = conn
        .query_row(
            "SELECT size, modified FROM files WHERE id = ?1 AND kind = 'file'",
            params![file_id],
            |row| Ok((row.get::<_, i64>(0)?, row.get::<_, i64>(1)?)),
        )
        .optional()
        .map_err(|e| e.to_string())?;
    if current != Some((size, modified)) {
        return Ok(false);
    }
    let tx = conn.transaction().map_err(|e| e.to_string())?;
    tx.execute("DELETE FROM file_content WHERE file_id = ?1", params![file_id])
        .map_err(|e| e.to_string())?;
    tx.execute(
        "INSERT INTO file_content(file_id, body, status, size, modified, char_count, updated_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
        params![
            file_id,
            body,
            status,
            size,
            modified,
            body.chars().count() as i64,
            now_secs()
        ],
    )
    .map_err(|e| e.to_string())?;
    tx.commit().map_err(|e| e.to_string())?;
    Ok(true)
}

#[derive(Debug, Clone)]
pub struct FileRow {
    pub id: i64,
    pub path: String,
    pub name: String,
    pub dir: String,
    pub ext: String,
    pub kind: String,
    pub category: String,
    pub modified: i64,
    pub size: i64,
    pub created: i64,
    pub hidden: bool,
}

pub fn load_root_files(conn: &Connection, root_id: i64) -> HashMap<String, FileRow> {
    let mut stmt = conn
        .prepare(
            "SELECT id, path, name, dir, ext, kind, category, modified, size, created, hidden
             FROM files WHERE root_id = ?1",
        )
        .unwrap();
    let rows = stmt
        .query_map(params![root_id], |r| {
            Ok(FileRow {
                id: r.get(0)?,
                path: r.get(1)?,
                name: r.get(2)?,
                dir: r.get(3)?,
                ext: r.get(4)?,
                kind: r.get(5)?,
                category: r.get(6)?,
                modified: r.get(7)?,
                size: r.get(8)?,
                created: r.get(9)?,
                hidden: r.get::<_, i64>(10)? != 0,
            })
        })
        .unwrap();
    rows.filter_map(|r| r.ok())
        .map(|f| (f.path.to_lowercase(), f))
        .collect()
}

/// Apply a reconcile diff for one root inside a single transaction.
/// Returns (inserted+updated, deleted, renamed, total_in_index).
pub fn apply_root_diff(
    conn: &mut Connection,
    root_id: i64,
    seen: &[FileRecord],
) -> Result<(usize, usize, usize, i64), String> {
    let existing = load_root_files(conn, root_id);
    let mut seen_keys: HashSet<String> = HashSet::with_capacity(seen.len());
    let mut added: Vec<&FileRecord> = Vec::new();
    let mut updated: Vec<&FileRecord> = Vec::new();
    for rec in seen {
        let key = rec.path.to_lowercase();
        seen_keys.insert(key.clone());
        match existing.get(&key) {
            None => added.push(rec),
            Some(old) => {
                if old.modified != rec.modified
                    || old.size != rec.size
                    || old.kind != rec.kind
                    || old.name != rec.name
                    || old.dir != rec.dir
                    || old.ext != rec.ext
                    || old.category != rec.category
                    || old.created != rec.created
                    || old.hidden != rec.hidden
                {
                    updated.push(rec);
                }
            }
        }
    }
    let mut removed: Vec<&FileRow> = existing
        .iter()
        .filter(|(k, _)| !seen_keys.contains(*k))
        .map(|(_, row)| row)
        .collect();

    // Rename detection: pair removed and added entries with identical size and
    // modification time. The row id (and usage key) is preserved.
    let mut renames: Vec<(&FileRow, &FileRecord)> = Vec::new();
    let mut used_added: HashSet<usize> = HashSet::new();
    let mut used_removed: HashSet<usize> = HashSet::new();
    for (ri, old) in removed.iter().enumerate() {
        if old.kind != "file" {
            continue;
        }
        if let Some((ai, new)) = added.iter().enumerate().find(|(ai, new)| {
            !used_added.contains(ai)
                && new.kind == old.kind
                && new.size == old.size
                && old.size > 0
                && new.modified == old.modified
                && new.name != old.name
        }) {
            used_added.insert(ai);
            used_removed.insert(ri);
            renames.push((old, new));
        }
    }
    let added: Vec<&FileRecord> = added
        .into_iter()
        .enumerate()
        .filter(|(i, _)| !used_added.contains(i))
        .map(|(_, r)| r)
        .collect();
    let removed: Vec<&FileRow> = removed
        .drain(..)
        .enumerate()
        .filter(|(i, _)| !used_removed.contains(i))
        .map(|(_, r)| r)
        .collect();

    let tx = conn.transaction().map_err(|e| e.to_string())?;
    let now = now_secs();
    for rec in &added {
        tx.execute(
            "INSERT INTO files(root_id, path, name, name_lower, dir, dir_lower, ext, kind,
                               category, modified, size, indexed_at, created, hidden)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14)
             ON CONFLICT(path) DO UPDATE SET
               root_id=excluded.root_id, name=excluded.name, name_lower=excluded.name_lower,
               dir=excluded.dir, dir_lower=excluded.dir_lower, ext=excluded.ext,
               kind=excluded.kind, category=excluded.category, modified=excluded.modified,
               size=excluded.size, indexed_at=excluded.indexed_at,
               created=excluded.created, hidden=excluded.hidden",
            params![
                rec.root_id,
                rec.path,
                rec.name,
                rec.name.to_lowercase(),
                rec.dir,
                rec.dir.to_lowercase(),
                rec.ext,
                rec.kind,
                rec.category,
                rec.modified,
                rec.size,
                now,
                rec.created,
                if rec.hidden { 1i64 } else { 0 }
            ],
        )
        .map_err(|e| format!("insert file: {e}"))?;
    }
    for rec in &updated {
        tx.execute(
            "UPDATE files SET root_id=?1, name=?2, name_lower=?3, dir=?4, dir_lower=?5,
                ext=?6, category=?7, modified=?8, size=?9, indexed_at=?10,
                created=?11, hidden=?12
             WHERE path=?13",
            params![
                rec.root_id,
                rec.name,
                rec.name.to_lowercase(),
                rec.dir,
                rec.dir.to_lowercase(),
                rec.ext,
                rec.category,
                rec.modified,
                rec.size,
                now,
                rec.created,
                if rec.hidden { 1i64 } else { 0 },
                rec.path
            ],
        )
        .map_err(|e| format!("update file: {e}"))?;
        tx.execute(
            "DELETE FROM file_hashes WHERE file_id IN (SELECT id FROM files WHERE path = ?1)",
            params![rec.path],
        )
        .map_err(|e| format!("invalidate hash: {e}"))?;
    }
    for old in &removed {
        tx.execute("DELETE FROM files WHERE id = ?1", params![old.id])
            .map_err(|e| format!("delete file: {e}"))?;
    }
    for (old, new) in &renames {
        tx.execute(
            "UPDATE files SET path=?1, name=?2, name_lower=?3, dir=?4, dir_lower=?5,
                ext=?6, category=?7, modified=?8, size=?9, indexed_at=?10,
                created=?11, hidden=?12
             WHERE id=?13",
            params![
                new.path,
                new.name,
                new.name.to_lowercase(),
                new.dir,
                new.dir.to_lowercase(),
                new.ext,
                new.category,
                new.modified,
                new.size,
                now,
                new.created,
                if new.hidden { 1i64 } else { 0 },
                old.id
            ],
        )
        .map_err(|e| format!("rename file: {e}"))?;
        // Keep usage attached to the same file after a rename.
        let _ = tx.execute(
            "UPDATE usage SET item_key = ?1, label = ?2, target = ?3
             WHERE item_key = ?4 AND kind = 'file'",
            params![
                format!("file:{}", new.path.to_lowercase()),
                new.name,
                new.path,
                format!("file:{}", old.path.to_lowercase())
            ],
        );
    }
    let total: i64 = tx
        .query_row(
            "SELECT COUNT(*) FROM files WHERE root_id = ?1",
            params![root_id],
            |r| r.get(0),
        )
        .map_err(|e| e.to_string())?;
    tx.execute(
        "UPDATE root_state SET indexed_count = ?1 WHERE root_id = ?2",
        params![total, root_id],
    )
    .map_err(|e| e.to_string())?;
    tx.commit().map_err(|e| e.to_string())?;
    Ok((added.len() + updated.len(), removed.len(), renames.len(), total))
}

pub fn set_root_status(
    conn: &Connection,
    root_id: i64,
    status: &str,
    started: Option<i64>,
    completed: Option<i64>,
) -> Result<(), String> {
    conn.execute(
        "UPDATE root_state SET status = ?1,
            last_scan_started = COALESCE(?2, last_scan_started),
            last_scan_completed = COALESCE(?3, last_scan_completed)
         WHERE root_id = ?4",
        params![status, started, completed, root_id],
    )
    .map_err(|e| e.to_string())?;
    Ok(())
}

pub fn set_root_count(conn: &Connection, root_id: i64, count: i64) {
    let _ = conn.execute(
        "UPDATE root_state SET indexed_count = ?1 WHERE root_id = ?2",
        params![count, root_id],
    );
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UsageRow {
    pub item_key: String,
    pub kind: String,
    pub label: String,
    pub target: String,
    pub count: i64,
    pub last_used: i64,
}

pub fn record_usage(
    conn: &Connection,
    item_key: &str,
    kind: &str,
    label: &str,
    target: &str,
) -> Result<(), String> {
    conn.execute(
        "INSERT INTO usage(item_key, kind, label, target, count, last_used)
         VALUES (?1, ?2, ?3, ?4, 1, ?5)
         ON CONFLICT(item_key) DO UPDATE SET
           count = count + 1, last_used = excluded.last_used,
           label = excluded.label, target = excluded.target",
        params![item_key, kind, label, target, now_secs()],
    )
    .map_err(|e| format!("record usage: {e}"))?;
    Ok(())
}

pub fn clear_usage(conn: &Connection) -> Result<(), String> {
    conn.execute("DELETE FROM usage", [])
        .map_err(|e| format!("clear usage: {e}"))?;
    Ok(())
}

pub fn usage_map(conn: &Connection) -> HashMap<String, (i64, i64)> {
    let mut stmt = conn
        .prepare("SELECT item_key, count, last_used FROM usage")
        .unwrap();
    let rows = stmt
        .query_map([], |r| Ok((r.get::<_, String>(0)?, (r.get::<_, i64>(1)?, r.get::<_, i64>(2)?))))
        .unwrap();
    rows.filter_map(|r| r.ok()).collect()
}

pub fn usage_contains(conn: &Connection, item_key: &str) -> bool {
    conn.query_row(
        "SELECT 1 FROM usage WHERE item_key = ?1",
        params![item_key],
        |_| Ok(()),
    )
    .optional()
    .ok()
    .flatten()
    .is_some()
}

/// Most recently used items across one or more usage kinds (for example
/// `["file", "folder"]`), newest first.
pub fn usage_items(conn: &Connection, kinds: &[&str], limit: i64) -> Vec<UsageRow> {
    let mut out = Vec::new();
    for kind in kinds {
        let Ok(mut stmt) = conn.prepare(
            "SELECT item_key, kind, label, target, count, last_used FROM usage
             WHERE kind = ?1 ORDER BY last_used DESC LIMIT ?2",
        ) else {
            continue;
        };
        let Ok(rows) = stmt.query_map(params![kind, limit], |r| {
            Ok(UsageRow {
                item_key: r.get(0)?,
                kind: r.get(1)?,
                label: r.get(2)?,
                target: r.get(3)?,
                count: r.get(4)?,
                last_used: r.get(5)?,
            })
        }) else {
            continue;
        };
        out.extend(rows.filter_map(|r| r.ok()));
    }
    out.sort_by(|a, b| b.last_used.cmp(&a.last_used));
    out.truncate(limit.max(0) as usize);
    out
}


// ------------------------------------------------------------- file hashes --

/// Cached SHA-256 for a path, only when the cached size and modification time
/// still match the values observed on disk.
pub fn get_file_hash(conn: &Connection, path: &str, size: i64, modified: i64) -> Option<String> {
    conn.query_row(
        "SELECT h.sha256 FROM file_hashes h JOIN files f ON f.id = h.file_id
         WHERE f.path = ?1 AND h.size = ?2 AND h.modified = ?3",
        params![path, size, modified],
        |r| r.get(0),
    )
    .optional()
    .ok()
    .flatten()
}

/// Store or refresh the SHA-256 cache entry for an indexed path. Returns an
/// error when the path is not in the index (nothing is cached for unknown
/// files).
pub fn put_file_hash(
    conn: &Connection,
    path: &str,
    size: i64,
    modified: i64,
    sha256: &str,
) -> rusqlite::Result<()> {
    conn.execute(
        "INSERT INTO file_hashes(file_id, size, modified, sha256, hashed_at)
         SELECT id, ?2, ?3, ?4, ?5 FROM files WHERE path = ?1
         ON CONFLICT(file_id) DO UPDATE SET
            size = excluded.size,
            modified = excluded.modified,
            sha256 = excluded.sha256,
            hashed_at = excluded.hashed_at",
        params![path, size, modified, sha256, now_secs()],
    )?;
    Ok(())
}
