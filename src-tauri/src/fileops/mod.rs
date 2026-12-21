//! Safe local file operations for search results.
//!
//! The frontend never supplies trusted filesystem paths: every operation
//! resolves the requested item through the SQLite index, canonicalizes it and
//! checks that it is inside one of Lumen's indexed roots. Destructive actions
//! refuse roots themselves and never silently overwrite existing items.

use std::ffi::OsStr;
use std::fs::{self, File, OpenOptions};
use std::io::{self, BufReader};
use std::path::{Component, Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use rusqlite::OptionalExtension;

use crate::database::repository::{self, strip_verbatim};
use crate::database::Database;
use crate::indexing::{file_indexer, IndexManager};
use crate::system;

const MAX_ZIP_ENTRIES: usize = 50_000;
const MAX_ZIP_UNCOMPRESSED_BYTES: u64 = 8 * 1024 * 1024 * 1024;

#[derive(Debug, Clone)]
pub struct OpOutcome {
    pub info: String,
    pub new_path: Option<String>,
    pub paths: Vec<String>,
}

impl OpOutcome {
    fn message(info: impl Into<String>) -> Self {
        Self {
            info: info.into(),
            new_path: None,
            paths: Vec::new(),
        }
    }
}

#[derive(Debug, Clone)]
pub struct IndexedItem {
    /// Path exactly as stored in SQLite (display form, no `\\?\` prefix).
    pub stored_path: String,
    /// Canonical filesystem path. Safe for filesystem calls and long paths.
    pub canonical: PathBuf,
    /// Canonical path without the Windows verbatim prefix, for display and
    /// watcher events.
    pub display_path: PathBuf,
    pub is_dir: bool,
    pub is_root: bool,
    pub root_id: Option<i64>,
}

struct RootEntry {
    id: i64,
    canonical: PathBuf,
    display: PathBuf,
}

fn io_error(action: &str, error: io::Error) -> String {
    match error.kind() {
        io::ErrorKind::NotFound => "The item no longer exists on disk.".to_string(),
        io::ErrorKind::PermissionDenied => {
            format!("Lumen does not have permission to {action} this item.")
        }
        io::ErrorKind::AlreadyExists => {
            "An item with that name already exists in this folder.".to_string()
        }
        _ => {
            let code = error.raw_os_error().unwrap_or(0);
            match code {
                32 | 33 => format!("The item is in use by another application and cannot be changed."),
                112 => "The disk is full. Free some space and try again.".to_string(),
                _ => format!("Could not {action} this item: {error}"),
            }
        }
    }
}

fn normalize(path: &Path) -> String {
    let text = strip_verbatim(&path.to_string_lossy())
        .replace('/', "\\")
        .trim_end_matches('\\')
        .to_lowercase();
    text
}

fn display_path(path: &Path) -> PathBuf {
    PathBuf::from(strip_verbatim(&path.to_string_lossy()))
}

fn same_path(a: &Path, b: &Path) -> bool {
    let left = normalize(a);
    let right = normalize(b);
    !left.is_empty() && left == right
}

fn path_inside(canonical: &Path, root: &Path) -> bool {
    let target = normalize(canonical);
    let root_text = normalize(root);
    if target.is_empty() || root_text.is_empty() {
        return false;
    }
    target == root_text || target.starts_with(&format!("{root_text}\\"))
}

fn root_entries(conn: &rusqlite::Connection) -> Vec<RootEntry> {
    repository::list_roots(conn)
        .into_iter()
        .filter_map(|root| {
            let canonical = fs::canonicalize(&root.path).ok()?;
            Some(RootEntry {
                id: root.id,
                canonical,
                display: PathBuf::from(&root.path),
            })
        })
        .collect()
}

/// Check that a raw path shape is acceptable before any filesystem call.
/// Relative paths, parent traversal components, NUL bytes and empty strings
/// are rejected.
pub fn validate_raw_path_shape(path: &str) -> Result<(), String> {
    if path.is_empty() || path.contains('\0') || path.trim().is_empty() {
        return Err("The item path is not valid.".into());
    }
    let raw = Path::new(path);
    if !raw.is_absolute() {
        return Err("The item path must be an absolute path.".into());
    }
    if raw
        .components()
        .any(|component| matches!(component, Component::ParentDir | Component::CurDir))
    {
        return Err("The item path contains an invalid component.".into());
    }
    Ok(())
}

/// Resolve a result against the SQLite index and indexed roots. The stored
/// path from the database is used for all subsequent work, not the raw input.
pub fn resolve_indexed_item(db: &Database, requested: &str) -> Result<IndexedItem, String> {
    validate_raw_path_shape(requested)?;
    let (stored_path, roots) = {
        let conn = db.reader();
        let roots = root_entries(&conn);
        let row: Option<String> = conn
            .query_row(
                "SELECT path FROM files WHERE path = ?1",
                [requested],
                |row| row.get(0),
            )
            .optional()
            .map_err(|e| e.to_string())?;
        let Some(stored_path) = row else {
            return Err("This item is not in Lumen's index.".into());
        };
        (stored_path, roots)
    };

    let canonical = fs::canonicalize(&stored_path).map_err(|error| io_error("find", error))?;
    let meta = fs::metadata(&canonical).map_err(|error| io_error("read", error))?;
    let inside = roots.iter().any(|root| path_inside(&canonical, &root.canonical));
    if !inside {
        return Err("Lumen can only manage items inside its indexed folders.".into());
    }
    let is_root = roots.iter().any(|root| same_path(&canonical, &root.canonical));
    let owner = roots
        .iter()
        .filter(|root| path_inside(&canonical, &root.canonical))
        .max_by_key(|root| normalize(&root.canonical).len());
    Ok(IndexedItem {
        display_path: display_path(&canonical),
        stored_path,
        canonical,
        is_dir: meta.is_dir(),
        is_root,
        root_id: owner.map(|root| root.id),
    })
}

fn load_roots(db: &Database) -> Vec<RootEntry> {
    let conn = db.reader();
    root_entries(&conn)
}

/// Synchronize the SQLite index for changed paths immediately and notify the
/// index worker so the watcher/status pipeline follows the same state.
pub fn sync_paths(db: &Database, manager: Option<&IndexManager>, paths: &[PathBuf]) {
    let exclusions = file_indexer::load_exclusions(db);
    let root_list = {
        let conn = db.reader();
        repository::list_roots(&conn)
    };
    for path in paths {
        let display = display_path(path);
        let owner = root_list
            .iter()
            .filter_map(|root| {
                let root_path = PathBuf::from(&root.path);
                let canonical = fs::canonicalize(&root_path).unwrap_or_else(|_| root_path.clone());
                let matches = path_inside(&display, &canonical) || path_inside(&display, &root_path);
                matches.then_some((root.id, root_path))
            })
            .max_by_key(|(_, root_path)| normalize(root_path).len());
        if let Some((root_id, root_path)) = owner {
            let _ = file_indexer::apply_live_path(db, root_id, &root_path, &display, &exclusions);
        }
        if let Some(manager) = manager {
            manager.path_changed(display);
        }
    }
}

/// Validate a new file or folder name for Windows.
pub fn validate_file_name(name: &str) -> Result<(), String> {
    if name.is_empty() || name.trim().is_empty() {
        return Err("The name cannot be empty.".into());
    }
    if name == "." || name == ".." {
        return Err("That name is not valid.".into());
    }
    if name.chars().any(|c| (c as u32) < 0x20 || c == '\0') {
        return Err("That name contains control characters Windows does not allow.".into());
    }
    if name.contains(['\\', '/', ':', '*', '?', '"', '<', '>', '|']) {
        return Err("That name contains characters Windows does not allow.".into());
    }
    if name.ends_with(' ') || name.ends_with('.') {
        return Err("Windows names cannot end with a space or a period.".into());
    }
    if name.encode_utf16().count() > 255 {
        return Err("That name is too long.".into());
    }
    let stem = name
        .split('.')
        .next()
        .unwrap_or(name)
        .trim_end()
        .to_uppercase();
    let reserved = matches!(stem.as_str(), "CON" | "PRN" | "AUX" | "NUL")
        || ((stem.starts_with("COM") || stem.starts_with("LPT"))
            && stem.len() == 4
            && stem.as_bytes()[3].is_ascii_digit()
            && stem.as_bytes()[3] != b'0');
    if reserved {
        return Err("That name is reserved by Windows.".into());
    }
    Ok(())
}

fn utf16_len(text: &str) -> usize {
    text.encode_utf16().count()
}

fn truncate_utf16(text: &str, max_units: usize) -> String {
    let mut out = String::new();
    let mut used = 0usize;
    for ch in text.chars() {
        let len = ch.len_utf16();
        if used + len > max_units {
            break;
        }
        out.push(ch);
        used += len;
    }
    out
}

fn base_and_extension(name: &str, is_dir: bool) -> (String, String) {
    if is_dir {
        return (name.to_string(), String::new());
    }
    let path = Path::new(name);
    let stem = path
        .file_stem()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_else(|| name.to_string());
    let ext = path
        .extension()
        .map(|e| format!(".{}", e.to_string_lossy()))
        .unwrap_or_default();
    (stem, ext)
}

fn choose_unique_name(
    parent_canonical: &Path,
    parent_display: &Path,
    stem: &str,
    extension: &str,
    suffix_mode: UniqueSuffix,
) -> Result<(PathBuf, PathBuf), String> {
    for attempt in 1..=10_000u32 {
        let suffix = match (suffix_mode, attempt) {
            (UniqueSuffix::Copy, 1) => " - Copy".to_string(),
            (UniqueSuffix::Copy, n) => format!(" - Copy ({n})"),
            (UniqueSuffix::Plain, 1) => String::new(),
            (UniqueSuffix::Plain, n) => format!(" ({n})"),
        };
        let max_stem = 255usize
            .saturating_sub(utf16_len(&suffix) + utf16_len(extension));
        let trimmed = truncate_utf16(stem, max_stem);
        let candidate_name = format!("{trimmed}{suffix}{extension}");
        let candidate_canonical = parent_canonical.join(&candidate_name);
        if fs::symlink_metadata(&candidate_canonical).is_err() {
            return Ok((
                candidate_canonical,
                parent_display.join(&candidate_name),
            ));
        }
    }
    Err("Could not find an available name in this folder.".into())
}

#[derive(Clone, Copy)]
enum UniqueSuffix {
    Copy,
    Plain,
}

fn copy_file_exclusive(source: &Path, target: &Path) -> Result<(), String> {
    let mut input = File::open(source).map_err(|e| io_error("copy", e))?;
    let mut output = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(target)
        .map_err(|e| io_error("copy", e))?;
    if let Err(error) = io::copy(&mut input, &mut output) {
        drop(output);
        let _ = fs::remove_file(target);
        return Err(io_error("copy", error));
    }
    if let Ok(meta) = fs::metadata(source) {
        let _ = fs::set_permissions(target, meta.permissions());
    }
    Ok(())
}

fn copy_tree(source: &Path, target: &Path) -> Result<(), String> {
    fs::create_dir(target).map_err(|e| io_error("copy", e))?;
    let result = (|| -> Result<(), String> {
        let entries = fs::read_dir(source).map_err(|e| io_error("read", e))?;
        for entry in entries {
            let entry = entry.map_err(|e| io_error("read", e))?;
            let path = entry.path();
            let meta = fs::symlink_metadata(&path).map_err(|e| io_error("read", e))?;
            if meta.file_type().is_symlink() {
                continue;
            }
            let destination = target.join(entry.file_name());
            if meta.is_dir() {
                copy_tree(&path, &destination)?;
            } else if meta.is_file() {
                copy_file_exclusive(&path, &destination)?;
            }
        }
        Ok(())
    })();
    if result.is_err() {
        let _ = fs::remove_dir_all(target);
    }
    result
}

fn remove_tree_or_file(path: &Path) -> Result<(), String> {
    let meta = fs::symlink_metadata(path).map_err(|e| io_error("delete", e))?;
    if meta.file_type().is_dir() && !meta.file_type().is_symlink() {
        fs::remove_dir_all(path).map_err(|e| io_error("delete", e))
    } else {
        fs::remove_file(path).map_err(|e| io_error("delete", e))
    }
}

fn escape_like(text: &str) -> String {
    text.replace('\\', "\\\\")
        .replace('%', "\\%")
        .replace('_', "\\_")
}

fn delete_usage_prefix(conn: &rusqlite::Connection, path: &str) {
    let escaped = escape_like(&path.to_lowercase());
    let _ = conn.execute(
        "DELETE FROM usage WHERE item_key = ?1 OR item_key LIKE ?2 ESCAPE '\\'",
        rusqlite::params![
            format!("file:{}", path.to_lowercase()),
            format!("file:{escaped}\\\\%"),
        ],
    );
}

fn parent_display(item: &IndexedItem) -> Result<PathBuf, String> {
    Path::new(&item.stored_path)
        .parent()
        .map(Path::to_path_buf)
        .filter(|parent| !parent.as_os_str().is_empty())
        .ok_or_else(|| "The item has no containing folder.".to_string())
}

fn ensure_not_root(item: &IndexedItem) -> Result<(), String> {
    if item.is_root {
        return Err("Lumen does not change indexed root folders.".into());
    }
    Ok(())
}

/// Rename an indexed file or folder. The new name is validated and collisions
/// fail without touching the existing item. Case-only renames are supported.
pub fn rename_indexed(
    db: &Database,
    manager: Option<&IndexManager>,
    requested: &str,
    new_name: &str,
) -> Result<OpOutcome, String> {
    let item = resolve_indexed_item(db, requested)?;
    ensure_not_root(&item)?;
    validate_file_name(new_name)?;
    let old_display = item.display_path.clone();
    let parent_canonical = old_display
        .parent()
        .ok_or_else(|| "This item cannot be renamed.".to_string())?;
    let parent_canonical = fs::canonicalize(parent_canonical).map_err(|e| io_error("rename", e))?;
    let parent_display = parent_display(&item)?;
    let new_display = parent_display.join(new_name);
    let new_canonical = parent_canonical.join(new_name);
    let old_norm = normalize(&old_display);
    let new_norm = normalize(&new_display);
    if old_norm == new_norm && item.stored_path != new_display.to_string_lossy() {
        // Case-only rename: allow the same file, probe the real target path.
    } else if old_norm == new_norm {
        return Err("The item already has that name.".into());
    }
    if fs::symlink_metadata(&new_canonical).is_ok() && old_norm != new_norm {
        return Err("An item with that name already exists in this folder.".into());
    }

    let mut result = fs::rename(&item.canonical, &new_canonical);
    if result.is_err() && old_norm == new_norm {
        // Windows may refuse a direct case-only rename. Rename through a
        // temporary sibling and roll back if the second step fails.
        let temp_name = format!(
            ".lumen-rename-{}-{}.tmp",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        );
        let temp_canonical = parent_canonical.join(&temp_name);
        if fs::rename(&item.canonical, &temp_canonical).is_ok() {
            match fs::rename(&temp_canonical, &new_canonical) {
                Ok(()) => result = Ok(()),
                Err(error) => {
                    let _ = fs::rename(&temp_canonical, &item.canonical);
                    result = Err(error);
                }
            }
        }
    }
    result.map_err(|e| io_error("rename", e))?;

    let new_display_text = strip_verbatim(&new_display.to_string_lossy());
    let old_stored = item.stored_path.clone();
    let db_result = {
        let conn = db.writer();
        repository::rename_file_path(&conn, &old_stored, &new_display_text)
    };
    if let Err(error) = db_result {
        crate::elog!("lumen: rename index update failed: {error}");
    }
    sync_paths(db, manager, &[old_display.clone(), new_display.clone()]);
    Ok(OpOutcome {
        info: format!("Renamed to “{new_name}”."),
        new_path: Some(new_display_text),
        paths: vec![],
    })
}

/// Delete an indexed item to the Recycle Bin, or permanently when explicitly
/// requested and confirmed. Root folders are always protected.
pub fn delete_indexed(
    db: &Database,
    manager: Option<&IndexManager>,
    requested: &str,
    permanent: bool,
    confirmed: bool,
) -> Result<OpOutcome, String> {
    let item = resolve_indexed_item(db, requested)?;
    ensure_not_root(&item)?;
    if !confirmed {
        return Err("Deletion needs explicit confirmation.".into());
    }
    if permanent {
        remove_tree_or_file(&item.canonical)?;
    } else {
        system::recycle_path(&item.stored_path)
            .map_err(|e| format!("Could not move the item to the Recycle Bin: {e}"))?;
    }
    {
        let conn = db.writer();
        let _ = repository::delete_file_prefix(&conn, &item.stored_path);
        delete_usage_prefix(&conn, &item.stored_path);
    }
    sync_paths(db, manager, &[item.display_path.clone()]);
    Ok(OpOutcome::message(if permanent {
        "Deleted permanently."
    } else {
        "Moved to the Recycle Bin."
    }))
}

/// Copy or cut one indexed item to the Windows clipboard as a file reference.
pub fn copy_clipboard(
    db: &Database,
    requested: &str,
    cut: bool,
) -> Result<OpOutcome, String> {
    let item = resolve_indexed_item(db, requested)?;
    ensure_not_root(&item)?;
    system::copy_files_to_clipboard(&[item.stored_path.clone()], cut)?;
    Ok(OpOutcome::message(if cut {
        "Cut to clipboard."
    } else {
        "Copied to clipboard."
    }))
}

pub fn clipboard_has_files() -> bool {
    system::read_clipboard_files()
        .map(|files| !files.paths.is_empty())
        .unwrap_or(false)
}

fn paste_one(
    db: &Database,
    manager: Option<&IndexManager>,
    roots: &[RootEntry],
    destination_canonical: &Path,
    destination_display: &Path,
    source: &Path,
    cut: bool,
) -> Result<Option<(String, PathBuf)>, String> {
    validate_raw_path_shape(&source.to_string_lossy())?;
    let source_canonical = fs::canonicalize(source).map_err(|e| io_error("paste", e))?;
    let meta = fs::metadata(&source_canonical).map_err(|e| io_error("paste", e))?;
    if roots.iter().any(|root| same_path(&source_canonical, &root.canonical)) {
        return Err(format!(
            "“{}” is an indexed root folder and cannot be pasted.",
            source.file_name().map(|n| n.to_string_lossy()).unwrap_or_default()
        ));
    }
    let source_name = source
        .file_name()
        .map(|name| name.to_string_lossy().to_string())
        .filter(|name| !name.is_empty())
        .ok_or_else(|| "A clipboard item has no name.".to_string())?;
    let source_display = display_path(&source_canonical);
    let source_parent = source_display
        .parent()
        .map(Path::to_path_buf)
        .unwrap_or_default();
    if meta.is_dir()
        && (same_path(&source_canonical, destination_canonical)
            || path_inside(destination_canonical, &source_canonical))
    {
        return Err(format!(
            "The folder “{source_name}” cannot be pasted inside itself."
        ));
    }
    let same_folder = same_path(&source_canonical, destination_canonical)
        || same_path(&source_parent, destination_canonical);
    let target_canonical = destination_canonical.join(&source_name);
    let exists = fs::symlink_metadata(&target_canonical).is_ok();
    let (target_canonical, target_display) = if exists {
        if cut {
            if same_folder {
                return Ok(None);
            }
            return Err(format!(
                "An item named “{source_name}” already exists in that folder."
            ));
        }
        let (stem, extension) = base_and_extension(&source_name, meta.is_dir());
        let (canonical, display) = choose_unique_name(
            destination_canonical,
            destination_display,
            &stem,
            &extension,
            UniqueSuffix::Copy,
        )?;
        (canonical, display)
    } else {
        (target_canonical, destination_display.join(&source_name))
    };

    if cut {
        let mut result = fs::rename(&source_canonical, &target_canonical);
        if result.is_err() {
            // Cross-volume move: copy the tree to a new target, then remove
            // the original only after the copy succeeds.
            let copy_result = if meta.is_dir() {
                copy_tree(&source_canonical, &target_canonical)
            } else {
                copy_file_exclusive(&source_canonical, &target_canonical)
            };
            match copy_result {
                Ok(()) => {
                    if let Err(error) = remove_tree_or_file(&source_canonical) {
                        let _ = remove_tree_or_file(&target_canonical);
                        return Err(format!("Could not move this item: {error}"));
                    }
                    result = Ok(());
                }
                Err(error) => return Err(error),
            }
        }
        result.map_err(|e| io_error("move", e))?;
        sync_paths(db, manager, &[source_display, target_display.clone()]);
    } else {
        if meta.is_dir() {
            copy_tree(&source_canonical, &target_canonical)?;
        } else {
            copy_file_exclusive(&source_canonical, &target_canonical)?;
        }
        sync_paths(db, manager, &[target_display.clone()]);
    }
    let target_text = strip_verbatim(&target_display.to_string_lossy());
    Ok(Some((target_text, target_display)))
}

/// Paste file references from the Windows clipboard into the selected folder
/// (or the containing folder of a selected file). Existing files are never
/// overwritten: copied items get a unique " - Copy" name and moves fail with a
/// clear collision message.
pub fn paste_items(
    db: &Database,
    manager: Option<&IndexManager>,
    selected_path: &str,
) -> Result<OpOutcome, String> {
    let selected = resolve_indexed_item(db, selected_path)?;
    let roots = load_roots(db);
    let directory_display = if selected.is_dir {
        selected.display_path.clone()
    } else {
        parent_display(&selected)?
    };
    let directory_canonical =
        fs::canonicalize(&directory_display).map_err(|e| io_error("paste", e))?;
    if !roots
        .iter()
        .any(|root| path_inside(&directory_canonical, &root.canonical))
    {
        return Err("Lumen can only paste items inside its indexed folders.".into());
    }
    let clipboard = system::read_clipboard_files()?;
    if clipboard.paths.is_empty() {
        return Err("The clipboard has no files to paste.".into());
    }
    let mut pasted: Vec<String> = Vec::new();
    let mut errors: Vec<String> = Vec::new();
    for source in &clipboard.paths {
        match paste_one(
            db,
            manager,
            &roots,
            &directory_canonical,
            &directory_display,
            source,
            clipboard.cut,
        ) {
            Ok(Some((text, _path))) => pasted.push(text),
            Ok(None) => {}
            Err(error) => errors.push(error),
        }
    }
    if pasted.is_empty() && !errors.is_empty() {
        return Err(errors.join(" "));
    }
    if pasted.is_empty() {
        return Err("The items are already in that folder.".into());
    }
    let mut info = if clipboard.cut {
        format!("Moved {} item{}.", pasted.len(), if pasted.len() == 1 { "" } else { "s" })
    } else {
        format!("Pasted {} item{}.", pasted.len(), if pasted.len() == 1 { "" } else { "s" })
    };
    if !errors.is_empty() {
        info.push(' ');
        info.push_str(&errors.join(" "));
    }
    Ok(OpOutcome {
        info,
        new_path: pasted.first().cloned(),
        paths: pasted,
    })
}

/// Create a duplicate in the same folder using a unique " - Copy" name.
pub fn duplicate_item(
    db: &Database,
    manager: Option<&IndexManager>,
    requested: &str,
) -> Result<OpOutcome, String> {
    let item = resolve_indexed_item(db, requested)?;
    ensure_not_root(&item)?;
    let parent_display = parent_display(&item)?;
    let parent_canonical = fs::canonicalize(&parent_display).map_err(|e| io_error("duplicate", e))?;
    let name = Path::new(&item.stored_path)
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .ok_or_else(|| "This item cannot be duplicated.".to_string())?;
    let (stem, extension) = base_and_extension(&name, item.is_dir);
    let (target_canonical, target_display) = choose_unique_name(
        &parent_canonical,
        &parent_display,
        &stem,
        &extension,
        UniqueSuffix::Copy,
    )?;
    if item.is_dir {
        copy_tree(&item.canonical, &target_canonical)?;
    } else {
        copy_file_exclusive(&item.canonical, &target_canonical)?;
    }
    sync_paths(db, manager, &[target_display.clone()]);
    let target_text = strip_verbatim(&target_display.to_string_lossy());
    Ok(OpOutcome {
        info: format!(
            "Duplicated as “{}”.",
            target_display
                .file_name()
                .map(|n| n.to_string_lossy().to_string())
                .unwrap_or_default()
        ),
        new_path: Some(target_text),
        paths: vec![],
    })
}

/// Create a Windows `.lnk` shortcut next to the selected item.
pub fn create_shortcut_item(
    db: &Database,
    manager: Option<&IndexManager>,
    requested: &str,
) -> Result<OpOutcome, String> {
    let item = resolve_indexed_item(db, requested)?;
    ensure_not_root(&item)?;
    let parent_display = parent_display(&item)?;
    let parent_canonical = fs::canonicalize(&parent_display).map_err(|e| io_error("create shortcut", e))?;
    let name = Path::new(&item.stored_path)
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .ok_or_else(|| "This item cannot have a shortcut.".to_string())?;
    let (base, _) = base_and_extension(&name, item.is_dir);
    let stem = format!("{base} - Shortcut");
    let (_target_canonical, target_display) = choose_unique_name(
        &parent_canonical,
        &parent_display,
        &stem,
        ".lnk",
        UniqueSuffix::Plain,
    )?;
    let target_text = strip_verbatim(&item.display_path.to_string_lossy());
    let working_dir = strip_verbatim(&parent_display.to_string_lossy());
    let shortcut_text = strip_verbatim(&target_display.to_string_lossy());
    system::create_shortcut(&shortcut_text, &target_text, Some(&working_dir))?;
    sync_paths(db, manager, &[target_display.clone()]);
    let display_text = strip_verbatim(&target_display.to_string_lossy());
    Ok(OpOutcome {
        info: format!(
            "Created shortcut “{}”.",
            target_display
                .file_name()
                .map(|n| n.to_string_lossy().to_string())
                .unwrap_or_default()
        ),
        new_path: Some(display_text),
        paths: vec![],
    })
}

fn zip_entry_name(prefix: &str, relative: &Path) -> String {
    let mut parts = Vec::new();
    if !prefix.is_empty() {
        parts.push(prefix.to_string());
    }
    for component in relative.components() {
        if let Component::Normal(part) = component {
            parts.push(part.to_string_lossy().to_string());
        }
    }
    parts.join("/")
}

fn add_to_zip(
    writer: &mut zip::ZipWriter<File>,
    source: &Path,
    entry_name: &str,
    options: zip::write::SimpleFileOptions,
) -> Result<(), String> {
    let meta = fs::symlink_metadata(source).map_err(|e| io_error("compress", e))?;
    if meta.file_type().is_symlink() {
        return Ok(());
    }
    if meta.is_dir() {
        let dir_name = format!("{}/", entry_name.trim_end_matches('/'));
        writer
            .add_directory(&dir_name, options)
            .map_err(|e| format!("Could not add a folder to the ZIP archive: {e}"))?;
        let entries = fs::read_dir(source).map_err(|e| io_error("compress", e))?;
        let mut children: Vec<_> = entries.flatten().collect();
        children.sort_by_key(|entry| entry.file_name());
        for child in children {
            let child_path = child.path();
            let child_name = format!(
                "{}/{}",
                dir_name.trim_end_matches('/'),
                child.file_name().to_string_lossy()
            );
            add_to_zip(writer, &child_path, &child_name, options)?;
        }
    } else if meta.is_file() {
        writer
            .start_file(entry_name, options)
            .map_err(|e| format!("Could not add a file to the ZIP archive: {e}"))?;
        let mut input = File::open(source).map_err(|e| io_error("compress", e))?;
        io::copy(&mut input, writer).map_err(|e| io_error("compress", e))?;
    }
    Ok(())
}

/// Compress one indexed file or folder to a new ZIP archive beside it.
pub fn compress_to_zip(
    db: &Database,
    manager: Option<&IndexManager>,
    requested: &str,
) -> Result<OpOutcome, String> {
    let item = resolve_indexed_item(db, requested)?;
    ensure_not_root(&item)?;
    let parent_display = parent_display(&item)?;
    let parent_canonical = fs::canonicalize(&parent_display).map_err(|e| io_error("compress", e))?;
    let name = Path::new(&item.stored_path)
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .ok_or_else(|| "This item cannot be compressed.".to_string())?;
    let (base, _) = base_and_extension(&name, item.is_dir);
    let (zip_canonical, zip_display) = choose_unique_name(
        &parent_canonical,
        &parent_display,
        &base,
        ".zip",
        UniqueSuffix::Plain,
    )?;
    let result = (|| -> Result<(), String> {
        let file = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&zip_canonical)
            .map_err(|e| io_error("create the ZIP archive", e))?;
        let mut writer = zip::ZipWriter::new(file);
        let options = zip::write::SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Deflated);
        add_to_zip(&mut writer, &item.canonical, &name, options)?;
        writer
            .finish()
            .map_err(|e| format!("Could not finish the ZIP archive: {e}"))?;
        Ok(())
    })();
    if let Err(error) = result {
        let _ = fs::remove_file(&zip_canonical);
        return Err(error);
    }
    sync_paths(db, manager, &[zip_display.clone()]);
    let display_text = strip_verbatim(&zip_display.to_string_lossy());
    Ok(OpOutcome {
        info: format!(
            "Compressed to “{}”.",
            zip_display
                .file_name()
                .map(|n| n.to_string_lossy().to_string())
                .unwrap_or_default()
        ),
        new_path: Some(display_text),
        paths: vec![],
    })
}

fn safe_zip_relative(path: &Path) -> Result<PathBuf, String> {
    let mut out = PathBuf::new();
    for component in path.components() {
        match component {
            Component::Normal(part) => out.push(part),
            Component::CurDir => {}
            _ => return Err("The ZIP archive contains an unsafe path.".into()),
        }
    }
    if out.as_os_str().is_empty() {
        return Err("The ZIP archive contains an empty entry name.".into());
    }
    Ok(out)
}

/// Extract a selected `.zip` archive into a new folder beside it. Entry paths
/// are validated so archives cannot write outside the destination folder.
pub fn extract_zip_file(
    db: &Database,
    manager: Option<&IndexManager>,
    requested: &str,
) -> Result<OpOutcome, String> {
    let item = resolve_indexed_item(db, requested)?;
    ensure_not_root(&item)?;
    if item.is_dir {
        return Err("Only ZIP files can be extracted.".into());
    }
    let extension = Path::new(&item.stored_path)
        .extension()
        .map(|e| e.to_string_lossy().to_lowercase())
        .unwrap_or_default();
    if extension != "zip" {
        return Err("Only ZIP files can be extracted.".into());
    }
    let parent_display = parent_display(&item)?;
    let parent_canonical = fs::canonicalize(&parent_display).map_err(|e| io_error("extract", e))?;
    let name = Path::new(&item.stored_path)
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_default();
    let (stem, _) = base_and_extension(&name, false);
    let (dest_canonical, dest_display) = choose_unique_name(
        &parent_canonical,
        &parent_display,
        &stem,
        "",
        UniqueSuffix::Plain,
    )?;
    fs::create_dir(&dest_canonical).map_err(|e| io_error("extract", e))?;
    let result = (|| -> Result<(), String> {
        let file = File::open(&item.canonical).map_err(|e| io_error("extract", e))?;
        let mut archive = zip::ZipArchive::new(BufReader::new(file))
            .map_err(|_| "The ZIP archive is damaged or uses an unsupported format.".to_string())?;
        if archive.len() > MAX_ZIP_ENTRIES {
            return Err("The ZIP archive has too many entries.".into());
        }
        let mut total_bytes: u64 = 0;
        for index in 0..archive.len() {
            let mut entry = archive
                .by_index(index)
                .map_err(|_| "The ZIP archive is damaged.".to_string())?;
            let Some(relative) = entry.enclosed_name() else {
                return Err("The ZIP archive contains an unsafe path.".into());
            };
            let relative = safe_zip_relative(&relative)?;
            let out_path = dest_canonical.join(&relative);
            if entry.is_dir() {
                fs::create_dir_all(&out_path).map_err(|e| io_error("extract", e))?;
                continue;
            }
            total_bytes = total_bytes.saturating_add(entry.size());
            if total_bytes > MAX_ZIP_UNCOMPRESSED_BYTES {
                return Err("The ZIP archive is too large to extract.".into());
            }
            if let Some(parent) = out_path.parent() {
                fs::create_dir_all(parent).map_err(|e| io_error("extract", e))?;
            }
            let mut output = OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&out_path)
                .map_err(|e| io_error("extract", e))?;
            io::copy(&mut entry, &mut output).map_err(|e| io_error("extract", e))?;
        }
        Ok(())
    })();
    if let Err(error) = result {
        let _ = fs::remove_dir_all(&dest_canonical);
        return Err(error);
    }
    sync_paths(db, manager, &[dest_display.clone()]);
    let display_text = strip_verbatim(&dest_display.to_string_lossy());
    Ok(OpOutcome {
        info: format!(
            "Extracted to “{}”.",
            dest_display
                .file_name()
                .map(|n| n.to_string_lossy().to_string())
                .unwrap_or_default()
        ),
        new_path: Some(display_text.clone()),
        paths: vec![display_text],
    })
}

/// Resolve the folder that contains an item (its parent for folders too).
pub fn containing_folder(item: &IndexedItem) -> Result<PathBuf, String> {
    parent_display(item)
}

pub fn open_containing_folder(db: &Database, requested: &str) -> Result<(), String> {
    let item = resolve_indexed_item(db, requested)?;
    let folder = containing_folder(&item)?;
    system::shell_open(&folder.to_string_lossy())
        .map_err(|e| format!("Could not open the containing folder: {e}"))
}

pub fn reveal_item(db: &Database, requested: &str) -> Result<(), String> {
    let item = resolve_indexed_item(db, requested)?;
    system::reveal_in_explorer(&item.stored_path)
        .map_err(|e| format!("Could not show the item in File Explorer: {e}"))
}

pub fn open_terminal_for_item(db: &Database, requested: &str) -> Result<(), String> {
    let item = resolve_indexed_item(db, requested)?;
    let folder = if item.is_dir {
        item.stored_path.clone()
    } else {
        let parent = containing_folder(&item)?;
        parent.to_string_lossy().to_string()
    };
    system::open_terminal(&folder)
}

pub fn show_properties_for_item(db: &Database, requested: &str) -> Result<(), String> {
    let item = resolve_indexed_item(db, requested)?;
    system::show_properties(&item.stored_path)
}

pub fn open_with_for_item(db: &Database, requested: &str) -> Result<(), String> {
    let item = resolve_indexed_item(db, requested)?;
    if item.is_dir {
        return Err("Open with is only available for files.".into());
    }
    system::open_with(&item.stored_path)
}

pub fn copy_path_text(db: &Database, requested: &str) -> Result<(), String> {
    let item = resolve_indexed_item(db, requested)?;
    system::copy_text_to_clipboard(&item.stored_path)
}

pub fn copy_filename_text(db: &Database, requested: &str) -> Result<(), String> {
    let item = resolve_indexed_item(db, requested)?;
    let name = Path::new(&item.stored_path)
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_else(|| item.stored_path.clone());
    system::copy_text_to_clipboard(&name)
}

// Keep `OsStr` imported on non-Windows tooling used by some editors.
#[allow(dead_code)]
fn _os_str_marker(_: &OsStr) {}

#[cfg(test)]
mod tests;
