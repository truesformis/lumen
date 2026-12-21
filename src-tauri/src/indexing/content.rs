//! Full-text content extraction and indexing for supported documents.
//!
//! Extraction never runs during a search. The indexer worker signals this
//! module after a scan or a live filesystem change; a dedicated worker thread
//! then extracts only documents whose (size, modified) fingerprint is missing
//! or stale, stores the bounded plain text in `file_content` and keeps the
//! FTS5 table `content_fts` in sync through SQLite triggers.

use std::fs::{self, File};
use std::io::{BufReader, Read};
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::Receiver;
use std::sync::Arc;
use std::time::Instant;

use hayro::hayro_interpret::font::GlyphRun;
use hayro::hayro_interpret::hayro_cmap::BfString;
use hayro::hayro_interpret::util::TransformExt;
use hayro::hayro_interpret::{
    interpret_page, BlendMode, ClipPath, Context, Device, DrawMode, DrawProps, Image,
    ImageDrawProps, InterpreterCache, InterpreterSettings, RenderContent, SoftMask,
};
use hayro::hayro_syntax::Pdf;
use hayro::kurbo::{BezPath, Rect};
use zip::ZipArchive;

use crate::database::repository;
use crate::database::Database;
use crate::quicklook;

/// Maximum characters stored per document. Larger documents are indexed up to
/// this limit so the index and the excerpts stay bounded.
pub const MAX_CONTENT_CHARS: usize = 512 * 1024;
/// Larger plain-text documents are skipped instead of being read.
pub const MAX_TEXT_BYTES: u64 = 8 * 1024 * 1024;
/// Larger PDF documents are skipped instead of being parsed.
pub const MAX_PDF_BYTES: u64 = 40 * 1024 * 1024;
/// Only the first pages of a PDF are read.
pub const MAX_PDF_PAGES: usize = 200;
const MAX_DOCX_XML_BYTES: usize = 8 * 1024 * 1024;
const MAX_DOCX_PARAGRAPHS: usize = 20_000;
const SCAN_BATCH: usize = 32;

/// Outcome of one content extraction attempt. The string value is stored in
/// `file_content.status`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ContentStatus {
    Indexed,
    Empty,
    Encrypted,
    Corrupt,
    TooLarge,
    Unreadable,
    Skipped,
}

impl ContentStatus {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Indexed => "indexed",
            Self::Empty => "empty",
            Self::Encrypted => "encrypted",
            Self::Corrupt => "corrupt",
            Self::TooLarge => "too_large",
            Self::Unreadable => "unreadable",
            Self::Skipped => "skipped",
        }
    }
}

#[derive(Debug)]
pub struct ExtractedContent {
    pub status: ContentStatus,
    /// Normalized plain text. Empty unless `status == Indexed`.
    pub body: String,
}

impl ExtractedContent {
    fn status_only(status: ContentStatus) -> Self {
        Self {
            status,
            body: String::new(),
        }
    }

    fn from_body(body: String) -> Self {
        if body.is_empty() {
            Self::status_only(ContentStatus::Empty)
        } else {
            Self {
                status: ContentStatus::Indexed,
                body,
            }
        }
    }
}

pub fn supports_extension(ext: &str) -> bool {
    repository::CONTENT_EXTENSIONS.contains(&ext)
}

/// Collapse whitespace and control characters into single spaces and cap the
/// result at `limit` characters. Keeps FTS tokens and excerpts clean.
fn normalize_body(raw: &str, limit: usize) -> String {
    let mut out = String::new();
    let mut count = 0usize;
    let mut last_space = true;
    for ch in raw.chars() {
        let mapped = if ch.is_whitespace() || ch.is_control() {
            ' '
        } else {
            ch
        };
        if mapped == ' ' {
            if last_space {
                continue;
            }
            last_space = true;
        } else {
            last_space = false;
        }
        out.push(mapped);
        count += 1;
        if count >= limit {
            break;
        }
    }
    while out.ends_with(' ') {
        out.pop();
    }
    out
}

fn read_prefix(path: &Path, max_bytes: u64) -> Result<Vec<u8>, ContentStatus> {
    let meta = fs::metadata(path).map_err(|_| ContentStatus::Unreadable)?;
    if !meta.is_file() {
        return Err(ContentStatus::Skipped);
    }
    if meta.len() > max_bytes {
        return Err(ContentStatus::TooLarge);
    }
    let file = File::open(path).map_err(|_| ContentStatus::Unreadable)?;
    let mut bytes = Vec::with_capacity(meta.len().min(1024 * 1024) as usize);
    file.take(max_bytes.saturating_add(1))
        .read_to_end(&mut bytes)
        .map_err(|_| ContentStatus::Unreadable)?;
    if bytes.len() as u64 > max_bytes {
        return Err(ContentStatus::TooLarge);
    }
    Ok(bytes)
}

/// Run a file through the declared size cap.
fn read_capped(path: &Path, max_bytes: u64) -> Result<Vec<u8>, ContentStatus> {
    read_prefix(path, max_bytes)
}

/// Extract text from the plain-text formats. Returns `None` when cancelled.
fn extract_plain_text(path: &Path, cancel: &dyn Fn() -> bool) -> Option<ExtractedContent> {
    if cancel() {
        return None;
    }
    let bytes = match read_capped(path, MAX_TEXT_BYTES) {
        Ok(bytes) => bytes,
        Err(status) => return Some(ExtractedContent::status_only(status)),
    };
    if cancel() {
        return None;
    }
    let raw = quicklook::text::decode_text(&bytes);
    Some(ExtractedContent::from_body(normalize_body(
        &raw,
        MAX_CONTENT_CHARS,
    )))
}

/// Extract paragraph text from a DOCX container, reusing the Quick Look ZIP
/// reader and paragraph parser with a larger indexing budget.
fn extract_docx(path: &Path, cancel: &dyn Fn() -> bool) -> Option<ExtractedContent> {
    if cancel() {
        return None;
    }
    let meta = match fs::metadata(path) {
        Ok(meta) if meta.is_file() => meta,
        Ok(_) => return Some(ExtractedContent::status_only(ContentStatus::Skipped)),
        Err(_) => return Some(ExtractedContent::status_only(ContentStatus::Unreadable)),
    };
    if meta.len() > MAX_TEXT_BYTES {
        return Some(ExtractedContent::status_only(ContentStatus::TooLarge));
    }
    let file = match File::open(path) {
        Ok(file) => file,
        Err(_) => return Some(ExtractedContent::status_only(ContentStatus::Unreadable)),
    };
    let mut archive = match ZipArchive::new(BufReader::new(file)) {
        Ok(archive) => archive,
        Err(_) => return Some(ExtractedContent::status_only(ContentStatus::Corrupt)),
    };
    let mut document = match archive.by_name("word/document.xml") {
        Ok(document) => document,
        Err(_) => return Some(ExtractedContent::status_only(ContentStatus::Corrupt)),
    };
    let mut bytes = Vec::new();
    if document
        .by_ref()
        .take((MAX_DOCX_XML_BYTES + 1) as u64)
        .read_to_end(&mut bytes)
        .is_err()
    {
        return Some(ExtractedContent::status_only(ContentStatus::Corrupt));
    }
    if bytes.len() > MAX_DOCX_XML_BYTES {
        bytes.truncate(MAX_DOCX_XML_BYTES);
    }
    let xml = String::from_utf8_lossy(&bytes);
    match quicklook::docx::extract_paragraphs_limited(
        &xml,
        MAX_DOCX_PARAGRAPHS,
        MAX_CONTENT_CHARS,
        cancel,
    ) {
        Ok((paragraphs, _truncated)) => {
            if cancel() {
                return None;
            }
            let joined = paragraphs.join("\n");
            Some(ExtractedContent::from_body(normalize_body(
                &joined,
                MAX_CONTENT_CHARS,
            )))
        }
        Err(error) if error.code == "cancelled" => None,
        Err(_) => Some(ExtractedContent::status_only(ContentStatus::Corrupt)),
    }
}

/// Glyph collector implementing hayro's `Device` trait. It receives text runs
/// from the existing PDF interpreter (including invisible text) and records
/// their Unicode mapping. Vertical jumps start a new line; missing word spaces
/// from kerning adjustments are best-effort and not reconstructed.
struct TextCollector<'c> {
    out: String,
    chars: usize,
    limit: usize,
    full: bool,
    cancelled: bool,
    cancel: &'c dyn Fn() -> bool,
    last: Option<(f64, f64, f64)>,
}

impl<'c> TextCollector<'c> {
    fn new(limit: usize, cancel: &'c dyn Fn() -> bool) -> Self {
        Self {
            out: String::new(),
            chars: 0,
            limit,
            full: limit == 0,
            cancelled: false,
            cancel,
            last: None,
        }
    }

    fn push(&mut self, ch: char) {
        if self.full {
            return;
        }
        if self.chars >= self.limit {
            self.full = true;
            return;
        }
        self.out.push(ch);
        self.chars += 1;
    }

    fn ends_with_whitespace(&self) -> bool {
        self.out
            .chars()
            .last()
            .map_or(true, |ch| ch.is_whitespace())
    }
}

impl<'a> Device<'a> for TextCollector<'_> {
    fn draw_path(&mut self, _path: &BezPath, _props: DrawProps<'a>, _draw_mode: &DrawMode) {}

    fn push_clip_path(&mut self, _clip_path: &ClipPath) {}

    fn push_transparency_group(
        &mut self,
        _opacity: f32,
        _mask: Option<SoftMask<'a>>,
        _blend_mode: BlendMode,
        _isolated: bool,
        _knockout: bool,
    ) {
    }

    fn draw_glyph_run(
        &mut self,
        glyph_run: &GlyphRun<'_, 'a>,
        _props: DrawProps<'a>,
        _draw_mode: &DrawMode,
    ) {
        if self.full || self.cancelled {
            return;
        }
        if (self.cancel)() {
            self.cancelled = true;
            return;
        }
        for glyph in glyph_run.glyphs() {
            if self.full || self.cancelled {
                break;
            }
            let Some(text) = glyph.as_unicode() else {
                continue;
            };
            let [a, b, c, d, _e, f] = glyph.transform().as_coeffs();
            let scale = (a * a + b * b)
                .sqrt()
                .max((c * c + d * d).sqrt())
                .max(0.01);
            if let Some((_prev_x, prev_y, prev_scale)) = self.last {
                let size = scale.max(prev_scale).max(1.0);
                if (f - prev_y).abs() > size * 0.65 && !self.ends_with_whitespace() {
                    self.push('\n');
                }
            }
            match text {
                BfString::Char(ch) => self.push(ch),
                BfString::String(value) => {
                    for ch in value.chars() {
                        self.push(ch);
                        if self.full {
                            break;
                        }
                    }
                }
            }
            self.last = Some((_e, f, scale));
        }
    }

    fn draw_image(&mut self, _image: Image<'a, '_>, _props: ImageDrawProps<'a>) {}

    fn pop_clip(&mut self) {}

    fn pop_transparency_group(&mut self) {}
}

fn extract_pdf_text(pdf: &Pdf, cancel: &dyn Fn() -> bool) -> Option<String> {
    let pages = pdf.pages();
    let settings = InterpreterSettings {
        render_content: RenderContent::PAGE,
        ..Default::default()
    };
    let cache = InterpreterCache::new();
    let mut collected = String::new();
    let mut total_chars = 0usize;
    for page in pages.iter().take(MAX_PDF_PAGES) {
        if cancel() {
            return None;
        }
        let (width, height) = page.render_dimensions();
        if !width.is_finite() || !height.is_finite() || width <= 0.0 || height <= 0.0 {
            continue;
        }
        let bbox = Rect::new(0.0, 0.0, width as f64, height as f64);
        let transform = page.initial_transform(true).to_kurbo();
        let mut ctx = Context::new(transform, bbox, &cache, page.xref(), settings.clone());
        let mut device = TextCollector::new(
            MAX_CONTENT_CHARS.saturating_sub(total_chars),
            cancel,
        );
        interpret_page(page, &mut ctx, &mut device);
        if device.cancelled {
            return None;
        }
        if device.chars > 0 {
            if !collected.is_empty() {
                collected.push('\n');
                total_chars += 1;
            }
            collected.push_str(&device.out);
            total_chars += device.chars;
        }
        if device.full || total_chars >= MAX_CONTENT_CHARS {
            break;
        }
    }
    Some(collected)
}

fn extract_pdf(path: &Path, cancel: &dyn Fn() -> bool) -> Option<ExtractedContent> {
    if cancel() {
        return None;
    }
    let bytes = match read_capped(path, MAX_PDF_BYTES) {
        Ok(bytes) => bytes,
        Err(status) => return Some(ExtractedContent::status_only(status)),
    };
    if cancel() {
        return None;
    }
    let pdf = match Pdf::new(bytes) {
        Ok(pdf) => pdf,
        Err(error) => {
            let message = error.to_string().to_lowercase();
            let status = if message.contains("decrypt") || message.contains("password") {
                ContentStatus::Encrypted
            } else {
                ContentStatus::Corrupt
            };
            return Some(ExtractedContent::status_only(status));
        }
    };
    let extracted = catch_unwind(AssertUnwindSafe(|| extract_pdf_text(&pdf, cancel)));
    match extracted {
        Ok(Some(raw)) => Some(ExtractedContent::from_body(normalize_body(
            &raw,
            MAX_CONTENT_CHARS,
        ))),
        Ok(None) => None,
        Err(_) => Some(ExtractedContent::status_only(ContentStatus::Corrupt)),
    }
}

/// Extract the searchable text of one document. Returns `None` when cancelled.
pub fn extract_document(
    path: &Path,
    ext: &str,
    cancel: &dyn Fn() -> bool,
) -> Option<ExtractedContent> {
    match ext.to_lowercase().as_str() {
        "txt" | "md" | "log" | "csv" | "json" | "xml" | "yaml" | "yml" => {
            extract_plain_text(path, cancel)
        }
        "docx" => extract_docx(path, cancel),
        "pdf" => extract_pdf(path, cancel),
        _ => Some(ExtractedContent::status_only(ContentStatus::Skipped)),
    }
}

fn write_result(
    db: &Database,
    file_id: i64,
    size: i64,
    modified: i64,
    status: ContentStatus,
    body: &str,
) -> bool {
    let body = if status == ContentStatus::Indexed {
        body
    } else {
        ""
    };
    let mut conn = db.writer();
    match repository::save_file_content(
        &mut conn,
        file_id,
        size,
        modified,
        status.as_str(),
        body,
    ) {
        Ok(_) => true,
        Err(error) => {
            crate::elog!("lumen: content index write failed for file {file_id}: {error}");
            false
        }
    }
}

/// Extract and store the content of one indexed file. Returns `false` only
/// when the work was cancelled or could not be saved (retry later).
fn process_file(db: &Database, file_id: i64, cancel: &AtomicBool) -> bool {
    let file = {
        let conn = db.reader();
        repository::content_file(&conn, file_id)
    };
    let Some(file) = file else {
        return true;
    };
    if !supports_extension(&file.ext) {
        return true;
    }
    let fingerprint = {
        let conn = db.reader();
        repository::content_fingerprint(&conn, file_id)
    };
    if fingerprint == Some((file.size, file.modified)) {
        return true;
    }
    if cancel.load(Ordering::Relaxed) {
        return false;
    }

    let canonical = match fs::canonicalize(&file.path) {
        Ok(path) => path,
        Err(_) => {
            return write_result(
                db,
                file_id,
                file.size,
                file.modified,
                ContentStatus::Unreadable,
                "",
            );
        }
    };
    let roots = {
        let conn = db.reader();
        quicklook::canonical_roots(&conn)
    };
    // Extraction only reads files that resolve inside one of the indexed
    // roots. Anything else is recorded as skipped and never opened.
    if !canonical.is_file() || !quicklook::is_inside_roots(&canonical, &roots) {
        return write_result(
            db,
            file_id,
            file.size,
            file.modified,
            ContentStatus::Skipped,
            "",
        );
    }
    if cancel.load(Ordering::Relaxed) {
        return false;
    }

    let extracted = match extract_document(&canonical, &file.ext, &|| {
        cancel.load(Ordering::Relaxed)
    }) {
        Some(extracted) => extracted,
        None => return false,
    };
    write_result(
        db,
        file_id,
        file.size,
        file.modified,
        extracted.status,
        &extracted.body,
    )
}

/// Process pending documents in small batches. Returns the number of handled
/// files. Stops when nothing is pending, when cancelled, or when no progress
/// is possible.
pub fn scan_pending(db: &Database, cancel: &AtomicBool, max_documents: usize) -> usize {
    let mut processed = 0usize;
    while processed < max_documents {
        if cancel.load(Ordering::Relaxed) {
            break;
        }
        let ids = {
            let conn = db.reader();
            repository::pending_content_file_ids(&conn, SCAN_BATCH)
        };
        if ids.is_empty() {
            break;
        }
        let mut progress = 0usize;
        for id in ids {
            if cancel.load(Ordering::Relaxed) {
                return processed;
            }
            if process_file(db, id, cancel) {
                progress += 1;
                processed += 1;
                if processed >= max_documents {
                    break;
                }
            }
        }
        if progress == 0 {
            break;
        }
    }
    processed
}

/// Messages sent from the indexer worker to the content worker.
pub enum ContentMsg {
    /// Look for pending documents and index them.
    Scan,
}

/// Start the background content worker thread.
pub fn spawn(db: Arc<Database>, cancel: Arc<AtomicBool>, rx: Receiver<ContentMsg>) {
    let _ = std::thread::Builder::new()
        .name("lumen-content".into())
        .spawn(move || {
            #[cfg(target_os = "windows")]
            crate::system::lower_thread_priority();
            while rx.recv().is_ok() {
                let started = Instant::now();
                let processed = scan_pending(&db, &cancel, usize::MAX);
                if processed > 0 {
                    crate::elog!(
                        "lumen: content index updated for {processed} documents in {} ms",
                        started.elapsed().as_millis()
                    );
                }
            }
        });
}
