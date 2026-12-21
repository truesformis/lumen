//! Deterministic natural-language and structured query parser (EN/IT/DE).
//!
//! Supported explicit tokens:
//!   type:pdf | type:image | type:video | type:audio | type:document | type:folder | type:app
//!   ext:jpg (also `ext:jpg,png`)
//!   folder:downloads
//!   recent:apps | recent:files | recent:modified
//!   size:>10mb | size:<5mb | size:>=1gb | size:<=500kb | size:=2048kb | size:5mb..10mb
//!   modified:today | yesterday | last7d | last30d | thisweek | lastweek | thismonth | lastmonth
//!   modified:YYYY-MM-DD | modified:>YYYY-MM-DD | modified:<YYYY-MM-DD | modified:A..B
//!   created:<same values as modified>
//!   before:YYYY-MM-DD | after:YYYY-MM-DD
//!   hidden:true | hidden:false
//!   name:report | filename:report | content:budget
//!   sort:relevance | sort:name | sort:date | sort:size
//!
//! Natural language examples (EN/IT/DE): "PDFs modified yesterday",
//! "Immagini più grandi di 10 MB", "Dokumente der letzten Woche",
//! "Documents created last week", "Documenti che contengono la parola
//! biodiversità", "Files modified in the last 7 days".
//!
//! The original query is always preserved in `ParsedQuery::raw`.

use std::sync::Mutex;

use super::dates;

const EXT_ALIASES: &[(&str, &[&str])] = &[
    ("pdf", &["pdf"]),
    ("doc", &["doc", "docx", "odt", "rtf"]),
    ("docx", &["docx"]),
    ("txt", &["txt", "text", "log"]),
    ("md", &["md", "markdown"]),
    ("jpg", &["jpg", "jpeg"]),
    ("jpeg", &["jpg", "jpeg"]),
    ("png", &["png"]),
    ("gif", &["gif"]),
    ("webp", &["webp"]),
    ("svg", &["svg"]),
    ("bmp", &["bmp"]),
    ("mp4", &["mp4", "m4v"]),
    ("mov", &["mov"]),
    ("mkv", &["mkv"]),
    ("avi", &["avi"]),
    ("wmv", &["wmv"]),
    ("webm", &["webm"]),
    ("mp3", &["mp3"]),
    ("wav", &["wav"]),
    ("flac", &["flac"]),
    ("m4a", &["m4a"]),
    ("xls", &["xls", "xlsx", "csv", "ods"]),
    ("xlsx", &["xlsx"]),
    ("csv", &["csv"]),
    ("ppt", &["ppt", "pptx", "odp"]),
    ("pptx", &["pptx"]),
    ("zip", &["zip", "rar", "7z", "tar", "gz"]),
    ("exe", &["exe", "msi"]),
];

const CATEGORY_EXTENSIONS: &[(&str, &[&str])] = &[
    ("pdf", &["pdf"]),
    (
        "image",
        &[
            "jpg", "jpeg", "png", "gif", "bmp", "webp", "svg", "heic", "tif", "tiff", "ico",
        ],
    ),
    (
        "video",
        &[
            "mp4", "mkv", "avi", "mov", "wmv", "webm", "m4v", "flv", "mpg", "mpeg",
        ],
    ),
    (
        "audio",
        &[
            "mp3", "wav", "flac", "m4a", "aac", "ogg", "wma", "opus",
        ],
    ),
    (
        "document",
        &[
            "pdf", "doc", "docx", "txt", "md", "rtf", "odt", "xls", "xlsx", "csv", "ppt",
            "pptx", "odp",
        ],
    ),
    ("archive", &["zip", "rar", "7z", "tar", "gz"]),
];

const KB: i64 = 1024;
const MB: i64 = 1024 * 1024;
const GB: i64 = 1024 * 1024 * 1024;
const TB: i64 = 1024 * 1024 * 1024 * 1024;
const MAX_SIZE_FILTER: i64 = 8 * TB;

const FILLERS: &[&str] = &[
    "in", "the", "la", "le", "lo", "il", "gli", "negli", "nella", "nel", "nelle", "nello",
    "of", "del", "della", "dello", "di", "der", "die", "das", "den", "dem", "des", "im",
    "am", "von", "vom", "aus", "a", "al", "on", "una", "un", "uno", "i", "l", "d",
];

const CONTENT_PATTERNS: &[&[&str]] = &[
    &["che", "contengono", "la", "parola"],
    &["che", "contiene", "la", "parola"],
    &["che", "contengono", "il", "termine"],
    &["che", "contiene", "il", "termine"],
    &["that", "contain", "the", "word"],
    &["that", "contains", "the", "word"],
    &["containing", "the", "word"],
    &["with", "the", "word"],
    &["die", "das", "wort", "enthalten"],
    &["die", "das", "wort", "enthält"],
    &["die", "das", "wort", "enthalt"],
    &["mit", "dem", "wort"],
    &["che", "contengono"],
    &["che", "contiene"],
    &["that", "contain"],
    &["that", "contains"],
    &["enthält", "das", "wort"],
    &["enthalt", "das", "wort"],
    &["contenenti"],
    &["contenente"],
    &["containing"],
    &["contains"],
    &["enthalten"],
    &["enthält"],
];

const LARGER_PHRASES: &[&[&str]] = &[
    &["larger", "than"],
    &["bigger", "than"],
    &["greater", "than"],
    &["more", "than"],
    &["più", "grandi", "di"],
    &["piu", "grandi", "di"],
    &["più", "grande", "di"],
    &["piu", "grande", "di"],
    &["maggiore", "di"],
    &["più", "di"],
    &["piu", "di"],
    &["größer", "als"],
    &["groesser", "als"],
    &["grösser", "als"],
    &["mehr", "als"],
    &["over"],
    &["above"],
    &["oltre"],
    &["über"],
    &["ueber"],
];

const SMALLER_PHRASES: &[&[&str]] = &[
    &["smaller", "than"],
    &["less", "than"],
    &["più", "piccoli", "di"],
    &["piu", "piccoli", "di"],
    &["più", "piccolo", "di"],
    &["piu", "piccolo", "di"],
    &["minore", "di"],
    &["meno", "di"],
    &["kleiner", "als"],
    &["weniger", "als"],
    &["under"],
    &["below"],
    &["sotto"],
    &["unter"],
];

const EXACT_PHRASES: &[&[&str]] = &[
    &["exact", "size"],
    &["exactly"],
    &["esattamente"],
    &["genau"],
];

const CREATED_WORDS: &[&str] = &[
    "created", "create", "creati", "create", "creato", "creata", "erstellt", "erstellte",
    "erzeugt",
];
const MODIFIED_WORDS: &[&str] = &[
    "modified", "modificati", "modificato", "modificata", "modificate", "geändert",
    "geaendert", "geänderte", "changed", "updated", "aktualisiert",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SortMode {
    #[default]
    Relevance,
    Name,
    DateModified,
    Size,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RecentKind {
    Apps,
    Files,
    Modified,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ParsedQuery {
    pub raw: String,
    pub terms: Vec<String>,
    /// Exact phrases typed between double quotes. Their words also appear in
    /// `terms`, so filename matching and highlighting keep working.
    pub phrases: Vec<String>,
    pub extensions: Vec<String>,
    pub categories: Vec<String>,
    pub folder: Option<String>,
    pub recent: Option<RecentKind>,
    pub apps_only: bool,
    pub files_only: bool,
    /// Inclusive lower/upper byte bounds.
    pub size_min: Option<i64>,
    pub size_max: Option<i64>,
    /// Date bounds: `after` is inclusive, `before` is exclusive.
    pub modified_after: Option<i64>,
    pub modified_before: Option<i64>,
    pub created_after: Option<i64>,
    pub created_before: Option<i64>,
    pub hidden: Option<bool>,
    pub name_filter: Option<String>,
    /// Terms that must appear in the document body (content search only).
    pub content_terms: Vec<String>,
    pub sort: SortMode,
}

impl ParsedQuery {
    pub fn has_filters(&self) -> bool {
        !self.extensions.is_empty()
            || !self.categories.is_empty()
            || self.folder.is_some()
            || self.recent.is_some()
            || self.apps_only
            || self.files_only
            || self.size_min.is_some()
            || self.size_max.is_some()
            || self.modified_after.is_some()
            || self.modified_before.is_some()
            || self.created_after.is_some()
            || self.created_before.is_some()
            || self.hidden.is_some()
            || self.name_filter.is_some()
            || !self.content_terms.is_empty()
            || self.sort != SortMode::Relevance
    }

    pub fn has_file_filters(&self) -> bool {
        !self.extensions.is_empty()
            || !self.categories.is_empty()
            || self.folder.is_some()
            || self.size_min.is_some()
            || self.size_max.is_some()
            || self.modified_after.is_some()
            || self.modified_before.is_some()
            || self.created_after.is_some()
            || self.created_before.is_some()
            || self.hidden.is_some()
            || self.name_filter.is_some()
            || !self.content_terms.is_empty()
    }

    pub fn is_empty(&self) -> bool {
        self.terms.is_empty() && !self.has_filters()
    }

    fn mark_files(&mut self) {
        self.files_only = true;
        self.apps_only = false;
    }

    fn apply_modified(&mut self, range: (Option<i64>, Option<i64>)) {
        if let Some(start) = range.0 {
            self.modified_after = Some(self.modified_after.map_or(start, |old| old.max(start)));
        }
        if let Some(end) = range.1 {
            self.modified_before = Some(self.modified_before.map_or(end, |old| old.min(end)));
        }
        self.mark_files();
    }

    fn apply_created(&mut self, range: (Option<i64>, Option<i64>)) {
        if let Some(start) = range.0 {
            self.created_after = Some(self.created_after.map_or(start, |old| old.max(start)));
        }
        if let Some(end) = range.1 {
            self.created_before = Some(self.created_before.map_or(end, |old| old.min(end)));
        }
        self.mark_files();
    }

    fn apply_size_min(&mut self, bytes: i64) {
        let value = bytes.clamp(0, MAX_SIZE_FILTER);
        self.size_min = Some(self.size_min.map_or(value, |old| old.max(value)));
        self.mark_files();
    }

    fn apply_size_max(&mut self, bytes: i64) {
        let value = bytes.clamp(0, MAX_SIZE_FILTER);
        self.size_max = Some(self.size_max.map_or(value, |old| old.min(value)));
        self.mark_files();
    }

    fn add_extensions(&mut self, exts: &[&str]) {
        for ext in exts {
            if !self.extensions.iter().any(|e| e == ext) {
                self.extensions.push((*ext).to_string());
            }
        }
        self.mark_files();
    }

    fn add_category(&mut self, category: &str) {
        if !self.categories.iter().any(|c| c == category) {
            self.categories.push(category.to_string());
        }
        self.mark_files();
    }
}

pub fn file_category(ext: &str) -> &'static str {
    let lower = ext.to_lowercase();
    for (category, exts) in CATEGORY_EXTENSIONS {
        if exts.contains(&lower.as_str()) {
            return category;
        }
    }
    "other"
}

pub fn extensions_for_extension_or_category(value: &str) -> Option<Vec<String>> {
    let lower = value.to_lowercase();
    if let Some((_, exts)) = EXT_ALIASES.iter().find(|(name, _)| *name == lower) {
        return Some(exts.iter().map(|s| s.to_string()).collect());
    }
    if let Some((_, exts)) = CATEGORY_EXTENSIONS.iter().find(|(name, _)| *name == lower) {
        return Some(exts.iter().map(|s| s.to_string()).collect());
    }
    None
}

pub fn category_for_type(value: &str) -> Option<&'static str> {
    match value.to_lowercase().as_str() {
        "image" | "images" | "photo" | "photos" | "picture" | "pictures" => Some("image"),
        "video" | "videos" | "movie" | "movies" => Some("video"),
        "audio" | "music" | "sound" => Some("audio"),
        "document" | "documents" | "doc" | "docs" => Some("document"),
        "archive" | "archives" => Some("archive"),
        "folder" | "folders" | "dir" | "directory" => Some("folder"),
        "pdf" => Some("pdf"),
        _ => None,
    }
}

/// Split input into whitespace-separated tokens, keeping quoted phrases
/// together. Returns `(text, was_quoted)` pairs.
fn tokenize(input: &str) -> Vec<(String, bool)> {
    let mut tokens: Vec<(String, bool)> = Vec::new();
    let mut current = String::new();
    let mut in_quotes = false;
    for ch in input.chars() {
        if ch == '"' {
            if in_quotes {
                let text = current.trim().to_string();
                current.clear();
                in_quotes = false;
                if !text.is_empty() {
                    tokens.push((text, true));
                }
            } else {
                let text = current.trim().to_string();
                current.clear();
                if !text.is_empty() {
                    tokens.push((text, false));
                }
                in_quotes = true;
            }
            continue;
        }
        if ch.is_whitespace() && !in_quotes {
            let text = current.trim().to_string();
            current.clear();
            if !text.is_empty() {
                tokens.push((text, false));
            }
            continue;
        }
        current.push(ch);
    }
    let text = current.trim().to_string();
    if !text.is_empty() {
        tokens.push((text, in_quotes));
    }
    tokens
}

// ----------------------------------------------------------- natural NL -----

fn phrase_at(lower: &[String], used: &[bool], i: usize, words: &[&str]) -> bool {
    if i + words.len() > lower.len() {
        return false;
    }
    (0..words.len()).all(|k| !used[i + k] && lower[i + k] == words[k])
}

fn mark(used: &mut [bool], start: usize, end: usize) {
    for item in used.iter_mut().take(end).skip(start) {
        *item = true;
    }
}

fn consume_fillers_back(lower: &[String], used: &mut [bool], i: usize, fillers: &[&str]) {
    let mut j = i;
    while j > 0 && !used[j - 1] && fillers.contains(&lower[j - 1].as_str()) {
        used[j - 1] = true;
        j -= 1;
    }
}

fn parse_number_token(raw: &str) -> Option<f64> {
    let cleaned: String = raw
        .chars()
        .filter(|c| c.is_ascii_digit() || *c == '.' || *c == ',')
        .collect();
    if cleaned.is_empty() || cleaned.chars().filter(|c| c.is_ascii_digit()).count() == 0 {
        return None;
    }
    let normalized = if cleaned.contains('.') && cleaned.contains(',') {
        // 1.234,5 -> 1234.5
        cleaned.replace('.', "").replace(',', ".")
    } else {
        cleaned.replace(',', ".")
    };
    if normalized.matches('.').count() > 1 {
        return None;
    }
    let value: f64 = normalized.parse().ok()?;
    if !value.is_finite() || value < 0.0 {
        return None;
    }
    Some(value)
}

fn unit_multiplier(unit: &str) -> Option<i64> {
    match unit.trim().to_lowercase().as_str() {
        "kb" | "k" | "kib" | "ko" => Some(KB),
        "mb" | "m" | "mib" | "mo" => Some(MB),
        "gb" | "g" | "gib" | "go" => Some(GB),
        "tb" | "t" | "tib" | "to" => Some(TB),
        "b" | "byte" | "bytes" | "o" | "octet" | "octets" => Some(1),
        _ => None,
    }
}

/// Parse a size made of a number token plus a unit token (NL) or a joined
/// token such as `10MB` / `1,5gb` (explicit filters).
fn parse_size_at(lower: &[String], i: usize) -> Option<(i64, usize)> {
    if i >= lower.len() {
        return None;
    }
    let token = &lower[i];
    let (numeric, unit) = if let Some(index) = token
        .char_indices()
        .find(|(_, c)| c.is_ascii_alphabetic())
        .map(|(idx, _)| idx)
    {
        (&token[..index], token[index..].to_string())
    } else if i + 1 < lower.len() && unit_multiplier(&lower[i + 1]).is_some() {
        (token.as_str(), lower[i + 1].clone())
    } else {
        return None;
    };
    let number = parse_number_token(numeric)?;
    let multiplier = unit_multiplier(&unit)?;
    let bytes = (number * multiplier as f64).round();
    if !bytes.is_finite() || bytes < 0.0 || bytes > MAX_SIZE_FILTER as f64 {
        return None;
    }
    let next = if numeric.len() == token.len() { i + 2 } else { i + 1 };
    Some((bytes as i64, next))
}

fn parse_size_text(raw: &str) -> Option<i64> {
    let compact = raw.trim().to_lowercase().replace(' ', "");
    if compact.is_empty() {
        return None;
    }
    let split = compact
        .char_indices()
        .find(|(_, c)| c.is_alphabetic())
        .map(|(idx, _)| idx)
        .unwrap_or(compact.len());
    let number = parse_number_token(&compact[..split])?;
    let unit = &compact[split..];
    let multiplier = if unit.is_empty() {
        1
    } else {
        unit_multiplier(unit)?
    };
    let bytes = (number * multiplier as f64).round();
    if !bytes.is_finite() || bytes < 0.0 || bytes > MAX_SIZE_FILTER as f64 {
        return None;
    }
    Some(bytes as i64)
}

fn nl_type_action(word: &str) -> Option<(&'static str, &'static str, &'static [&'static str])> {
    // (kind, category, extensions) — empty category/extensions mean unused.
    match word {
        "images" | "image" | "photos" | "photo" | "pictures" | "picture" | "immagini"
        | "immagine" | "foto" | "bilder" | "bild" => Some(("cat", "image", &[])),
        "videos" | "video" | "film" | "filme" => Some(("cat", "video", &[])),
        "documents" | "document" | "documenti" | "documento" | "dokumente" | "dokument" => {
            Some(("cat", "document", &[]))
        }
        "music" | "musica" | "musik" | "audio" | "songs" | "brani" => {
            Some(("cat", "audio", &[]))
        }
        "archives" | "archive" | "archivi" | "archivio" | "archiven" => {
            Some(("cat", "archive", &[]))
        }
        "folders" | "folder" | "cartelle" | "ordner" => Some(("cat", "folder", &[])),
        "excel" | "spreadsheet" | "spreadsheets" | "foglio" | "fogli" | "tabelle" | "tabellen" => {
            Some(("ext", "", &["xls", "xlsx", "csv", "ods"]))
        }
        "pdfs" => Some(("ext", "", &["pdf"])),
        _ => None,
    }
}

fn folder_from_name(word: &str) -> Option<&'static str> {
    match word {
        "downloads" | "download" => Some("downloads"),
        "desktop" | "schreibtisch" => Some("desktop"),
        "documents" | "documenti" | "dokumente" => Some("documents"),
        "pictures" | "immagini" | "foto" | "bilder" => Some("pictures"),
        "music" | "musica" | "musik" => Some("music"),
        "videos" | "video" => Some("videos"),
        _ => None,
    }
}

fn sort_from_word(word: &str) -> Option<SortMode> {
    match word {
        "name" | "nome" | "namen" | "filename" => Some(SortMode::Name),
        "date" | "data" | "datum" | "modified" | "modificato" | "geändert" | "geaendert" => {
            Some(SortMode::DateModified)
        }
        "size" | "dimensione" | "größe" | "groesse" => Some(SortMode::Size),
        "relevance" | "rilevanza" | "relevanz" => Some(SortMode::Relevance),
        _ => None,
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum DateTarget {
    Modified,
    Created,
}

fn apply_date(parsed: &mut ParsedQuery, target: DateTarget, range: (Option<i64>, Option<i64>)) {
    match target {
        DateTarget::Created => parsed.apply_created(range),
        DateTarget::Modified => parsed.apply_modified(range),
    }
}

fn parse_year_token(token: &str) -> Option<i64> {
    if token.len() != 4 || !token.chars().all(|c| c.is_ascii_digit()) {
        return None;
    }
    let year: i64 = token.parse().ok()?;
    if (1900..=2200).contains(&year) {
        Some(year)
    } else {
        None
    }
}

fn parse_date_value(value: &str, now: i64) -> Option<(Option<i64>, Option<i64>)> {
    let value = value.trim();
    let (start, end) = match value {
        "today" | "oggi" | "heute" => dates::day_bounds(now),
        "yesterday" | "ieri" | "gestern" => dates::yesterday_bounds(now),
        "last7d" | "last7days" | "last_7_days" => dates::last_days_bounds(now, 7),
        "last30d" | "last30days" | "last_30_days" => dates::last_days_bounds(now, 30),
        "thisweek" | "this_week" => dates::this_week_bounds(now),
        "lastweek" | "last_week" => dates::last_week_bounds(now),
        "thismonth" | "this_month" => dates::this_month_bounds(now),
        "lastmonth" | "last_month" => dates::last_month_bounds(now),
        _ => {
            if let Some((left, right)) = value.split_once("..") {
                let (y1, m1, d1) = dates::parse_iso_date(left.trim())?;
                let (y2, m2, d2) = dates::parse_iso_date(right.trim())?;
                let start = dates::date_bounds(y1, m1, d1).0;
                let end = dates::date_bounds(y2, m2, d2).1;
                if start >= end {
                    return None;
                }
                return Some((Some(start), Some(end)));
            }
            if let Some(rest) = value.strip_prefix(">=") {
                let (y, m, d) = dates::parse_iso_date(rest.trim())?;
                return Some((
                    Some(dates::date_bounds(y, m, d).0),
                    None,
                ));
            }
            if let Some(rest) = value.strip_prefix('>') {
                let (y, m, d) = dates::parse_iso_date(rest.trim())?;
                return Some(dates::after_date(y, m, d));
            }
            if let Some(rest) = value.strip_prefix("<=") {
                let (y, m, d) = dates::parse_iso_date(rest.trim())?;
                return Some((None, Some(dates::date_bounds(y, m, d).1)));
            }
            if let Some(rest) = value.strip_prefix('<') {
                let (y, m, d) = dates::parse_iso_date(rest.trim())?;
                return Some(dates::before_date(y, m, d));
            }
            if let Some((y, m, d)) = dates::parse_iso_date(value) {
                let (start, end) = dates::date_bounds(y, m, d);
                (start, end)
            } else if let Some(year) = parse_year_token(value) {
                dates::year_bounds(year)
            } else {
                return None;
            }
        }
    };
    Some((Some(start), Some(end)))
}

fn apply_explicit_size(parsed: &mut ParsedQuery, value: &str) -> bool {
    let value = value.trim();
    if value.is_empty() {
        return false;
    }
    if let Some((left, right)) = value.split_once("..") {
        let (Some(a), Some(b)) = (parse_size_text(left), parse_size_text(right)) else {
            return false;
        };
        let (lo, hi) = if a <= b { (a, b) } else { (b, a) };
        parsed.apply_size_min(lo);
        parsed.apply_size_max(hi);
        return true;
    }
    for (prefix, kind) in [
        (">=", "ge"),
        ("<=", "le"),
        (">", "gt"),
        ("<", "lt"),
        ("=", "eq"),
    ] {
        if let Some(rest) = value.strip_prefix(prefix) {
            let Some(bytes) = parse_size_text(rest) else {
                return false;
            };
            match kind {
                "ge" => parsed.apply_size_min(bytes),
                "le" => parsed.apply_size_max(bytes),
                "gt" => parsed.apply_size_min(bytes.saturating_add(1)),
                "lt" => parsed.apply_size_max(bytes.saturating_sub(1)),
                _ => {
                    parsed.apply_size_min(bytes);
                    parsed.apply_size_max(bytes);
                }
            }
            return true;
        }
    }
    let Some(bytes) = parse_size_text(value) else {
        return false;
    };
    parsed.apply_size_min(bytes);
    parsed.apply_size_max(bytes);
    true
}

fn parse_natural_language(
    parsed: &mut ParsedQuery,
    tokens: &[(String, bool)],
    lower: &[String],
    used: &mut [bool],
    now: i64,
) {
    let len = lower.len();

    // Sort phrases: "sort by size", "ordina per nome", "sortieren nach datum".
    for i in 0..len {
        if used[i] {
            continue;
        }
        for prefix in [
            &["sort", "by"][..],
            &["order", "by"][..],
            &["ordina", "per"][..],
            &["ordina", "per"][..],
            &["sortiere", "nach"][..],
            &["sortieren", "nach"][..],
        ] {
            if phrase_at(lower, used, i, prefix) {
                let next = i + prefix.len();
                if next < len && !used[next] {
                    if let Some(mode) = sort_from_word(&lower[next]) {
                        mark(used, i, next + 1);
                        parsed.sort = mode;
                    }
                }
                break;
            }
        }
    }

    // Folder phrases ("in Downloads", "nella cartella Download", "im Ordner ...").
    let folder_keywords = ["cartella", "cartelle", "folder", "folders", "ordner", "directory"];
    let folder_preps = ["in", "nella", "nel", "nelle", "nello", "negli", "im", "am"];
    let mut i = 0;
    while i < len {
        if used[i] {
            i += 1;
            continue;
        }
        if folder_keywords.contains(&lower[i].as_str()) && i + 1 < len && !used[i + 1] {
            if let Some(alias) = folder_from_name(&lower[i + 1]) {
                consume_fillers_back(lower, used, i, FILLERS);
                mark(used, i, i + 2);
                parsed.folder = Some(alias.to_string());
                parsed.mark_files();
                i += 2;
                continue;
            }
        }
        if folder_preps.contains(&lower[i].as_str()) && i + 1 < len && !used[i + 1] {
            if let Some(alias) = folder_from_name(&lower[i + 1]) {
                let mut end = i + 2;
                if end < len && !used[end] && folder_keywords.contains(&lower[end].as_str()) {
                    end += 1;
                }
                mark(used, i, end);
                parsed.folder = Some(alias.to_string());
                parsed.mark_files();
                i = end;
                continue;
            }
        }
        i += 1;
    }

    // Content phrases: all remaining tokens belong to the content filter.
    'content: for i in 0..len {
        if used[i] {
            continue;
        }
        for pattern in CONTENT_PATTERNS {
            if phrase_at(lower, used, i, pattern) {
                mark(used, i, i + pattern.len());
                for j in i + pattern.len()..len {
                    if !used[j] {
                        if !parsed.content_terms.iter().any(|t| t == &lower[j]) {
                            parsed.content_terms.push(lower[j].clone());
                        }
                        used[j] = true;
                    }
                }
                parsed.mark_files();
                break 'content;
            }
        }
    }

    // Hidden files phrases.
    for pattern in [
        &["hidden", "files"][..],
        &["hidden", "file"][..],
        &["file", "nascosti"][..],
        &["file", "nascosto"][..],
        &["versteckte", "dateien"][..],
        &["versteckte", "datei"][..],
        &["versteckten", "dateien"][..],
    ] {
        for i in 0..len {
            if phrase_at(lower, used, i, pattern) {
                mark(used, i, i + pattern.len());
                parsed.hidden = Some(true);
                parsed.mark_files();
            }
        }
    }

    // Size phrases.
    let mut i = 0;
    while i < len {
        if used[i] {
            i += 1;
            continue;
        }
        let mut matched = false;
        for kw in [
            &["between"][..],
            &["tra"][..],
            &["fra"][..],
            &["zwischen"][..],
        ] {
            if phrase_at(lower, used, i, kw) {
                if let Some((a, next)) = parse_size_at(lower, i + kw.len()) {
                    if next < len
                        && !used[next]
                        && matches!(lower[next].as_str(), "and" | "e" | "und" | "a")
                    {
                        if let Some((b, next2)) = parse_size_at(lower, next + 1) {
                            let (lo, hi) = if a <= b { (a, b) } else { (b, a) };
                            mark(used, i, next2);
                            parsed.apply_size_min(lo);
                            parsed.apply_size_max(hi);
                            i = next2;
                            matched = true;
                            break;
                        }
                    }
                }
            }
        }
        if matched {
            continue;
        }
        for (phrases, kind) in [(LARGER_PHRASES, "min"), (SMALLER_PHRASES, "max"), (EXACT_PHRASES, "eq")] {
            for phrase in phrases {
                if phrase_at(lower, used, i, phrase) {
                    let next = i + phrase.len();
                    if let Some((bytes, after)) = parse_size_at(lower, next) {
                        mark(used, i, after);
                        match kind {
                            "min" => parsed.apply_size_min(bytes.saturating_add(1)),
                            "max" => parsed.apply_size_max(bytes.saturating_sub(1)),
                            _ => {
                                parsed.apply_size_min(bytes);
                                parsed.apply_size_max(bytes);
                            }
                        }
                        i = after;
                        matched = true;
                        break;
                    }
                }
            }
            if matched {
                break;
            }
        }
        if !matched {
            i += 1;
        }
    }

    // Relative and explicit NL dates.
    let mut pending_target: Option<DateTarget> = None;
    let mut i = 0;
    while i < len {
        if used[i] {
            i += 1;
            continue;
        }
        let word = lower[i].as_str();
        if CREATED_WORDS.contains(&word) {
            mark(used, i, i + 1);
            pending_target = Some(DateTarget::Created);
            i += 1;
            continue;
        }
        if MODIFIED_WORDS.contains(&word) {
            mark(used, i, i + 1);
            pending_target = Some(DateTarget::Modified);
            i += 1;
            continue;
        }
        let mut applied = false;

        // "after <date>" / "before <date>" phrases (NL).
        for (words, kind) in [
            (&["after", "il"][..], "after"),
            (&["after"][..], "after"),
            (&["dopo", "il"][..], "after"),
            (&["dopo"][..], "after"),
            (&["nach", "dem"][..], "after"),
            (&["nach"][..], "after"),
            (&["before", "the"][..], "before"),
            (&["before"][..], "before"),
            (&["prima", "del"][..], "before"),
            (&["prima", "di"][..], "before"),
            (&["prima"][..], "before"),
            (&["vor", "dem"][..], "before"),
            (&["vor"][..], "before"),
        ] {
            if phrase_at(lower, used, i, words) {
                let next = i + words.len();
                if next < len && !used[next] {
                    if let Some((y, m, d)) = dates::parse_iso_date(&lower[next]) {
                        consume_fillers_back(lower, used, i, FILLERS);
                        mark(used, i, next + 1);
                        let range = if kind == "after" {
                            dates::after_date(y, m, d)
                        } else {
                            dates::before_date(y, m, d)
                        };
                        apply_date(parsed, pending_target.unwrap_or(DateTarget::Modified), range);
                        pending_target = None;
                        i = next + 1;
                        applied = true;
                        break;
                    }
                }
            }
        }
        if applied {
            continue;
        }

        // Prefix + year: "del 2025", "from 2025", "von 2025", "in 2025".
        if let Some(prefix_end) = ["del", "from", "in", "of", "year", "anno", "jahr", "von", "aus", "im"]
            .iter()
            .find(|p| lower[i].as_str() == **p)
            .map(|_| i + 1)
        {
            if prefix_end < len && !used[prefix_end] {
                if let Some(year) = parse_year_token(&lower[prefix_end]) {
                    consume_fillers_back(lower, used, i, FILLERS);
                    mark(used, i, prefix_end + 1);
                    apply_date(
                        parsed,
                        pending_target.unwrap_or(DateTarget::Modified),
                        (Some(dates::year_bounds(year).0), Some(dates::year_bounds(year).1)),
                    );
                    pending_target = None;
                    i = prefix_end + 1;
                    continue;
                }
            }
        }

        // "last N days/weeks/months" in EN/IT/DE.
        if ["last", "past", "ultimi", "ultime", "letzten", "letzte", "letzter"]
            .contains(&word)
            && i + 2 < len
            && !used[i + 1]
            && !used[i + 2]
        {
            let count = lower[i + 1].parse::<i64>().ok().filter(|n| (1..=3660).contains(n));
            if let Some(n) = count {
                let unit = lower[i + 2].as_str();
                let range = if ["days", "day", "giorni", "giorno", "tage", "tag", "tagen"].contains(&unit) {
                    Some(dates::last_days_bounds(now, n))
                } else if ["weeks", "week", "settimane", "settimana", "wochen", "woche"].contains(&unit) {
                    Some(dates::last_days_bounds(now, n * 7))
                } else if ["months", "month", "mesi", "mese", "monate", "monat", "monaten"].contains(&unit) {
                    Some(dates::last_months_bounds(now, n))
                } else {
                    None
                };
                if let Some(range) = range {
                    consume_fillers_back(lower, used, i, FILLERS);
                    mark(used, i, i + 3);
                    apply_date(parsed, pending_target.unwrap_or(DateTarget::Modified), (Some(range.0), Some(range.1)));
                    pending_target = None;
                    i += 3;
                    continue;
                }
            }
        }

        // Week phrases (this / last).
        let week_patterns: &[(&[&str], bool)] = &[
            (&["this", "week"], false),
            (&["questa", "settimana"], false),
            (&["diese", "woche"], false),
            (&["dieser", "woche"], false),
            (&["last", "week"], true),
            (&["la", "settimana", "scorsa"], true),
            (&["settimana", "scorsa"], true),
            (&["letzte", "woche"], true),
            (&["letzten", "woche"], true),
            (&["letzter", "woche"], true),
            (&["vorige", "woche"], true),
        ];
        for (words, last) in week_patterns {
            if phrase_at(lower, used, i, words) {
                consume_fillers_back(lower, used, i, FILLERS);
                mark(used, i, i + words.len());
                let (start, end) = if *last {
                    dates::last_week_bounds(now)
                } else {
                    dates::this_week_bounds(now)
                };
                apply_date(parsed, pending_target.unwrap_or(DateTarget::Modified), (Some(start), Some(end)));
                pending_target = None;
                i += words.len();
                applied = true;
                break;
            }
        }
        if applied {
            continue;
        }

        // Month phrases (this / last).
        let month_patterns: &[(&[&str], bool)] = &[
            (&["this", "month"], false),
            (&["questo", "mese"], false),
            (&["diesen", "monat"], false),
            (&["dieser", "monat"], false),
            (&["last", "month"], true),
            (&["il", "mese", "scorso"], true),
            (&["mese", "scorso"], true),
            (&["lo", "scorso", "mese"], true),
            (&["letzten", "monat"], true),
            (&["letzter", "monat"], true),
            (&["letzte", "monat"], true),
            (&["letzten", "monats"], true),
        ];
        for (words, last) in month_patterns {
            if phrase_at(lower, used, i, words) {
                consume_fillers_back(lower, used, i, FILLERS);
                mark(used, i, i + words.len());
                let (start, end) = if *last {
                    dates::last_month_bounds(now)
                } else {
                    dates::this_month_bounds(now)
                };
                apply_date(parsed, pending_target.unwrap_or(DateTarget::Modified), (Some(start), Some(end)));
                pending_target = None;
                i += words.len();
                applied = true;
                break;
            }
        }
        if applied {
            continue;
        }

        // Single-word relative days.
        let day_range = match word {
            "today" | "oggi" | "heute" => Some(dates::day_bounds(now)),
            "yesterday" | "ieri" | "gestern" => Some(dates::yesterday_bounds(now)),
            _ => None,
        };
        if let Some((start, end)) = day_range {
            consume_fillers_back(lower, used, i, FILLERS);
            mark(used, i, i + 1);
            apply_date(parsed, pending_target.unwrap_or(DateTarget::Modified), (Some(start), Some(end)));
            pending_target = None;
            i += 1;
            continue;
        }

        // Date range: "from DATE to DATE", "dal DATE al DATE", "von DATE bis DATE".
        if ["from", "dal", "von"].contains(&word)
            && i + 4 < len
            && !used[i + 1]
            && !used[i + 2]
            && !used[i + 3]
            && !used[i + 4]
            && ["to", "al", "bis"].contains(&lower[i + 3].as_str())
        {
            if let (Some((y1, m1, d1)), Some((y2, m2, d2))) = (
                dates::parse_iso_date(&lower[i + 1]),
                dates::parse_iso_date(&lower[i + 4]),
            ) {
                consume_fillers_back(lower, used, i, FILLERS);
                mark(used, i, i + 5);
                let start = dates::date_bounds(y1, m1, d1).0;
                let end = dates::date_bounds(y2, m2, d2).1;
                apply_date(parsed, pending_target.unwrap_or(DateTarget::Modified), (Some(start), Some(end)));
                pending_target = None;
                i += 5;
                continue;
            }
        }

        // Single ISO date token.
        if let Some((y, m, d)) = dates::parse_iso_date(word) {
            consume_fillers_back(lower, used, i, FILLERS);
            mark(used, i, i + 1);
            let range = dates::date_bounds(y, m, d);
            apply_date(parsed, pending_target.unwrap_or(DateTarget::Modified), (Some(range.0), Some(range.1)));
            pending_target = None;
            i += 1;
            continue;
        }

        i += 1;
    }

    // Natural-language file type words.
    for i in 0..len {
        if used[i] {
            continue;
        }
        if let Some((kind, category, extensions)) = nl_type_action(&lower[i]) {
            consume_fillers_back(
                lower,
                used,
                i,
                &["di", "of", "da", "aus", "file", "files", "datei", "dateien", "der", "die", "das"],
            );
            mark(used, i, i + 1);
            if kind == "cat" {
                parsed.add_category(category);
            } else {
                parsed.add_extensions(extensions);
            }
        }
    }
    // Generic "files" / "dateien" words disappear when part of a phrase.
    if len > 1 {
        for i in 0..len {
            if !used[i] && matches!(lower[i].as_str(), "files" | "file" | "datei" | "dateien") {
                mark(used, i, i + 1);
                parsed.mark_files();
            }
        }
    }
    let _ = tokens;
}

/// Parse at a given local instant (seconds since Unix epoch). Deterministic
/// and used by tests; `parse` uses the current time.
pub fn parse_at(input: &str, now: i64) -> ParsedQuery {
    let mut parsed = ParsedQuery {
        raw: input.trim().to_string(),
        ..Default::default()
    };
    let tokens = tokenize(input);
    let lower: Vec<String> = tokens.iter().map(|(token, _)| token.to_lowercase()).collect();
    let mut used = vec![false; tokens.len()];
    parse_natural_language(&mut parsed, &tokens, &lower, &mut used, now);

    for (index, (token, quoted)) in tokens.iter().enumerate() {
        if used[index] {
            continue;
        }
        if *quoted {
            let lower = token.to_lowercase();
            if !parsed.phrases.iter().any(|phrase| phrase == &lower) {
                parsed.phrases.push(lower.clone());
            }
            for word in lower.split_whitespace() {
                parsed.terms.push(word.to_string());
            }
            continue;
        }
        let original = token.to_string();
        let lower = token.to_lowercase();
        if let Some(value) = lower.strip_prefix("type:") {
            if matches!(value, "app" | "apps" | "application" | "applications") {
                parsed.apps_only = true;
                parsed.files_only = false;
            } else if matches!(value, "folder" | "folders" | "dir" | "directory") {
                parsed.add_category("folder");
            } else if let Some(cat) = category_for_type(value) {
                parsed.add_category(cat);
            } else if let Some(exts) = extensions_for_extension_or_category(value) {
                let refs: Vec<&str> = exts.iter().map(|s| s.as_str()).collect();
                parsed.add_extensions(&refs);
            } else {
                parsed.terms.push(lower);
            }
            continue;
        }
        if let Some(value) = lower.strip_prefix("ext:") {
            let mut exts: Vec<String> = Vec::new();
            for ext in value.split(',') {
                let ext = ext.trim().trim_start_matches('.').to_string();
                if !ext.is_empty() && !exts.contains(&ext) {
                    exts.push(ext);
                }
            }
            for ext in &exts {
                if !parsed.extensions.contains(ext) {
                    parsed.extensions.push(ext.clone());
                }
            }
            parsed.mark_files();
            continue;
        }
        if let Some(value) = lower.strip_prefix("folder:") {
            let value = value.trim_matches(['\\', '/']);
            if !value.is_empty() {
                parsed.folder = Some(value.to_string());
            }
            parsed.mark_files();
            continue;
        }
        if let Some(value) = lower.strip_prefix("recent:") {
            parsed.recent = match value {
                "app" | "apps" | "applications" => Some(RecentKind::Apps),
                "file" | "files" => Some(RecentKind::Files),
                "modified" | "changes" => Some(RecentKind::Modified),
                _ => parsed.recent,
            };
            match parsed.recent {
                Some(RecentKind::Apps) => {
                    parsed.apps_only = true;
                    parsed.files_only = false;
                }
                _ => parsed.files_only = true,
            }
            continue;
        }
        if let Some(value) = lower.strip_prefix("size:") {
            if apply_explicit_size(&mut parsed, value) {
                continue;
            }
            parsed.terms.push(lower);
            continue;
        }
        if let Some(value) = lower.strip_prefix("modified:") {
            if let Some(range) = parse_date_value(value, now) {
                parsed.apply_modified(range);
            } else {
                parsed.terms.push(lower);
            }
            continue;
        }
        if let Some(value) = lower.strip_prefix("created:") {
            if let Some(range) = parse_date_value(value, now) {
                parsed.apply_created(range);
            } else {
                parsed.terms.push(lower);
            }
            continue;
        }
        if let Some(value) = lower.strip_prefix("before:") {
            if let Some((y, m, d)) = dates::parse_iso_date(value.trim()) {
                parsed.apply_modified(dates::before_date(y, m, d));
            } else {
                parsed.terms.push(lower);
            }
            continue;
        }
        if let Some(value) = lower.strip_prefix("after:") {
            if let Some((y, m, d)) = dates::parse_iso_date(value.trim()) {
                parsed.apply_modified(dates::after_date(y, m, d));
            } else {
                parsed.terms.push(lower);
            }
            continue;
        }
        if let Some(value) = lower.strip_prefix("hidden:") {
            match value.trim() {
                "true" | "1" | "yes" => parsed.hidden = Some(true),
                "false" | "0" | "no" => parsed.hidden = Some(false),
                _ => parsed.terms.push(lower),
            }
            parsed.mark_files();
            continue;
        }
        if let Some(value) = lower.strip_prefix("name:").or_else(|| lower.strip_prefix("filename:")) {
            let value = value.trim();
            if !value.is_empty() {
                parsed.name_filter = Some(value.to_string());
            }
            parsed.mark_files();
            continue;
        }
        if let Some(value) = lower.strip_prefix("content:") {
            let value = value.trim();
            if !value.is_empty() && !parsed.content_terms.iter().any(|t| t == value) {
                parsed.content_terms.push(value.to_string());
            }
            parsed.mark_files();
            continue;
        }
        if let Some(value) = lower.strip_prefix("sort:") {
            if let Some(mode) = sort_from_word(value.trim()) {
                parsed.sort = mode;
            } else {
                parsed.terms.push(lower);
            }
            continue;
        }
        // Bare extension words double as filters: "pdf biology", "jpg island".
        if let Some((_, exts)) = EXT_ALIASES.iter().find(|(name, _)| *name == lower) {
            if !parsed.extensions.iter().any(|e| exts.contains(&e.as_str())) {
                parsed.extensions.extend(exts.iter().map(|s| s.to_string()));
            }
            parsed.mark_files();
            continue;
        }
        let _ = original;
        if !lower.is_empty() {
            parsed.terms.push(lower);
        }
    }
    parsed
}

pub fn parse(input: &str) -> ParsedQuery {
    parse_at(input, dates::now_secs())
}

/// One-entry cache for the most recent parsed query within the same minute.
/// Relative dates ("today", "last week") are stable inside a minute.
pub fn parse_cached(input: &str, now: i64) -> ParsedQuery {
    static CACHE: Mutex<Option<(String, i64, ParsedQuery)>> = Mutex::new(None);
    let bucket = now / 60;
    let trimmed = input.trim();
    if let Ok(mut guard) = CACHE.lock() {
        if let Some((key, cached_bucket, value)) = guard.as_ref() {
            if key == trimmed && *cached_bucket == bucket {
                return value.clone();
            }
        }
        let parsed = parse_at(trimmed, now);
        *guard = Some((trimmed.to_string(), bucket, parsed.clone()));
        return parsed;
    }
    parse_at(trimmed, now)
}

pub fn folder_alias(folder: &str) -> String {
    match folder {
        "downloads" | "download" => "downloads".into(),
        "documents" | "docs" | "document" => "documents".into(),
        "desktop" => "desktop".into(),
        "pictures" | "photos" | "images" => "pictures".into(),
        "music" => "music".into(),
        "videos" | "movies" => "videos".into(),
        other => other.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn assert_clean_terms(q: &ParsedQuery) {
        assert!(q.terms.is_empty(), "leftover terms: {:?} for {:?}", q.terms, q.raw);
    }

    #[test]
    fn parses_filters_and_terms() {
        let q = parse("pdf biology");
        assert_eq!(q.terms, vec!["biology"]);
        assert_eq!(q.extensions, vec!["pdf"]);
        let q = parse("type:image folder:downloads island");
        assert_eq!(q.categories, vec!["image"]);
        assert_eq!(q.folder.as_deref(), Some("downloads"));
        assert_eq!(q.terms, vec!["island"]);
        let q = parse("ext:jpg recent:modified");
        assert_eq!(q.recent, Some(RecentKind::Modified));
        assert!(q.files_only);
        let q = parse("chrome");
        assert!(q.terms.contains(&"chrome".to_string()));
    }

    #[test]
    fn parses_quoted_phrases() {
        let q = parse("\"climate change\" in Iceland");
        assert_eq!(q.phrases, vec!["climate change".to_string()]);
        assert_eq!(q.terms, vec!["climate", "change", "in", "iceland"]);
        let q = parse("pdf \"big report\"");
        assert_eq!(q.extensions, vec!["pdf"]);
        assert_eq!(q.phrases, vec!["big report".to_string()]);
        let q = parse("\"climate change");
        assert_eq!(q.phrases, vec!["climate change".to_string()]);
    }

    #[test]
    fn italian_natural_language_examples() {
        let now = dates::now_secs();

        let q = parse_at("PDF modificati ieri", now);
        assert_eq!(q.raw, "PDF modificati ieri");
        assert_eq!(q.extensions, vec!["pdf"]);
        let (start, end) = dates::yesterday_bounds(now);
        assert_eq!(q.modified_after, Some(start));
        assert_eq!(q.modified_before, Some(end));
        assert_clean_terms(&q);

        let q = parse_at("Immagini più grandi di 10 MB", now);
        assert_eq!(q.categories, vec!["image"]);
        assert_eq!(q.size_min, Some(10 * MB + 1));
        assert_eq!(q.size_max, None);
        assert_clean_terms(&q);

        let q = parse_at("Documenti creati la settimana scorsa", now);
        assert_eq!(q.categories, vec!["document"]);
        let (start, end) = dates::last_week_bounds(now);
        assert_eq!(q.created_after, Some(start));
        assert_eq!(q.created_before, Some(end));
        assert_eq!(q.modified_after, None);
        assert_clean_terms(&q);

        let q = parse_at("File di Excel nella cartella Download", now);
        assert_eq!(q.extensions, vec!["xls", "xlsx", "csv", "ods"]);
        assert_eq!(q.folder.as_deref(), Some("downloads"));
        assert_clean_terms(&q);

        let q = parse_at("Video del 2025", now);
        assert_eq!(q.categories, vec!["video"]);
        let (start, end) = dates::year_bounds(2025);
        assert_eq!(q.modified_after, Some(start));
        assert_eq!(q.modified_before, Some(end));
        assert_clean_terms(&q);

        let q = parse_at("File modificati negli ultimi 7 giorni", now);
        let (start, end) = dates::last_days_bounds(now, 7);
        assert_eq!(q.modified_after, Some(start));
        assert_eq!(q.modified_before, Some(end));
        assert_clean_terms(&q);

        let q = parse_at("Documenti che contengono la parola biodiversità", now);
        assert_eq!(q.categories, vec!["document"]);
        assert_eq!(q.content_terms, vec!["biodiversità"]);
        assert_clean_terms(&q);

        let q = parse_at("Bilder größer als 1,5 MB", now);
        assert_eq!(q.categories, vec!["image"]);
        assert_eq!(q.size_min, Some((1.5 * MB as f64).round() as i64 + 1));
        assert_clean_terms(&q);
    }

    #[test]
    fn english_and_german_natural_language_examples() {
        let now = dates::now_secs();

        let q = parse_at("PDFs modified yesterday", now);
        assert_eq!(q.extensions, vec!["pdf"]);
        let (start, end) = dates::yesterday_bounds(now);
        assert_eq!(q.modified_after, Some(start));
        assert_eq!(q.modified_before, Some(end));
        assert_clean_terms(&q);

        let q = parse_at("Images larger than 10 MB", now);
        assert_eq!(q.categories, vec!["image"]);
        assert_eq!(q.size_min, Some(10 * MB + 1));
        assert_clean_terms(&q);

        let q = parse_at("Documents created last week", now);
        assert_eq!(q.categories, vec!["document"]);
        let (start, end) = dates::last_week_bounds(now);
        assert_eq!(q.created_after, Some(start));
        assert_eq!(q.created_before, Some(end));
        assert_clean_terms(&q);

        let q = parse_at("Excel files in Downloads", now);
        assert_eq!(q.extensions, vec!["xls", "xlsx", "csv", "ods"]);
        assert_eq!(q.folder.as_deref(), Some("downloads"));
        assert_clean_terms(&q);

        let q = parse_at("Videos from 2025", now);
        assert_eq!(q.categories, vec!["video"]);
        assert_eq!(q.modified_after, Some(dates::year_bounds(2025).0));
        assert_clean_terms(&q);

        let q = parse_at("Files modified in the last 7 days", now);
        let (start, end) = dates::last_days_bounds(now, 7);
        assert_eq!(q.modified_after, Some(start));
        assert_eq!(q.modified_before, Some(end));
        assert_clean_terms(&q);

        let q = parse_at("PDF modified after 2026-01-01", now);
        assert_eq!(q.extensions, vec!["pdf"]);
        assert_eq!(q.modified_after, dates::after_date(2026, 1, 1).0);
        assert_eq!(q.modified_before, None);
        assert_clean_terms(&q);

        let q = parse_at("DOCX in Downloads modified this month", now);
        assert_eq!(q.extensions, vec!["docx"]);
        assert_eq!(q.folder.as_deref(), Some("downloads"));
        let (start, end) = dates::this_month_bounds(now);
        assert_eq!(q.modified_after, Some(start));
        assert_eq!(q.modified_before, Some(end));
        assert_clean_terms(&q);

        let q = parse_at("PDFs von gestern", now);
        assert_eq!(q.extensions, vec!["pdf"]);
        assert_eq!(q.modified_after, Some(dates::yesterday_bounds(now).0));
        assert_clean_terms(&q);

        let q = parse_at("Bilder größer als 10 MB", now);
        assert_eq!(q.categories, vec!["image"]);
        assert_eq!(q.size_min, Some(10 * MB + 1));
        assert_clean_terms(&q);

        let q = parse_at("Dokumente der letzten Woche", now);
        assert_eq!(q.categories, vec!["document"]);
        let (start, end) = dates::last_week_bounds(now);
        assert_eq!(q.modified_after, Some(start));
        assert_eq!(q.modified_before, Some(end));
        assert_clean_terms(&q);
    }

    #[test]
    fn explicit_structured_filters() {
        let now = dates::now_secs();
        let q = parse_at("size:>10mb", now);
        assert_eq!(q.size_min, Some(10 * MB + 1));
        assert!(q.files_only);
        let q = parse_at("size:5mb..10mb", now);
        assert_eq!(q.size_min, Some(5 * MB));
        assert_eq!(q.size_max, Some(10 * MB));
        let q = parse_at("size:<=500kb", now);
        assert_eq!(q.size_max, Some(500 * KB));
        let q = parse_at("size:=2048kb", now);
        assert_eq!(q.size_min, Some(2 * MB));
        assert_eq!(q.size_max, Some(2 * MB));
        let q = parse_at("created:2026-01-01 hidden:true sort:size name:report", now);
        let (start, end) = dates::date_bounds(2026, 1, 1);
        assert_eq!(q.created_after, Some(start));
        assert_eq!(q.created_before, Some(end));
        assert_eq!(q.hidden, Some(true));
        assert_eq!(q.sort, SortMode::Size);
        assert_eq!(q.name_filter.as_deref(), Some("report"));
        assert_clean_terms(&q);
        let q = parse_at("modified:>2026-01-01", now);
        assert_eq!(q.modified_after, dates::after_date(2026, 1, 1).0);
        let q = parse_at("before:2026-01-01", now);
        assert_eq!(q.modified_before, dates::before_date(2026, 1, 1).1);
        let q = parse_at("content:budget", now);
        assert_eq!(q.content_terms, vec!["budget"]);
        let q = parse_at("sort by date", now);
        assert_eq!(q.sort, SortMode::DateModified);
        let q = parse_at("ordina per dimensione", now);
        assert_eq!(q.sort, SortMode::Size);
    }

    #[test]
    fn ambiguous_dates_are_left_as_terms() {
        let q = parse_at("report 03/04/2026", dates::now_secs());
        assert!(q.terms.contains(&"03/04/2026".to_string()));
        assert_eq!(q.modified_after, None);
        assert_eq!(q.created_after, None);
        let q = parse_at("size:notasize", dates::now_secs());
        assert!(q.terms.contains(&"size:notasize".to_string()));
    }

    #[test]
    fn cached_parse_matches_direct_parse() {
        let now = dates::now_secs();
        let a = parse_cached("pdf report", now);
        let b = parse_cached("pdf report", now + 1);
        assert_eq!(a, b);
        assert_eq!(a.extensions, vec!["pdf"]);
    }
}
