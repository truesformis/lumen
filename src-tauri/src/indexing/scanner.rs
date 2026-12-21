//! Recursive folder scanner with exclusion checks and cancellation.

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use crate::database::repository::{self, strip_verbatim, FileRecord};

/// File-type exclusions are stored in the same set with a `*.ext` marker, so
/// folder-name lookups never collide with them (Windows names cannot contain
/// `*`). `ext` is matched case-insensitively without the leading dot.
pub fn type_excluded(ext: &str, exclusions: &HashSet<String>) -> bool {
    let normalized = ext.trim().trim_start_matches('.').to_lowercase();
    !normalized.is_empty() && exclusions.contains(&format!("*.{normalized}"))
}

fn root_is_excluded(path: &Path, root: &Path, exclusions: &HashSet<String>) -> bool {
    // Only inspect components below the root, so choosing a folder that lives
    // under a normally excluded name (for example a custom "build" folder)
    // remains possible.
    let relative = path.strip_prefix(root).unwrap_or(path);
    relative.components().any(|c| {
        let name = c.as_os_str().to_string_lossy().to_lowercase();
        exclusions.contains(&name)
    })
}

pub fn scan_directory(
    dir: &Path,
    root: &Path,
    root_id: i64,
    exclusions: &HashSet<String>,
    cancel: &AtomicBool,
) -> Vec<FileRecord> {
    let mut records = Vec::new();
    let mut stack: Vec<PathBuf> = vec![dir.to_path_buf()];
    let mut visited = 0usize;
    while let Some(current) = stack.pop() {
        if cancel.load(Ordering::Relaxed) {
            break;
        }
        let Ok(entries) = std::fs::read_dir(&current) else { continue };
        for entry in entries.flatten() {
            if cancel.load(Ordering::Relaxed) {
                break;
            }
            let path = entry.path();
            let Ok(file_type) = entry.file_type() else { continue };
            if file_type.is_symlink() {
                continue;
            }
            if root_is_excluded(&path, root, exclusions) {
                continue;
            }
            let Ok(meta) = entry.metadata() else { continue };
            if let Some(rec) = repository::record_from_path(root_id, &path, &meta) {
                let skip = rec.kind != "folder" && type_excluded(&rec.ext, exclusions);
                if !skip {
                    records.push(rec);
                }
            }
            if file_type.is_dir() {
                stack.push(path);
            }
            visited += 1;
            if visited % 100 == 0 {
                // Be gentle with disk and CPU during large first scans;
                // the worker thread also runs below normal priority.
                std::thread::sleep(Duration::from_millis(3));
            }
            if visited % 500 == 0 {
                std::thread::sleep(Duration::from_millis(5));
            }
            if records.len() > 300_000 {
                return records;
            }
        }
    }
    records
}

/// Scan a root recursively and return all entries plus whether it was cancelled.
pub fn scan_root(
    root_path: &Path,
    root_id: i64,
    exclusions: &HashSet<String>,
    cancel: &AtomicBool,
) -> (Vec<FileRecord>, bool) {
    if !root_path.is_dir() {
        return (Vec::new(), false);
    }
    let records = scan_directory(root_path, root_path, root_id, exclusions, cancel);
    (records, cancel.load(Ordering::Relaxed))
}

pub fn excluded_names(paths: &[String]) -> HashSet<String> {
    paths.iter().map(|p| p.to_lowercase()).collect()
}

pub fn normalized(path: &Path) -> String {
    strip_verbatim(&path.to_string_lossy())
}
