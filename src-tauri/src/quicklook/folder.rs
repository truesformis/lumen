//! Folder previews. Counts and total size come from the existing SQLite index
//! with a shallow directory scan as fallback; nested trees are never walked on
//! disk.

use std::fs;
use std::path::Path;

use super::{cancelled, map_io_error, FolderPreviewItem, PreviewData, QuickLookError};
use crate::database::Database;

const MAX_ITEMS: usize = 6;
const MAX_SCAN_ENTRIES: usize = 500;

fn escape_like(text: &str) -> String {
    let mut out = String::with_capacity(text.len() + 8);
    for ch in text.chars() {
        if matches!(ch, '\\' | '%' | '_') {
            out.push('\\');
        }
        out.push(ch);
    }
    out
}

pub fn build(
    db: &Database,
    indexed_path: &str,
    canonical: &Path,
    cancel: &dyn Fn() -> bool,
) -> Result<PreviewData, QuickLookError> {
    if cancel() {
        return Err(cancelled());
    }

    let dir_lower = indexed_path.to_lowercase();
    let prefix = format!(
        "{}%",
        escape_like(&format!("{}\\", indexed_path.trim_end_matches('\\')))
    );

    let mut file_count = 0u32;
    let mut folder_count = 0u32;
    let mut total_files = 0u32;
    let mut total_folders = 0u32;
    let mut total_size = 0u64;
    let mut items: Vec<FolderPreviewItem> = Vec::new();

    {
        let conn = db.reader();
        if let Ok(mut stmt) = conn
            .prepare("SELECT kind, COUNT(*) FROM files WHERE dir_lower = ?1 GROUP BY kind")
        {
            if let Ok(rows) = stmt.query_map([&dir_lower], |row| {
                Ok((row.get::<_, String>(0)?, row.get::<_, i64>(1)?))
            }) {
                for (kind, count) in rows.flatten() {
                    match kind.as_str() {
                        "folder" => folder_count = count.max(0) as u32,
                        "file" => file_count = count.max(0) as u32,
                        _ => {}
                    }
                }
            }
        }
        if let Ok(mut stmt) = conn.prepare(
            "SELECT kind, COUNT(*), COALESCE(SUM(size), 0) FROM files
             WHERE path LIKE ?1 ESCAPE '\\' GROUP BY kind",
        ) {
            if let Ok(rows) = stmt.query_map([&prefix], |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, i64>(1)?,
                    row.get::<_, i64>(2)?,
                ))
            }) {
                for (kind, count, sum) in rows.flatten() {
                    match kind.as_str() {
                        "folder" => total_folders = count.max(0) as u32,
                        "file" => {
                            total_files = count.max(0) as u32;
                            total_size = sum.max(0) as u64;
                        }
                        _ => {}
                    }
                }
            }
        }
        if let Ok(mut stmt) = conn.prepare(
            "SELECT name, kind, ext, size, category FROM files
             WHERE dir_lower = ?1
             ORDER BY CASE kind WHEN 'folder' THEN 0 ELSE 1 END, name_lower
             LIMIT ?2",
        ) {
            if let Ok(rows) = stmt.query_map(rusqlite::params![&dir_lower, MAX_ITEMS as i64], |row| {
                Ok(FolderPreviewItem {
                    name: row.get(0)?,
                    kind: row.get(1)?,
                    extension: row.get(2)?,
                    size: row.get::<_, i64>(3)?.max(0) as u64,
                    category: row.get(4)?,
                })
            }) {
                items = rows.flatten().collect();
            }
        };
    }

    let mut contents_limited = (file_count as usize + folder_count as usize) > items.len();
    if total_files == 0 && file_count > 0 {
        total_files = file_count;
    }
    if total_folders == 0 && folder_count > 0 {
        total_folders = folder_count;
    }

    if file_count == 0 && folder_count == 0 {
        // The index has not seen this folder's children yet: read only the
        // direct entries, capped, so an enormous directory stays cheap.
        let folder_name = indexed_path
            .rsplit(['\\', '/'])
            .next()
            .unwrap_or(indexed_path);
        let entries = match fs::read_dir(canonical) {
            Ok(entries) => entries,
            Err(error) => return Err(map_io_error(&error, folder_name)),
        };
        let mut scanned_files = 0u32;
        let mut scanned_folders = 0u32;
        let mut scanned_size = 0u64;
        let mut candidates: Vec<(bool, String, String, u64, String)> = Vec::new();
        let mut seen = 0usize;
        for entry in entries.flatten() {
            seen += 1;
            if seen > MAX_SCAN_ENTRIES {
                contents_limited = true;
                break;
            }
            if seen % 50 == 0 && cancel() {
                return Err(cancelled());
            }
            let Ok(file_type) = entry.file_type() else {
                continue;
            };
            let is_dir = file_type.is_dir();
            let name = entry.file_name().to_string_lossy().to_string();
            let extension = if is_dir {
                String::new()
            } else {
                Path::new(&name)
                    .extension()
                    .map(|ext| ext.to_string_lossy().to_lowercase())
                    .unwrap_or_default()
            };
            let size = if is_dir {
                0
            } else {
                entry.metadata().map(|meta| meta.len()).unwrap_or(0)
            };
            if is_dir {
                scanned_folders += 1;
            } else {
                scanned_files += 1;
                scanned_size = scanned_size.saturating_add(size);
            }
            let category = if is_dir {
                "folder".to_string()
            } else {
                crate::search::query_parser::file_category(&extension).to_string()
            };
            candidates.push((is_dir, name, extension, size, category));
        }
        candidates.sort_by(|a, b| {
            b.0.cmp(&a.0)
                .then_with(|| a.1.to_lowercase().cmp(&b.1.to_lowercase()))
        });
        if candidates.len() > MAX_ITEMS {
            contents_limited = true;
        }
        items = candidates
            .into_iter()
            .take(MAX_ITEMS)
            .map(|(is_dir, name, extension, size, category)| FolderPreviewItem {
                name,
                kind: if is_dir { "folder".into() } else { "file".into() },
                extension,
                size,
                category,
            })
            .collect();
        file_count = scanned_files;
        folder_count = scanned_folders;
        total_files = scanned_files;
        total_folders = scanned_folders;
        total_size = scanned_size;
    }

    Ok(PreviewData::Folder {
        file_count,
        folder_count,
        total_files,
        total_folders,
        total_size,
        items,
        contents_limited,
    })
}
