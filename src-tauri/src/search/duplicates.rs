//! Duplicate file finder based on cryptographic (SHA-256) content hashes.
//!
//! Design:
//! - Candidate rows come from the SQLite index (no drive walk): only regular
//!   files whose size is shared by at least two indexed files are considered.
//! - A hash cache (`file_hashes`) stores SHA-256 per path + size + mtime. The
//!   cache is invalidated when the file changes (repository upsert / rename /
//!   scanner metadata updates delete stale rows), and every scan re-validates
//!   size and mtime on disk before trusting a cached hash.
//! - Files larger than the configured cap (at most 1 GiB) are never hashed; at
//!   most [`MAX_HASH_FILES`] files and [`MAX_HASH_BYTES`] total bytes are
//!   hashed per scan. Scanning runs on a blocking worker via `spawn_blocking`
//!   so the UI is never blocked.
//! - Configured `exclude` folders and inaccessible paths are skipped.
//! - Nothing is ever deleted. Grouping is an explicit user action in the UI.

use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

use serde::Serialize;

use crate::database::repository;
use crate::database::Database;
use crate::hashing;

/// Files above this size are never hashed (hard upper bound: 1 GiB).
pub const MAX_HASH_FILE_BYTES: i64 = 1024 * 1024 * 1024;
/// Maximum number of files hashed in one scan.
pub const MAX_HASH_FILES: usize = 4000;
/// Maximum total bytes read for hashing in one scan.
pub const MAX_HASH_BYTES: i64 = 8 * 1024 * 1024 * 1024;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DuplicateFile {
    pub path: String,
    pub name: String,
    pub size: i64,
    pub modified: i64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DuplicateGroup {
    pub hash: String,
    pub size: i64,
    pub files: Vec<DuplicateFile>,
    pub wasted_bytes: i64,
}

#[derive(Debug, Clone, Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct DuplicateScanResult {
    pub groups: Vec<DuplicateGroup>,
    pub scanned_files: usize,
    pub hashed_files: usize,
    pub cache_hits: usize,
    pub skipped_large: usize,
    pub skipped_inaccessible: usize,
    pub truncated: bool,
}

fn normalize_path(path: &Path) -> String {
    let text = path.to_string_lossy().to_string();
    let text = text.strip_prefix(r"\\?\").unwrap_or(&text).to_string();
    text.replace('/', "\\").to_lowercase()
}

fn is_excluded(path: &Path, exclusions: &[String]) -> bool {
    if exclusions.is_empty() {
        return false;
    }
    let normalized = normalize_path(path);
    exclusions.iter().any(|excluded| {
        let prefix = normalize_path(Path::new(excluded));
        let prefix = prefix.trim_end_matches('\\');
        !prefix.is_empty() && (normalized == prefix || normalized.starts_with(&format!("{prefix}\\")))
    })
}

fn disk_meta(path: &Path) -> Option<(i64, i64)> {
    let meta = fs::metadata(path).ok()?;
    if !meta.is_file() {
        return None;
    }
    let modified = meta
        .modified()
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0);
    Some((modified, meta.len() as i64))
}

struct Candidate {
    path: PathBuf,
    size: i64,
}

/// Scan the indexed files for duplicates. `exclusions` are absolute folder
/// prefixes; `max_file_bytes` overrides the default cap (clamped to
/// [`MAX_HASH_FILE_BYTES`]).
pub fn scan(
    db: &Database,
    exclusions: &[String],
    max_file_bytes: Option<i64>,
) -> Result<DuplicateScanResult, String> {
    let mut result = DuplicateScanResult::default();
    let cap = max_file_bytes
        .unwrap_or(MAX_HASH_FILE_BYTES)
        .clamp(1, MAX_HASH_FILE_BYTES);

    // Read candidates from a short-lived reader so no lock is held while
    // hashing files on disk. Empty files are ignored (not useful duplicates).
    let candidates: Vec<Candidate> = {
        let conn = db.reader();
        let mut stmt = conn
            .prepare(
                "SELECT path, size FROM files
                 WHERE kind = 'file' AND size > 0 AND size <= ?1
                   AND size IN (SELECT size FROM files WHERE kind = 'file' AND size > 0
                                GROUP BY size HAVING COUNT(*) > 1)
                 ORDER BY size ASC, path",
            )
            .map_err(|e| e.to_string())?;
        let rows = stmt
            .query_map(rusqlite::params![cap], |row| {
                Ok(Candidate {
                    path: PathBuf::from(row.get::<_, String>(0)?),
                    size: row.get(1)?,
                })
            })
            .map_err(|e| e.to_string())?;
        rows.filter_map(|r| r.ok()).collect()
    };

    let mut selected: Vec<Candidate> = Vec::new();
    let mut total_bytes: i64 = 0;
    for candidate in candidates {
        if selected.len() >= MAX_HASH_FILES || total_bytes + candidate.size > MAX_HASH_BYTES {
            result.truncated = true;
            break;
        }
        if is_excluded(&candidate.path, exclusions) {
            continue;
        }
        total_bytes += candidate.size;
        selected.push(candidate);
    }

    let conn = db.writer();
    let mut by_hash: HashMap<String, Vec<DuplicateFile>> = HashMap::new();
    let mut seen_paths: HashSet<String> = HashSet::new();
    for candidate in selected {
        let Some((disk_modified, disk_size)) = disk_meta(&candidate.path) else {
            result.skipped_inaccessible += 1;
            continue;
        };
        if disk_size > cap {
            result.skipped_large += 1;
            continue;
        }
        if !seen_paths.insert(normalize_path(&candidate.path)) {
            continue;
        }
        result.scanned_files += 1;
        let path_text = candidate.path.to_string_lossy().to_string();
        // Trust the cache only when size and mtime still match the disk.
        let cached =
            repository::get_file_hash(&conn, &path_text, disk_size, disk_modified);
        let hash = if let Some(hash) = cached {
            result.cache_hits += 1;
            hash
        } else {
            let Ok(hash) = hashing::sha256_file(&candidate.path) else {
                result.skipped_inaccessible += 1;
                continue;
            };
            let _ = repository::put_file_hash(&conn, &path_text, disk_size, disk_modified, &hash);
            result.hashed_files += 1;
            hash
        };
        by_hash.entry(hash).or_default().push(DuplicateFile {
            path: path_text,
            name: candidate
                .path
                .file_name()
                .map(|n| n.to_string_lossy().to_string())
                .unwrap_or_default(),
            size: disk_size,
            modified: disk_modified,
        });
    }

    let mut groups: Vec<DuplicateGroup> = by_hash
        .into_iter()
        .filter(|(_, files)| files.len() > 1)
        .map(|(hash, mut files)| {
            files.sort_by(|a, b| a.path.to_lowercase().cmp(&b.path.to_lowercase()));
            let size = files[0].size;
            let wasted_bytes = size.saturating_mul(files.len() as i64 - 1);
            DuplicateGroup {
                hash,
                size,
                files,
                wasted_bytes,
            }
        })
        .collect();
    groups.sort_by(|a, b| {
        b.wasted_bytes
            .cmp(&a.wasted_bytes)
            .then_with(|| a.files[0].name.to_lowercase().cmp(&b.files[0].name.to_lowercase()))
    });
    result.groups = groups;
    Ok(result)
}

/// Load duplicate-finder preferences (excluded folders and size cap) and scan.
pub fn scan_with_prefs(
    db: &Database,
    max_file_bytes: Option<i64>,
) -> Result<DuplicateScanResult, String> {
    let settings = {
        let conn = db.reader();
        crate::preferences::load_search(&conn)
    };
    let cap = max_file_bytes
        .or(Some(settings.duplicate_max_file_mb as i64 * 1024 * 1024))
        .map(|value| value.clamp(1, MAX_HASH_FILE_BYTES));
    scan(db, &settings.duplicate_excludes, cap)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::database::repository::FileRecord;
    use std::io::Write;
    use std::sync::atomic::{AtomicUsize, Ordering};

    static COUNTER: AtomicUsize = AtomicUsize::new(0);

    fn temp_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "lumen-dups-{}-{}-{}",
            name,
            std::process::id(),
            COUNTER.fetch_add(1, Ordering::SeqCst)
        ));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn setup_db(files: &[(&str, &[u8])]) -> (Database, PathBuf) {
        let dir = temp_dir("db");
        let db = Database::open(&dir.join("lumen.db")).unwrap();
        for (name, content) in files {
            let path = dir.join(name);
            let mut f = fs::File::create(&path).unwrap();
            f.write_all(content).unwrap();
            drop(f);
            let meta = fs::metadata(&path).unwrap();
            let modified = meta
                .modified()
                .ok()
                .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                .map(|d| d.as_secs() as i64)
                .unwrap_or(0);
            let record = FileRecord {
                root_id: 0,
                path: path.to_string_lossy().to_string(),
                name: name.to_string(),
                dir: dir.to_string_lossy().to_string(),
                ext: path
                    .extension()
                    .map(|e| e.to_string_lossy().to_lowercase().to_string())
                    .unwrap_or_default(),
                kind: "file".into(),
                category: "other".into(),
                modified,
                size: content.len() as i64,
                created: modified,
                hidden: false,
            };
            repository::upsert_file(&db.writer(), &record).unwrap();
        }
        (db, dir)
    }

    #[test]
    fn groups_only_identical_content() {
        let (db, dir) = setup_db(&[
            ("a.txt", b"same content"),
            ("b.txt", b"same content"),
            ("c.txt", b"different content"),
            ("d.txt", b"same content"),
            ("x.txt", b"unique"),
        ]);
        let result = scan(&db, &[], None).unwrap();
        assert_eq!(result.groups.len(), 1);
        let group = &result.groups[0];
        assert_eq!(group.files.len(), 3);
        assert_eq!(group.size, 12);
        assert!(group.files.iter().any(|f| f.name == "a.txt"));
        assert!(group.files.iter().any(|f| f.name == "b.txt"));
        assert!(group.files.iter().any(|f| f.name == "d.txt"));
        assert!(!group.files.iter().any(|f| f.name == "c.txt"));
        assert_eq!(group.wasted_bytes, 24);
        let second = scan(&db, &[], None).unwrap();
        assert_eq!(second.cache_hits, 3);
        assert_eq!(second.hashed_files, 0);
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn excludes_folders_and_invalidates_changed_content() {
        let (db, dir) = setup_db(&[("a.txt", b"same content"), ("b.txt", b"same content")]);
        let excluded = scan(&db, &[dir.to_string_lossy().to_string()], None).unwrap();
        assert!(excluded.groups.is_empty());
        assert_eq!(excluded.scanned_files, 0);

        // Modify b.txt: cache must be invalidated by the repository update
        // and by the disk mtime/size validation.
        let path_b = dir.join("b.txt");
        let content = b"DIFFERENT!!!";
        fs::write(&path_b, content).unwrap();
        std::thread::sleep(std::time::Duration::from_millis(1100));
        let meta = fs::metadata(&path_b).unwrap();
        let modified = meta
            .modified()
            .ok()
            .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
            .map(|d| d.as_secs() as i64)
            .unwrap_or(0);
        let record = FileRecord {
            root_id: 0,
            path: path_b.to_string_lossy().to_string(),
            name: "b.txt".into(),
            dir: dir.to_string_lossy().to_string(),
            ext: "txt".into(),
            kind: "file".into(),
            category: "other".into(),
            modified,
            size: content.len() as i64,
            created: modified,
            hidden: false,
        };
        repository::upsert_file(&db.writer(), &record).unwrap();
        let after = scan(&db, &[], None).unwrap();
        assert!(after.groups.is_empty());
        assert_eq!(after.hashed_files, 2);

        // Rewrite identical content again -> duplicate group returns.
        fs::write(&path_b, b"same content").unwrap();
        let restored = scan(&db, &[], None).unwrap();
        assert_eq!(restored.groups.len(), 1);
        assert_eq!(restored.groups[0].files.len(), 2);
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn respects_size_cap_and_skips_missing_files() {
        let big = vec![b'x'; 64];
        let (db, dir) = setup_db(&[("a.bin", &big), ("b.bin", &big)]);
        let result = scan(&db, &[], Some(16)).unwrap();
        assert!(result.groups.is_empty());
        assert_eq!(result.scanned_files, 0);
        fs::remove_file(dir.join("b.bin")).unwrap();
        let missing = scan(&db, &[], None).unwrap();
        assert!(missing.groups.is_empty());
        assert_eq!(missing.skipped_inaccessible, 1);
        let _ = fs::remove_dir_all(dir);
    }
}
