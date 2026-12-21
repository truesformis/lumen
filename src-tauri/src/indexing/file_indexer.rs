//! File index operations: root reconciliation and live path updates.

use std::collections::HashSet;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};

use crate::database::repository::{self, FileRecord};
use crate::database::Database;
use crate::indexing::scanner;

pub fn load_exclusions(db: &Database) -> HashSet<String> {
    let mut set = {
        let conn = db.reader();
        scanner::excluded_names(&repository::list_exclusions(&conn))
    };
    // Excluded file types share the same set with a `*.ext` marker so every
    // scan, reconcile and live path check applies them without extra plumbing.
    let search = crate::preferences::load_search_from_db(db);
    for ext in search.excluded_types {
        set.insert(format!("*.{}", ext.to_lowercase()));
    }
    set
}

/// Incrementally reconcile one root against the stored index.
/// Returns (changed, deleted, renamed, total).
pub fn reconcile_root(
    db: &Database,
    root_id: i64,
    root_path: &Path,
    exclusions: &HashSet<String>,
    cancel: &AtomicBool,
) -> Result<(usize, usize, usize, i64), String> {
    if cancel.load(Ordering::Relaxed) {
        return Ok((0, 0, 0, 0));
    }
    {
        let conn = db.writer();
        repository::set_root_status(&conn, root_id, "scanning", Some(repository::now_secs()), None)?;
    }
    let (records, was_cancelled) = scanner::scan_root(root_path, root_id, exclusions, cancel);
    if was_cancelled || cancel.load(Ordering::Relaxed) {
        let conn = db.writer();
        let _ = repository::set_root_status(&conn, root_id, "pending", None, None);
        return Ok((0, 0, 0, 0));
    }
    let total = records.len() as i64;
    // Reconcile takes a short write transaction; searches keep reading the
    // previous consistent snapshot from WAL in the meantime.
    let mut conn = db.writer();
    let result = repository::apply_root_diff(&mut conn, root_id, &records)?;
    repository::set_root_status(
        &conn,
        root_id,
        "ready",
        None,
        Some(repository::now_secs()),
    )?;
    let _ = total;
    Ok(result)
}

/// Apply one live path change (create, modify, delete or rename endpoint).
pub fn apply_live_path(
    db: &Database,
    root_id: i64,
    root_path: &Path,
    path: &Path,
    exclusions: &HashSet<String>,
) -> Result<(), String> {
    // Exclusions apply below the indexed root only: a root can live under a
    // folder whose name happens to be on the exclusion list (for example a
    // test or user folder inside AppData).
    let relative = path.strip_prefix(root_path).unwrap_or(path);
    let excluded = relative.components().any(|component| {
        component
            .as_os_str()
            .to_str()
            .map(|name| exclusions.contains(&name.to_lowercase()))
            .unwrap_or(false)
    });
    if excluded {
        return Ok(());
    }
    let path_text = scanner::normalized(path);
    let conn = db.writer();
    if path.is_dir() {
        let cancel = AtomicBool::new(false);
        let records = scanner::scan_directory(path, root_path, root_id, exclusions, &cancel);
        if !records.iter().any(|r| r.path.eq_ignore_ascii_case(&path_text)) {
            if let Ok(meta) = std::fs::metadata(path) {
                if let Some(rec) = repository::record_from_path(root_id, path, &meta) {
                    let _ = repository::upsert_file(&conn, &rec);
                }
            }
        }
        for rec in &records {
            let _ = repository::upsert_file(&conn, rec);
        }
    } else if path.is_file() {
        if let Ok(meta) = std::fs::metadata(path) {
            if let Some(rec) = repository::record_from_path(root_id, path, &meta) {
                if !scanner::type_excluded(&rec.ext, exclusions) {
                    repository::upsert_file(&conn, &rec)?;
                }
            }
        }
    } else {
        // Gone: remove this file/folder and every indexed descendant.
        repository::delete_file_prefix(&conn, &path_text)?;
    }
    // Keep the root count accurate without a full recount on every event.
    let count: Option<i64> = conn
        .query_row(
            "SELECT COUNT(*) FROM files WHERE root_id = ?1",
            [root_id],
            |r| r.get(0),
        )
        .ok();
    if let Some(count) = count {
        repository::set_root_count(&conn, root_id, count);
    }
    Ok(())
}

pub fn upsert_single(db: &Database, rec: &FileRecord) -> Result<(), String> {
    let conn = db.writer();
    repository::upsert_file(&conn, rec)?;
    Ok(())
}

pub fn remove_single(db: &Database, path: &str) -> Result<(), String> {
    let conn = db.writer();
    repository::delete_file_prefix(&conn, path)
}
