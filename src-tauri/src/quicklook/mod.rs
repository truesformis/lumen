//! Quick Look: fast, read-only inline previews for indexed files and folders.
//!
//! Paths are validated against the SQLite index and must resolve inside one of
//! Lumen's roots. Preview work runs on blocking worker threads; results are
//! cached by item identity (path, size, modification time).

pub mod audio;
pub mod cache;
pub mod docx;
pub mod folder;
pub mod image;
pub mod pdf;
pub mod text;
pub mod video;
mod windows_thumb;

#[cfg(test)]
mod tests;

use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Mutex;
use std::time::UNIX_EPOCH;

use serde::Serialize;

use crate::database::{repository, Database};
use cache::PreviewCache;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct QuickLookError {
    pub code: String,
    pub message: String,
}

impl QuickLookError {
    pub fn new(code: &str, message: impl Into<String>) -> Self {
        Self {
            code: code.to_string(),
            message: message.into(),
        }
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FolderPreviewItem {
    pub name: String,
    pub kind: String,
    pub extension: String,
    pub size: u64,
    pub category: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(tag = "type", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum PreviewData {
    Image {
        width: u32,
        height: u32,
        mime: String,
        data_url: String,
    },
    Pdf {
        page_count: usize,
        page_width: f32,
        page_height: f32,
        data_url: String,
    },
    Video {
        width: Option<u32>,
        height: Option<u32>,
        duration_ms: Option<u64>,
        thumbnail_data_url: Option<String>,
    },
    Audio {
        title: Option<String>,
        artist: Option<String>,
        album: Option<String>,
        duration_ms: Option<u64>,
        bitrate_kbps: Option<u32>,
        sample_rate_hz: Option<u32>,
        channels: Option<u8>,
        cover_data_url: Option<String>,
    },
    Text {
        language: String,
        content: String,
        lines_shown: usize,
        truncated: bool,
    },
    Docx {
        paragraphs: Vec<String>,
        truncated: bool,
    },
    Folder {
        file_count: u32,
        folder_count: u32,
        total_files: u32,
        total_folders: u32,
        total_size: u64,
        items: Vec<FolderPreviewItem>,
        contents_limited: bool,
    },
    Unsupported,
}

impl PreviewData {
    pub fn kind(&self) -> &'static str {
        match self {
            Self::Image { .. } => "image",
            Self::Pdf { .. } => "pdf",
            Self::Video { .. } => "video",
            Self::Audio { .. } => "audio",
            Self::Text { .. } => "text",
            Self::Docx { .. } => "docx",
            Self::Folder { .. } => "folder",
            Self::Unsupported => "unsupported",
        }
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct QuickLookPreview {
    pub path: String,
    pub name: String,
    pub extension: String,
    pub size: u64,
    pub modified: i64,
    pub kind: String,
    pub data: PreviewData,
}

/// Shared service state: bounded preview cache plus a generation counter used
/// to abandon obsolete preview work when a new request starts.
pub struct QuickLookService {
    cache: Mutex<PreviewCache>,
    generation: AtomicU64,
}

impl QuickLookService {
    pub fn new() -> Self {
        Self {
            cache: Mutex::new(PreviewCache::new()),
            generation: AtomicU64::new(0),
        }
    }

    pub fn begin_request(&self) -> u64 {
        self.generation.fetch_add(1, Ordering::SeqCst) + 1
    }

    pub fn is_current(&self, token: u64) -> bool {
        self.generation.load(Ordering::SeqCst) == token
    }

    fn cache_get(&self, key: &str, fingerprint: &str) -> Option<QuickLookPreview> {
        self.cache
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .get(key, fingerprint)
    }

    fn cache_put(&self, key: String, fingerprint: String, preview: &QuickLookPreview) {
        self.cache
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .insert(key, fingerprint, preview.clone());
    }
}

impl Default for QuickLookService {
    fn default() -> Self {
        Self::new()
    }
}

pub(crate) fn map_io_error(error: &io::Error, name: &str) -> QuickLookError {
    match error.kind() {
        io::ErrorKind::NotFound => {
            QuickLookError::new("not_found", format!("“{name}” is no longer on this PC."))
        }
        io::ErrorKind::PermissionDenied => QuickLookError::new(
            "permission_denied",
            format!("Lumen does not have permission to read “{name}”."),
        ),
        _ => QuickLookError::new("io_error", format!("Could not read “{name}”.")),
    }
}

pub(crate) fn cancelled() -> QuickLookError {
    QuickLookError::new("cancelled", "Preview cancelled.")
}

fn category_for(ext: &str, is_dir: bool) -> &'static str {
    if is_dir {
        return "folder";
    }
    match ext {
        "jpg" | "jpeg" | "png" | "webp" | "gif" | "bmp" | "tif" | "tiff" | "ico" => "image",
        "pdf" => "pdf",
        "mp4" | "mov" | "mkv" | "avi" | "webm" => "video",
        "mp3" | "wav" | "flac" | "aac" | "m4a" | "ogg" => "audio",
        "txt" | "md" | "json" | "csv" | "log" | "xml" | "yaml" | "yml" => "text",
        "docx" => "docx",
        _ => "unsupported",
    }
}

fn lookup_indexed(conn: &rusqlite::Connection, requested: &str) -> Option<String> {
    conn.query_row("SELECT path FROM files WHERE path = ?1", [requested], |row| {
        row.get::<_, String>(0)
    })
    .ok()
}

pub(crate) fn canonical_roots(conn: &rusqlite::Connection) -> Vec<PathBuf> {
    repository::list_roots(conn)
        .into_iter()
        .filter_map(|root| fs::canonicalize(&root.path).ok())
        .collect()
}

/// Every previewable path must resolve inside one of the indexed roots.
pub(crate) fn is_inside_roots(canonical: &Path, roots: &[PathBuf]) -> bool {
    let normalize = |path: &Path| {
        path.to_string_lossy()
            .trim_start_matches(r"\\?\")
            .replace('/', "\\")
            .trim_end_matches('\\')
            .to_lowercase()
    };
    let target = normalize(canonical);
    if target.is_empty() {
        return false;
    }
    roots.iter().any(|root| {
        let root_text = normalize(root);
        if root_text.is_empty() {
            return false;
        }
        target == root_text || target.starts_with(&format!("{root_text}\\"))
    })
}

fn unix_secs(meta: &fs::Metadata) -> i64 {
    meta.modified()
        .ok()
        .and_then(|time| time.duration_since(UNIX_EPOCH).ok())
        .map(|duration| duration.as_secs() as i64)
        .unwrap_or(0)
}

/// Build a preview for an indexed item. Returns structured errors so the UI
/// can show friendly messages for missing files, denied access and bad files.
pub fn preview_for_path(
    db: &Database,
    service: &QuickLookService,
    requested_path: &str,
    token: u64,
) -> Result<QuickLookPreview, QuickLookError> {
    let cancel = || !service.is_current(token);

    if requested_path.is_empty() || requested_path.contains('\0') {
        return Err(QuickLookError::new(
            "invalid_path",
            "This item cannot be previewed.",
        ));
    }

    let (stored_path, roots) = {
        let conn = db.reader();
        let entry = lookup_indexed(&conn, requested_path);
        let roots = canonical_roots(&conn);
        (entry, roots)
    };
    let stored_path = stored_path.ok_or_else(|| {
        QuickLookError::new("not_found", "This item is no longer in Lumen's index.")
    })?;

    let display_name = Path::new(&stored_path)
        .file_name()
        .map(|name| name.to_string_lossy().to_string())
        .filter(|name| !name.is_empty())
        .unwrap_or_else(|| stored_path.clone());

    let canonical = fs::canonicalize(&stored_path).map_err(|error| map_io_error(&error, &display_name))?;
    let meta = fs::metadata(&canonical).map_err(|error| map_io_error(&error, &display_name))?;

    if !is_inside_roots(&canonical, &roots) {
        return Err(QuickLookError::new(
            "forbidden",
            "Lumen can only preview items inside its indexed folders.",
        ));
    }

    let is_dir = meta.is_dir();
    let extension = if is_dir {
        String::new()
    } else {
        Path::new(&stored_path)
            .extension()
            .map(|ext| ext.to_string_lossy().to_lowercase())
            .unwrap_or_default()
    };
    let modified = unix_secs(&meta);
    let modified_nanos = meta
        .modified()
        .ok()
        .and_then(|time| time.duration_since(UNIX_EPOCH).ok())
        .map(|duration| duration.as_nanos().to_string())
        .unwrap_or_else(|| "0".to_string());
    let size = if is_dir { 0 } else { meta.len() };

    if cancel() {
        return Err(cancelled());
    }

    let cache_key = format!(
        "{}\u{1f}{}",
        stored_path.to_lowercase(),
        if is_dir { "dir" } else { "file" }
    );
    let fingerprint = format!("{size}:{modified_nanos}:{is_dir}");
    if let Some(hit) = service.cache_get(&cache_key, &fingerprint) {
        return Ok(hit);
    }

    let name = display_name;
    let data = match category_for(&extension, is_dir) {
        "folder" => folder::build(db, &stored_path, &canonical, &cancel)?,
        "image" => image::build(&canonical, &name, &cancel)?,
        "pdf" => pdf::build(&canonical, &name, &cancel)?,
        "video" => video::build(&canonical, &extension, &name, &cancel)?,
        "audio" => audio::build(&canonical, &name, &cancel)?,
        "text" => text::build(&canonical, &extension, &name, &cancel)?,
        "docx" => docx::build(&canonical, &name, &cancel)?,
        _ => PreviewData::Unsupported,
    };

    if cancel() {
        return Err(cancelled());
    }

    let preview = QuickLookPreview {
        path: stored_path,
        name,
        extension,
        size,
        modified,
        kind: data.kind().to_string(),
        data,
    };
    service.cache_put(cache_key, fingerprint, &preview);
    Ok(preview)
}
