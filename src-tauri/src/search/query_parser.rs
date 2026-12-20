//! Small, predictable query language.
//!
//! Supported tokens:
//!   type:pdf | type:image | type:video | type:audio | type:document | type:folder | type:app
//!   ext:jpg (also `ext:jpg,png`)
//!   folder:downloads (or any folder name / path fragment)
//!   recent:apps | recent:files | recent:modified
//!   pdf biology, jpg island, mp4 videos, docx university (bare extension filters)
//!
//! All remaining words are search terms.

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
    ("image", &["jpg", "jpeg", "png", "gif", "bmp", "webp", "svg", "heic", "tif", "tiff", "ico"]),
    ("video", &["mp4", "mkv", "avi", "mov", "wmv", "webm", "m4v", "flv", "mpg", "mpeg"]),
    ("audio", &["mp3", "wav", "flac", "m4a", "aac", "ogg", "wma", "opus"]),
    (
        "document",
        &["pdf", "doc", "docx", "txt", "md", "rtf", "odt", "xls", "xlsx", "csv", "ppt", "pptx", "odp"],
    ),
    ("archive", &["zip", "rar", "7z", "tar", "gz"]),
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RecentKind {
    Apps,
    Files,
    Modified,
}

#[derive(Debug, Clone, Default)]
pub struct ParsedQuery {
    pub raw: String,
    pub terms: Vec<String>,
    pub extensions: Vec<String>,
    pub categories: Vec<String>,
    pub folder: Option<String>,
    pub recent: Option<RecentKind>,
    pub apps_only: bool,
    pub files_only: bool,
}

impl ParsedQuery {
    pub fn has_filters(&self) -> bool {
        !self.extensions.is_empty()
            || !self.categories.is_empty()
            || self.folder.is_some()
            || self.recent.is_some()
            || self.apps_only
            || self.files_only
    }

    pub fn is_empty(&self) -> bool {
        self.terms.is_empty() && !self.has_filters()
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

pub fn parse(input: &str) -> ParsedQuery {
    let mut parsed = ParsedQuery {
        raw: input.trim().to_string(),
        ..Default::default()
    };
    for token in input.split_whitespace() {
        let lower = token.to_lowercase();
        if let Some(value) = lower.strip_prefix("type:") {
            if matches!(value, "app" | "apps" | "application" | "applications") {
                parsed.apps_only = true;
                parsed.files_only = false;
            } else if matches!(value, "folder" | "folders" | "dir" | "directory") {
                if !parsed.categories.iter().any(|c| c == "folder") {
                    parsed.categories.push("folder".into());
                }
                parsed.files_only = true;
            } else if let Some(cat) = category_for_type(value) {
                if !parsed.categories.iter().any(|c| c == cat) {
                    parsed.categories.push(cat.into());
                }
                parsed.files_only = true;
            } else if let Some(exts) = extensions_for_extension_or_category(value) {
                for ext in exts {
                    if !parsed.extensions.contains(&ext) {
                        parsed.extensions.push(ext);
                    }
                }
                parsed.files_only = true;
            } else {
                parsed.terms.push(lower);
            }
            continue;
        }
        if let Some(value) = lower.strip_prefix("ext:") {
            for ext in value.split(',') {
                let ext = ext.trim().trim_start_matches('.').to_string();
                if !ext.is_empty() && !parsed.extensions.contains(&ext) {
                    parsed.extensions.push(ext);
                }
            }
            parsed.files_only = true;
            continue;
        }
        if let Some(value) = lower.strip_prefix("folder:") {
            let value = value.trim_matches(['\\', '/']);
            if !value.is_empty() {
                parsed.folder = Some(value.to_string());
            }
            parsed.files_only = true;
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
        // Bare extension words double as filters: "pdf biology", "jpg island".
        if let Some((_, exts)) = EXT_ALIASES.iter().find(|(name, _)| *name == lower) {
            if !parsed.extensions.iter().any(|e| exts.contains(&e.as_str())) {
                parsed.extensions.extend(exts.iter().map(|s| s.to_string()));
            }
            continue;
        }
        if !lower.is_empty() {
            parsed.terms.push(lower);
        }
    }
    parsed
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
}
