//! Candidate retrieval from SQLite + ranking orchestration.

use std::collections::{HashMap, HashSet};

use base64::Engine as _;
use rusqlite::types::Value;
use rusqlite::{params, params_from_iter, Connection};

use super::query_parser::{folder_alias, parse, ParsedQuery, RecentKind};
use super::ranking::{self, AppScoreInput, RankingPrefs, ScoreInput};
use super::SearchResultItem;
use crate::database::repository::{self, AppRow, FileRow};
use crate::database::Database;

/// Per-type caps scale with the configured result limit. At the default
/// limit of 10 they give 5 applications, 7 files, 4 content matches and at
/// most 4 folders, then the final list is truncated to the limit.
fn result_caps(limit: usize) -> (usize, usize, usize, usize) {
    let apps = ((5 * limit + 9) / 10).max(1);
    let files = ((7 * limit + 9) / 10).max(1);
    let content = ((4 * limit + 9) / 10).max(1);
    let folders = files.min(4.max((limit + 2) / 3));
    (apps, files, content, folders)
}
const SQL_CANDIDATE_LIMIT: i64 = 500;
const FALLBACK_LIMIT: i64 = 2500;
const CONTENT_CANDIDATE_LIMIT: i64 = 40;
const EXCERPT_TOKENS: i64 = 18;
const EXCERPT_MAX_CHARS: usize = 240;

fn icon_data_url(png: &Option<Vec<u8>>) -> Option<String> {
    let blob = png.as_ref()?;
    if blob.is_empty() {
        return None;
    }
    let encoded = base64::engine::general_purpose::STANDARD.encode(blob);
    Some(format!("data:image/png;base64,{encoded}"))
}

fn format_size(bytes: i64) -> String {
    if bytes < 1024 {
        return format!("{bytes} B");
    }
    let kb = bytes as f64 / 1024.0;
    if kb < 1024.0 {
        return format!("{kb:.0} KB");
    }
    let mb = kb / 1024.0;
    if mb < 1024.0 {
        return format!("{mb:.1} MB");
    }
    format!("{:.1} GB", mb / 1024.0)
}

fn timestamp_secs(ts: Option<i64>) -> i64 {
    ts.unwrap_or(0)
}

fn app_item(app: &AppRow, score: f64) -> (f64, SearchResultItem) {
    // Only real file locations are exposed for reveal/open; packaged AUMIDs
    // and protocol targets have no path on disk.
    let location = app.shortcut_path.clone().or_else(|| {
        if app.launch_kind != "packaged"
            && app.launch_kind != "protocol"
            && std::path::Path::new(&app.target_path).exists()
        {
            Some(app.target_path.clone())
        } else {
            None
        }
    });
    let publisher = app.publisher.trim();
    let source = app.source.trim();
    let subtitle = match (publisher.is_empty(), source.is_empty()) {
        (false, false) => format!("{publisher} · {source}"),
        (false, true) => publisher.to_string(),
        (true, false) => source.to_string(),
        (true, true) => "Application".to_string(),
    };
    (
        score,
        SearchResultItem {
            id: format!("app-{}", app.id),
            kind: "application".into(),
            title: app.name.clone(),
            subtitle,
            meta: "App".into(),
            target: app.target_path.clone(),
            app_id: Some(app.id),
            app_icon: icon_data_url(&app.icon_png),
            can_elevate: app.can_elevate,
            path: location,
            match_source: None,
            excerpt: None,
        },
    )
}

struct FileCandidate {
    row: FileRow,
    is_dir: bool,
    score: f64,
    match_source: Option<&'static str>,
    excerpt: Option<String>,
}

fn file_item(
    row: &FileRow,
    match_source: Option<&str>,
    excerpt: Option<String>,
) -> SearchResultItem {
    let is_dir = row.kind == "folder";
    let parent = std::path::Path::new(&row.dir)
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_else(|| row.dir.clone());
    let subtitle = if is_dir {
        format!("{parent} · Folder")
    } else {
        format!("{parent} · {}", format_size(row.size))
    };
    let meta = if is_dir {
        "Folder".to_string()
    } else if row.ext.is_empty() {
        "File".to_string()
    } else {
        row.ext.to_uppercase()
    };
    SearchResultItem {
        id: format!("file-{}", row.id),
        kind: if is_dir { "folder".into() } else { "file".into() },
        title: row.name.clone(),
        subtitle,
        meta,
        target: row.path.clone(),
        app_id: None,
        app_icon: None,
        can_elevate: false,
        path: Some(row.path.clone()),
        match_source: match_source.map(str::to_string),
        excerpt,
    }
}

fn escape_like(value: &str) -> String {
    value.replace('\\', "\\\\").replace('%', "\\%").replace('_', "\\_")
}

/// Metadata filters shared by filename candidates and content matches
/// (categories, extensions and folder scope).
fn append_metadata_filters(
    conn: &Connection,
    sql: &mut String,
    params_vec: &mut Vec<Value>,
    parsed: &ParsedQuery,
) {
    if !parsed.categories.is_empty() {
        let has_folder = parsed.categories.iter().any(|c| c == "folder");
        let cats: Vec<&String> = parsed.categories.iter().filter(|c| *c != "folder").collect();
        if has_folder && cats.is_empty() {
            sql.push_str(" AND kind = 'folder'");
        } else if has_folder {
            let placeholders = vec!["?"; cats.len()].join(",");
            sql.push_str(&format!(" AND (category IN ({placeholders}) OR kind = 'folder')"));
            for c in cats {
                params_vec.push(Value::Text(c.clone()));
            }
        } else {
            let placeholders = vec!["?"; cats.len()].join(",");
            sql.push_str(&format!(" AND category IN ({placeholders})"));
            for c in cats {
                params_vec.push(Value::Text(c.clone()));
            }
        }
    }
    if !parsed.extensions.is_empty() {
        let placeholders = vec!["?"; parsed.extensions.len()].join(",");
        sql.push_str(&format!(" AND ext IN ({placeholders})"));
        for ext in &parsed.extensions {
            params_vec.push(Value::Text(ext.clone()));
        }
    }
    if let Some(folder) = &parsed.folder {
        let alias = folder_alias(folder).to_lowercase();
        // Fast path: folder:downloads (and other indexed roots) match by
        // root_id, which uses the root index instead of scanning every path.
        let mut root_ids: Vec<i64> = Vec::new();
        if let Ok(mut stmt) = conn.prepare("SELECT id, path, label FROM roots") {
            if let Ok(rows) = stmt.query_map([], |r| {
                Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?))
            }) {
                for (id, path, label) in rows.filter_map(|r| r.ok()) {
                    let label_match = label.to_lowercase() == alias;
                    let base_match = std::path::Path::new(&path)
                        .file_name()
                        .map(|n| n.to_string_lossy().to_lowercase() == alias)
                        .unwrap_or(false);
                    if label_match || base_match {
                        root_ids.push(id);
                    }
                }
            }
        }
        if !root_ids.is_empty() {
            let placeholders = vec!["?"; root_ids.len()].join(",");
            sql.push_str(&format!(" AND root_id IN ({placeholders})"));
            for id in root_ids {
                params_vec.push(Value::Integer(id));
            }
        } else {
            let pattern = format!("%{}%", escape_like(&alias));
            sql.push_str(" AND dir_lower LIKE ? ESCAPE '\\'");
            params_vec.push(Value::Text(pattern));
        }
    }
}

fn query_files(
    conn: &Connection,
    parsed: &ParsedQuery,
    use_terms: bool,
    limit: i64,
) -> Vec<FileRow> {
    let mut sql = String::from(
        "SELECT id, path, name, dir, ext, kind, category, modified, size FROM files WHERE 1=1",
    );
    let mut params_vec: Vec<Value> = Vec::new();
    append_metadata_filters(conn, &mut sql, &mut params_vec, parsed);
    if use_terms && !parsed.terms.is_empty() {
        let long_terms: Vec<&String> = parsed.terms.iter().filter(|t| t.chars().count() >= 3).collect();
        if !long_terms.is_empty() {
            let match_expr = long_terms
                .iter()
                .map(|t| format!("\"{}\"", t.replace('"', "\"\"")))
                .collect::<Vec<_>>()
                .join(" AND ");
            sql.push_str(" AND id IN (SELECT rowid FROM files_fts WHERE files_fts MATCH ?)");
            params_vec.push(Value::Text(match_expr));
        }
        for term in parsed.terms.iter().filter(|t| t.chars().count() < 3) {
            // Very short prefixes use the name_lower index directly so the
            // first keystrokes never scan the whole file table.
            let pattern = format!("{}%", escape_like(term));
            sql.push_str(" AND name_lower LIKE ? ESCAPE '\\'");
            params_vec.push(Value::Text(pattern));
        }
    }
    sql.push_str(" ORDER BY modified DESC LIMIT ?");
    params_vec.push(Value::Integer(limit));

    let Ok(mut stmt) = conn.prepare(&sql) else {
        return Vec::new();
    };
    let rows = stmt.query_map(params_from_iter(params_vec.iter()), |r| {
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
        })
    });
    match rows {
        Ok(iter) => iter.filter_map(|r| r.ok()).collect(),
        Err(_) => Vec::new(),
    }
}

fn file_row_by_path(conn: &Connection, path: &str) -> Option<FileRow> {
    conn.query_row(
        "SELECT id, path, name, dir, ext, kind, category, modified, size FROM files WHERE path = ?1",
        params![path],
        |r| {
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
            })
        },
    )
    .ok()
}

fn score_file(
    row: FileRow,
    parsed: &ParsedQuery,
    usage: &HashMap<String, (i64, i64)>,
    now: i64,
    prefs: RankingPrefs,
) -> Option<FileCandidate> {
    let key = format!("file:{}", row.path.to_lowercase());
    let (count, last_used) = usage.get(&key).copied().unwrap_or((0, 0));
    let score = ranking::score_with_prefs(
        &ScoreInput {
            name: &row.name,
            is_dir: row.kind == "folder",
            is_app: false,
            dir: &row.dir,
            modified: row.modified,
            usage_count: count,
            last_used,
        },
        parsed,
        now,
        prefs,
    )?;
    Some(FileCandidate {
        is_dir: row.kind == "folder",
        row,
        score,
        match_source: None,
        excerpt: None,
    })
}

fn quote_fts(text: &str) -> String {
    format!("\"{}\"", text.replace('"', "\"\""))
}

/// FTS5 MATCH expression for body searches: every word must match, words use
/// prefix matching so partial words work while typing, and quoted phrases
/// must appear as contiguous tokens.
fn content_match_expression(parsed: &ParsedQuery) -> Option<String> {
    let mut parts: Vec<String> = Vec::new();
    for phrase in &parsed.phrases {
        let normalized = phrase.split_whitespace().collect::<Vec<_>>().join(" ");
        if normalized.is_empty() {
            continue;
        }
        parts.push(quote_fts(&normalized));
    }
    for term in &parsed.terms {
        if term.chars().count() < 2 || !term.chars().any(|c| c.is_alphanumeric()) {
            continue;
        }
        parts.push(format!("{}*", quote_fts(term)));
    }
    if parts.is_empty() {
        None
    } else {
        Some(parts.join(" AND "))
    }
}

fn excerpt_for(raw: &str) -> String {
    let mut out = String::new();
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
    }
    let trimmed = out.trim();
    if trimmed.chars().count() <= EXCERPT_MAX_CHARS {
        return trimmed.to_string();
    }
    let mut cut: String = trimmed.chars().take(EXCERPT_MAX_CHARS).collect();
    cut.push('…');
    cut
}

struct ContentCandidate {
    row: FileRow,
    score: f64,
    excerpt: String,
}

/// Files whose body contains the unquoted multi-word query as one exact
/// phrase. Used only to add a small ranking bonus.
fn phrase_match_ids(conn: &Connection, parsed: &ParsedQuery) -> HashSet<i64> {
    if !parsed.phrases.is_empty() || parsed.terms.len() < 2 {
        return HashSet::new();
    }
    let phrase = parsed.terms.join(" ");
    if phrase.trim().is_empty() {
        return HashSet::new();
    }
    let mut ids = HashSet::new();
    if let Ok(mut stmt) =
        conn.prepare("SELECT rowid FROM content_fts WHERE content_fts MATCH ?1 LIMIT 200")
    {
        if let Ok(rows) = stmt.query_map(params![quote_fts(&phrase)], |row| row.get::<_, i64>(0)) {
            ids.extend(rows.filter_map(|r| r.ok()));
        }
    }
    ids
}

fn search_content(
    conn: &Connection,
    parsed: &ParsedQuery,
    usage: &HashMap<String, (i64, i64)>,
    now: i64,
    prefs: RankingPrefs,
) -> Vec<ContentCandidate> {
    let Some(match_expr) = content_match_expression(parsed) else {
        return Vec::new();
    };
    let mut sql = format!(
        "SELECT f.id, f.path, f.name, f.dir, f.ext, f.kind, f.category, f.modified, f.size,
                bm25(content_fts) AS rank,
                snippet(content_fts, 0, '', '', ' … ', {EXCERPT_TOKENS}) AS excerpt
         FROM content_fts
         JOIN files f ON f.id = content_fts.rowid
         WHERE content_fts MATCH ? AND f.kind = 'file'"
    );
    let mut params_vec: Vec<Value> = vec![Value::Text(match_expr)];
    append_metadata_filters(conn, &mut sql, &mut params_vec, parsed);
    sql.push_str(" ORDER BY rank LIMIT ?");
    params_vec.push(Value::Integer(CONTENT_CANDIDATE_LIMIT));

    let phrase_ids = phrase_match_ids(conn, parsed);
    let mut out = Vec::new();
    let Ok(mut stmt) = conn.prepare(&sql) else {
        return out;
    };
    let rows = stmt.query_map(params_from_iter(params_vec.iter()), |row| {
        Ok((
            FileRow {
                id: row.get(0)?,
                path: row.get(1)?,
                name: row.get(2)?,
                dir: row.get(3)?,
                ext: row.get(4)?,
                kind: row.get(5)?,
                category: row.get(6)?,
                modified: row.get(7)?,
                size: row.get(8)?,
            },
            row.get::<_, f64>(9)?,
            row.get::<_, String>(10)?,
        ))
    });
    let Ok(rows) = rows else {
        return out;
    };
    for (row, rank, snippet) in rows.filter_map(|r| r.ok()) {
        let excerpt = excerpt_for(&snippet);
        if excerpt.is_empty() {
            continue;
        }
        let key = format!("file:{}", row.path.to_lowercase());
        let (count, last_used) = usage.get(&key).copied().unwrap_or((0, 0));
        let score = ranking::content_score_with_prefs(
            rank,
            phrase_ids.contains(&row.id),
            count,
            last_used,
            row.modified,
            now,
            prefs,
        );
        out.push(ContentCandidate { row, score, excerpt });
    }
    out
}

pub fn search(db: &Database, raw_query: &str) -> Vec<SearchResultItem> {
    let parsed = parse(raw_query);
    if parsed.is_empty() {
        return Vec::new();
    }
    let conn = db.reader();
    let now = ranking::now_secs();
    let search_prefs = crate::preferences::load_search(&conn);
    let prefs = RankingPrefs::from_search(&search_prefs);
    let limit = search_prefs.result_limit.clamp(1, 100) as usize;
    let (max_apps, max_files, max_content_results, max_folders) = result_caps(limit);
    let usage = repository::usage_map(&conn);
    let mut results: Vec<(f64, SearchResultItem)> = Vec::new();

    // ---------------------------------------------------------------- apps --
    let include_apps = !parsed.files_only
        && !(!parsed.extensions.is_empty() || !parsed.categories.is_empty() || parsed.folder.is_some());
    if include_apps {
        let apps = repository::load_apps(&conn);
        if parsed.recent == Some(RecentKind::Apps) && parsed.terms.is_empty() {
            for (idx, u) in repository::usage_items(&conn, &["application"], max_apps as i64)
                .into_iter()
                .enumerate()
            {
                let key = u.item_key.strip_prefix("app:").unwrap_or(&u.item_key);
                if let Some(app) = apps.iter().find(|a| a.app_key == key) {
                    let (_, item) = app_item(app, 1.0);
                    results.push((1000.0 - idx as f64, item));
                }
            }
        } else {
            let mut scored_apps: Vec<(f64, &AppRow)> = Vec::new();
            for app in &apps {
                let key = format!("app:{}", app.app_key);
                let (count, last_used) = usage.get(&key).copied().unwrap_or((0, 0));
                if let Some(score) = ranking::score_app_with_prefs(
                    &AppScoreInput {
                        name: &app.name,
                        aliases: &app.aliases,
                        publisher: &app.publisher,
                        usage_count: count,
                        last_used,
                    },
                    &parsed,
                    now,
                    prefs,
                ) {
                    scored_apps.push((score, app));
                }
            }
            scored_apps.sort_by(|a, b| {
                b.0.partial_cmp(&a.0)
                    .unwrap_or(std::cmp::Ordering::Equal)
                    .then_with(|| a.1.name.to_lowercase().cmp(&b.1.name.to_lowercase()))
            });
            for (score, app) in scored_apps.into_iter().take(max_apps) {
                let (_, item) = app_item(app, score);
                results.push((score, item));
            }
        }
    }

    // --------------------------------------------------------------- files --
    let include_files = !parsed.apps_only || parsed.files_only;
    if include_files && parsed.recent != Some(RecentKind::Apps) {
        let mut candidates: Vec<FileCandidate> = Vec::new();
        let mut seen_ids: HashSet<i64> = HashSet::new();

        if parsed.recent == Some(RecentKind::Files) && parsed.terms.is_empty() {
            for (usage_index, u) in repository::usage_items(&conn, &["file", "folder"], 20)
                .into_iter()
                .enumerate()
            {
                let Some(row) = file_row_by_path(&conn, &u.target) else { continue };
                if !seen_ids.insert(row.id) {
                    continue;
                }
                // Apply metadata filters to recent files.
                if !parsed.extensions.is_empty() && !parsed.extensions.contains(&row.ext) {
                    continue;
                }
                if !parsed.categories.is_empty() {
                    let cat_ok = parsed.categories.iter().any(|c| {
                        if c == "folder" { row.kind == "folder" } else { *c == row.category }
                    });
                    if !cat_ok {
                        continue;
                    }
                }
                if let Some(folder) = &parsed.folder {
                    if !row.dir.to_lowercase().contains(&folder_alias(folder).to_lowercase()) {
                        continue;
                    }
                }
                if let Some(mut c) = score_file(row, &parsed, &usage, now, prefs) {
                    // Recently opened order is authoritative for this filter.
                    c.score = 10_000.0 - usage_index as f64;
                    candidates.push(c);
                }
            }
        } else {
            let rows = query_files(&conn, &parsed, true, SQL_CANDIDATE_LIMIT);
            for (row_index, row) in rows.into_iter().enumerate() {
                if seen_ids.insert(row.id) {
                    if let Some(mut c) = score_file(row, &parsed, &usage, now, prefs) {
                        if parsed.recent == Some(RecentKind::Modified) && parsed.terms.is_empty() {
                            // SQL already ordered by modification time descending.
                            c.score = 10_000.0 - row_index as f64;
                        }
                        candidates.push(c);
                    }
                }
            }
            // Fuzzy / typo fallback for files: if the strict lookup found very
            // little, score a bounded set of recent files with the fuzzy ranker.
            if !parsed.terms.is_empty() && candidates.len() < 8 {
                let fallback = query_files(&conn, &parsed, false, FALLBACK_LIMIT);
                for row in fallback {
                    if seen_ids.insert(row.id) {
                        if let Some(c) = score_file(row, &parsed, &usage, now, prefs) {
                            candidates.push(c);
                        }
                    }
                }
            }
            // Body matches are a separate, lower-priority tier. A file that
            // already matched by name keeps its filename match.
            if !parsed.terms.is_empty() {
                let filename_ids: HashSet<i64> = candidates.iter().map(|c| c.row.id).collect();
                for content in search_content(&conn, &parsed, &usage, now, prefs) {
                    if !filename_ids.contains(&content.row.id) {
                        candidates.push(FileCandidate {
                            is_dir: false,
                            row: content.row,
                            score: content.score,
                            match_source: Some("content"),
                            excerpt: Some(content.excerpt),
                        });
                    }
                }
            }
        }

        candidates.sort_by(|a, b| {
            b.score
                .partial_cmp(&a.score)
                .unwrap_or(std::cmp::Ordering::Equal)
                .then_with(|| a.row.name.to_lowercase().cmp(&b.row.name.to_lowercase()))
        });

        let mut file_count = 0usize;
        let mut content_count = 0usize;
        let mut folder_count = 0usize;
        for c in candidates {
            if c.is_dir {
                if folder_count >= max_folders {
                    continue;
                }
                folder_count += 1;
            } else if c.match_source == Some("content") {
                if content_count >= max_content_results {
                    continue;
                }
                content_count += 1;
            } else {
                if file_count >= max_files {
                    continue;
                }
                file_count += 1;
            }
            let item = file_item(&c.row, c.match_source, c.excerpt);
            results.push((c.score, item));
        }
    }

    // Keep the strongest local results while reserving room for every family.
    results.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap_or(std::cmp::Ordering::Equal));
    results.truncate(limit);

    // Order by category for display: Applications, then files/folders.
    fn rank_kind(kind: &str) -> u8 {
        match kind {
            "application" => 0,
            "file" | "folder" => 1,
            _ => 2,
        }
    }
    results.sort_by(|a, b| {
        rank_kind(&a.1.kind)
            .cmp(&rank_kind(&b.1.kind))
            .then_with(|| b.0.partial_cmp(&a.0).unwrap_or(std::cmp::Ordering::Equal))
    });
    results.into_iter().map(|(_, item)| item).collect()
}

#[allow(dead_code)]
fn _touch_timestamp() -> i64 {
    timestamp_secs(None)
}
