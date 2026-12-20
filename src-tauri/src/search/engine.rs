//! Candidate retrieval from SQLite + ranking orchestration.

use std::collections::{HashMap, HashSet};

use base64::Engine as _;
use rusqlite::types::Value;
use rusqlite::{params, params_from_iter, Connection};

use super::query_parser::{folder_alias, parse, ParsedQuery, RecentKind};
use super::ranking::{self, ScoreInput};
use super::SearchResultItem;
use crate::database::repository::{self, AppRow, FileRow};
use crate::database::Database;

const MAX_LOCAL_RESULTS: usize = 10;
const MAX_APPS: usize = 5;
const MAX_FILES: usize = 7;
const MAX_FOLDERS: usize = 4;
const SQL_CANDIDATE_LIMIT: i64 = 500;
const FALLBACK_LIMIT: i64 = 2500;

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
    let location = app
        .shortcut_path
        .clone()
        .unwrap_or_else(|| app.target_path.clone());
    let subtitle = match &app.shortcut_path {
        Some(path) if path.to_lowercase().ends_with(".lnk") => "Application · Start Menu".to_string(),
        Some(_) => "Application".to_string(),
        None => "Application".to_string(),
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
            path: Some(location),
        },
    )
}

struct FileCandidate {
    row: FileRow,
    is_dir: bool,
    score: f64,
}

fn file_item(row: &FileRow) -> SearchResultItem {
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
    }
}

fn escape_like(value: &str) -> String {
    value.replace('\\', "\\\\").replace('%', "\\%").replace('_', "\\_")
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
) -> Option<FileCandidate> {
    let key = format!("file:{}", row.path.to_lowercase());
    let (count, last_used) = usage.get(&key).copied().unwrap_or((0, 0));
    let score = ranking::score(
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
    )?;
    Some(FileCandidate {
        is_dir: row.kind == "folder",
        row,
        score,
    })
}

pub fn search(db: &Database, raw_query: &str) -> Vec<SearchResultItem> {
    let parsed = parse(raw_query);
    if parsed.is_empty() {
        return Vec::new();
    }
    let conn = db.reader();
    let now = ranking::now_secs();
    let usage = repository::usage_map(&conn);
    let mut results: Vec<(f64, SearchResultItem)> = Vec::new();

    // ---------------------------------------------------------------- apps --
    let include_apps = !parsed.files_only
        && !(!parsed.extensions.is_empty() || !parsed.categories.is_empty() || parsed.folder.is_some());
    if include_apps {
        let apps = repository::load_apps(&conn);
        if parsed.recent == Some(RecentKind::Apps) && parsed.terms.is_empty() {
            for (idx, u) in repository::usage_items(&conn, &["application"], MAX_APPS as i64)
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
                if let Some(score) = ranking::score(
                    &ScoreInput {
                        name: &app.name,
                        is_dir: false,
                        is_app: true,
                        dir: app.target_path.rsplit_once('\\').map(|(d, _)| d).unwrap_or(""),
                        modified: 0,
                        usage_count: count,
                        last_used,
                    },
                    &parsed,
                    now,
                ) {
                    scored_apps.push((score, app));
                }
            }
            scored_apps.sort_by(|a, b| {
                b.0.partial_cmp(&a.0)
                    .unwrap_or(std::cmp::Ordering::Equal)
                    .then_with(|| a.1.name.to_lowercase().cmp(&b.1.name.to_lowercase()))
            });
            for (score, app) in scored_apps.into_iter().take(MAX_APPS) {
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
                if let Some(mut c) = score_file(row, &parsed, &usage, now) {
                    // Recently opened order is authoritative for this filter.
                    c.score = 10_000.0 - usage_index as f64;
                    candidates.push(c);
                }
            }
        } else {
            let rows = query_files(&conn, &parsed, true, SQL_CANDIDATE_LIMIT);
            for (row_index, row) in rows.into_iter().enumerate() {
                if seen_ids.insert(row.id) {
                    if let Some(mut c) = score_file(row, &parsed, &usage, now) {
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
                        if let Some(c) = score_file(row, &parsed, &usage, now) {
                            candidates.push(c);
                        }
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
        let mut folder_count = 0usize;
        for c in candidates {
            if c.is_dir {
                if folder_count >= MAX_FOLDERS {
                    continue;
                }
                folder_count += 1;
            } else {
                if file_count >= MAX_FILES {
                    continue;
                }
                file_count += 1;
            }
            let item = file_item(&c.row);
            results.push((c.score, item));
        }
    }

    // Keep the strongest local results while reserving room for every family.
    results.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap_or(std::cmp::Ordering::Equal));
    results.truncate(MAX_LOCAL_RESULTS);

    // Order by category for display: Applications, Files, Folders.
    fn rank_kind(kind: &str) -> u8 {
        match kind {
            "application" => 0,
            "file" => 1,
            "folder" => 2,
            _ => 3,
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
