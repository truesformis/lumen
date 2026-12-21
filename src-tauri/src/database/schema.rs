//! SQLite schema for Lumen's local catalog, file index, roots and usage data.

use rusqlite::Connection;

pub const SCHEMA_VERSION: i64 = 6;

pub const SCHEMA_SQL: &str = r#"
CREATE TABLE IF NOT EXISTS meta (
    key TEXT PRIMARY KEY,
    value TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS apps (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    app_key TEXT NOT NULL UNIQUE,
    name TEXT NOT NULL,
    name_lower TEXT NOT NULL,
    target_path TEXT NOT NULL,
    shortcut_path TEXT,
    arguments TEXT NOT NULL DEFAULT '',
    working_dir TEXT,
    source TEXT NOT NULL,
    icon_png BLOB,
    can_elevate INTEGER NOT NULL DEFAULT 0,
    updated_at INTEGER NOT NULL,
    discovery_source TEXT NOT NULL DEFAULT '',
    publisher TEXT NOT NULL DEFAULT '',
    install_location TEXT NOT NULL DEFAULT '',
    app_identifier TEXT NOT NULL DEFAULT '',
    launch_kind TEXT NOT NULL DEFAULT 'executable',
    aliases TEXT NOT NULL DEFAULT '[]',
    icon_source TEXT NOT NULL DEFAULT '',
    icon_checked_at INTEGER NOT NULL DEFAULT 0,
    last_discovered_at INTEGER NOT NULL DEFAULT 0
);

CREATE TABLE IF NOT EXISTS roots (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    path TEXT NOT NULL UNIQUE COLLATE NOCASE,
    label TEXT NOT NULL,
    is_default INTEGER NOT NULL DEFAULT 0,
    added_at INTEGER NOT NULL
);

CREATE TABLE IF NOT EXISTS root_state (
    root_id INTEGER PRIMARY KEY REFERENCES roots(id) ON DELETE CASCADE,
    status TEXT NOT NULL DEFAULT 'pending',
    last_scan_started INTEGER,
    last_scan_completed INTEGER,
    indexed_count INTEGER NOT NULL DEFAULT 0
);

CREATE TABLE IF NOT EXISTS exclusions (
    pattern TEXT PRIMARY KEY COLLATE NOCASE,
    builtin INTEGER NOT NULL DEFAULT 0
);

CREATE TABLE IF NOT EXISTS files (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    root_id INTEGER NOT NULL,
    path TEXT NOT NULL UNIQUE COLLATE NOCASE,
    name TEXT NOT NULL,
    name_lower TEXT NOT NULL,
    dir TEXT NOT NULL,
    dir_lower TEXT NOT NULL,
    ext TEXT NOT NULL DEFAULT '',
    kind TEXT NOT NULL,
    category TEXT NOT NULL,
    modified INTEGER NOT NULL DEFAULT 0,
    size INTEGER NOT NULL DEFAULT 0,
    indexed_at INTEGER NOT NULL,
    created INTEGER NOT NULL DEFAULT 0,
    hidden INTEGER NOT NULL DEFAULT 0
);

CREATE INDEX IF NOT EXISTS files_root_idx ON files(root_id);
CREATE INDEX IF NOT EXISTS files_ext_idx ON files(ext);
CREATE INDEX IF NOT EXISTS files_category_idx ON files(category);
CREATE INDEX IF NOT EXISTS files_modified_idx ON files(modified DESC);
CREATE INDEX IF NOT EXISTS files_name_lower_idx ON files(name_lower);
CREATE INDEX IF NOT EXISTS files_kind_idx ON files(kind);

CREATE VIRTUAL TABLE IF NOT EXISTS files_fts USING fts5(
    name,
    content='files',
    content_rowid='id',
    tokenize='trigram'
);

CREATE TRIGGER IF NOT EXISTS files_ai AFTER INSERT ON files BEGIN
    INSERT INTO files_fts(rowid, name) VALUES (new.id, new.name);
END;

CREATE TRIGGER IF NOT EXISTS files_ad AFTER DELETE ON files BEGIN
    INSERT INTO files_fts(files_fts, rowid, name) VALUES ('delete', old.id, old.name);
END;

CREATE TRIGGER IF NOT EXISTS files_au AFTER UPDATE OF name ON files BEGIN
    INSERT INTO files_fts(files_fts, rowid, name) VALUES ('delete', old.id, old.name);
    INSERT INTO files_fts(rowid, name) VALUES (new.id, new.name);
END;

CREATE TABLE IF NOT EXISTS file_content (
    file_id INTEGER PRIMARY KEY,
    body TEXT NOT NULL DEFAULT '',
    status TEXT NOT NULL DEFAULT 'empty',
    size INTEGER NOT NULL DEFAULT 0,
    modified INTEGER NOT NULL DEFAULT 0,
    char_count INTEGER NOT NULL DEFAULT 0,
    updated_at INTEGER NOT NULL DEFAULT 0
);

CREATE VIRTUAL TABLE IF NOT EXISTS content_fts USING fts5(
    body,
    content='file_content',
    content_rowid='file_id',
    tokenize='unicode61 remove_diacritics 2'
);

CREATE TRIGGER IF NOT EXISTS content_fts_ai AFTER INSERT ON file_content BEGIN
    INSERT INTO content_fts(rowid, body) VALUES (new.file_id, new.body);
END;

CREATE TRIGGER IF NOT EXISTS content_fts_ad AFTER DELETE ON file_content BEGIN
    INSERT INTO content_fts(content_fts, rowid, body) VALUES ('delete', old.file_id, old.body);
END;

CREATE TRIGGER IF NOT EXISTS content_fts_au AFTER UPDATE OF body ON file_content BEGIN
    INSERT INTO content_fts(content_fts, rowid, body) VALUES ('delete', old.file_id, old.body);
    INSERT INTO content_fts(rowid, body) VALUES (new.file_id, new.body);
END;

-- Keep the content index tied to the file index: any deletion of a files row
-- (single file, folder prefix, root removal, rebuild) drops its content too.
CREATE TRIGGER IF NOT EXISTS files_content_ad AFTER DELETE ON files BEGIN
    DELETE FROM file_content WHERE file_id = old.id;
END;

CREATE TABLE IF NOT EXISTS file_hashes (
    file_id INTEGER PRIMARY KEY REFERENCES files(id) ON DELETE CASCADE,
    size INTEGER NOT NULL,
    modified INTEGER NOT NULL,
    sha256 TEXT NOT NULL,
    hashed_at INTEGER NOT NULL DEFAULT 0
);

CREATE INDEX IF NOT EXISTS file_hashes_sha_idx ON file_hashes(sha256);

CREATE TABLE IF NOT EXISTS usage (
    item_key TEXT PRIMARY KEY,
    kind TEXT NOT NULL,
    label TEXT NOT NULL,
    target TEXT NOT NULL,
    count INTEGER NOT NULL DEFAULT 1,
    last_used INTEGER NOT NULL
);

-- Milestone 7: clipboard history, local settings, exchange-rate cache and
-- web-search cache. These tables are added additively; existing data stays.
CREATE TABLE IF NOT EXISTS clipboard_entries (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    kind TEXT NOT NULL,
    text_content TEXT,
    file_paths TEXT,
    image_png BLOB,
    image_width INTEGER NOT NULL DEFAULT 0,
    image_height INTEGER NOT NULL DEFAULT 0,
    preview TEXT NOT NULL DEFAULT '',
    byte_size INTEGER NOT NULL DEFAULT 0,
    hash TEXT NOT NULL,
    source_app TEXT NOT NULL DEFAULT '',
    pinned INTEGER NOT NULL DEFAULT 0,
    created_at INTEGER NOT NULL,
    updated_at INTEGER NOT NULL
);

CREATE INDEX IF NOT EXISTS clipboard_entries_hash_idx ON clipboard_entries(hash);
CREATE INDEX IF NOT EXISTS clipboard_entries_created_idx ON clipboard_entries(created_at DESC);

CREATE TABLE IF NOT EXISTS app_settings (
    key TEXT PRIMARY KEY,
    value TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS currency_rates (
    quote TEXT PRIMARY KEY,
    rate REAL NOT NULL,
    rate_date TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS web_search_cache (
    cache_key TEXT PRIMARY KEY,
    provider TEXT NOT NULL,
    language TEXT NOT NULL,
    query TEXT NOT NULL,
    results_json TEXT NOT NULL,
    fetched_at INTEGER NOT NULL
);
"#;

/// Directory names skipped by default. Stored in `exclusions` and editable.
pub const DEFAULT_EXCLUSIONS: &[&str] = &[
    "windows",
    "program files",
    "program files (x86)",
    "programdata",
    "appdata",
    "application data",
    "local settings",
    "system volume information",
    "$recycle.bin",
    "recovery",
    "perflogs",
    "msocache",
    "$windows.~bt",
    "windowsapps",
    "config.msi",
    "node_modules",
    ".git",
    "target",
];

pub fn init(conn: &Connection) -> rusqlite::Result<()> {
    conn.execute_batch(
        "PRAGMA journal_mode = WAL; PRAGMA synchronous = NORMAL; PRAGMA foreign_keys = ON; PRAGMA busy_timeout = 5000;",
    )?;
    let previous: Option<i64> = conn
        .query_row(
            "SELECT value FROM meta WHERE key = 'schema_version'",
            [],
            |r| r.get::<_, String>(0),
        )
        .ok()
        .and_then(|v| v.parse().ok());
    // Version 2 switched the filename index to the trigram tokenizer, so only
    // databases older than that need the filename FTS table rebuilt. Later
    // migrations are additive: the file index and usage history are preserved.
    let rebuild_name_fts = matches!(previous, Some(v) if v < 2);
    if rebuild_name_fts {
        conn.execute_batch(
            "DROP TRIGGER IF EXISTS files_ai; DROP TRIGGER IF EXISTS files_ad;
             DROP TRIGGER IF EXISTS files_au; DROP TABLE IF EXISTS files_fts;",
        )?;
    }
    conn.execute_batch(SCHEMA_SQL)?;
    // Version 4 extends the application catalog additively. Existing rows and
    // the file/content indexes are kept and the old catalog is backfilled so
    // it stays usable until the background discovery replaces it.
    ensure_file_columns(conn)?;
    let added_app_columns = ensure_app_columns(conn)?;
    if added_app_columns || matches!(previous, Some(v) if v < 4) {
        backfill_app_columns(conn)?;
    }
    if rebuild_name_fts {
        conn.execute("INSERT INTO files_fts(files_fts) VALUES ('rebuild')", [])?;
    }
    if previous != Some(SCHEMA_VERSION) {
        conn.execute(
            "INSERT OR REPLACE INTO meta(key, value) VALUES ('schema_version', ?1)",
            [SCHEMA_VERSION.to_string()],
        )?;
    }
    for pattern in DEFAULT_EXCLUSIONS {
        conn.execute(
            "INSERT OR IGNORE INTO exclusions(pattern, builtin) VALUES (?1, 1)",
            [pattern],
        )?;
    }
    Ok(())
}

fn ensure_column(
    conn: &Connection,
    table: &str,
    column: &str,
    definition: &str,
) -> rusqlite::Result<bool> {
    let mut stmt = conn.prepare(&format!("PRAGMA table_info({table})"))?;
    let mut rows = stmt.query([])?;
    let mut exists = false;
    while let Some(row) = rows.next()? {
        let name: String = row.get(1)?;
        if name.eq_ignore_ascii_case(column) {
            exists = true;
            break;
        }
    }
    drop(rows);
    drop(stmt);
    if !exists {
        conn.execute_batch(&format!("ALTER TABLE {table} ADD COLUMN {column} {definition}"))?;
    }
    Ok(!exists)
}

/// Milestone 10 additive file metadata: creation time and hidden attribute.
/// Existing rows are kept; `created` is backfilled from `modified` once so
/// creation-date searches work before the next background rescan.
fn ensure_file_columns(conn: &Connection) -> rusqlite::Result<bool> {
    let added_created = ensure_column(conn, "files", "created", "INTEGER NOT NULL DEFAULT 0")?;
    ensure_column(conn, "files", "hidden", "INTEGER NOT NULL DEFAULT 0")?;
    if added_created {
        conn.execute("UPDATE files SET created = modified WHERE created = 0", [])?;
    }
    if added_created {
        conn.execute_batch(
            "CREATE INDEX IF NOT EXISTS files_created_idx ON files(created DESC);
             CREATE INDEX IF NOT EXISTS files_size_idx ON files(size);",
        )?;
    }
    Ok(added_created)
}

fn ensure_app_columns(conn: &Connection) -> rusqlite::Result<bool> {
    let columns: &[(&str, &str)] = &[
        ("discovery_source", "TEXT NOT NULL DEFAULT ''"),
        ("publisher", "TEXT NOT NULL DEFAULT ''"),
        ("install_location", "TEXT NOT NULL DEFAULT ''"),
        ("app_identifier", "TEXT NOT NULL DEFAULT ''"),
        ("launch_kind", "TEXT NOT NULL DEFAULT ''"),
        ("aliases", "TEXT NOT NULL DEFAULT '[]'"),
        ("icon_source", "TEXT NOT NULL DEFAULT ''"),
        ("icon_checked_at", "INTEGER NOT NULL DEFAULT 0"),
        ("last_discovered_at", "INTEGER NOT NULL DEFAULT 0"),
    ];
    let mut added = false;
    for (column, definition) in columns {
        added |= ensure_column(conn, "apps", column, definition)?;
    }
    Ok(added)
}

fn backfill_app_columns(conn: &Connection) -> rusqlite::Result<()> {
    conn.execute_batch(
        "UPDATE apps SET
            discovery_source = CASE
                WHEN discovery_source != '' THEN discovery_source
                WHEN source LIKE 'Start Menu%' THEN 'start_menu'
                WHEN app_key LIKE 'reg:%' THEN 'registry_app_paths'
                WHEN source = 'Windows' THEN 'builtin'
                ELSE 'legacy' END,
            launch_kind = CASE
                WHEN launch_kind != '' THEN launch_kind
                WHEN lower(target_path) LIKE 'ms-%:%' THEN 'protocol'
                WHEN shortcut_path IS NOT NULL AND shortcut_path != '' THEN 'shortcut'
                ELSE 'executable' END,
            app_identifier = CASE WHEN app_identifier = '' THEN app_key ELSE app_identifier END,
            icon_source = CASE
                WHEN icon_source = '' THEN COALESCE(NULLIF(shortcut_path, ''), target_path)
                ELSE icon_source END,
            icon_checked_at = CASE
                WHEN icon_checked_at = 0 AND icon_png IS NOT NULL THEN updated_at
                ELSE icon_checked_at END,
            last_discovered_at = CASE
                WHEN last_discovered_at = 0 THEN updated_at
                ELSE last_discovered_at END;",
    )
}

pub fn configure_connection(conn: &Connection) -> rusqlite::Result<()> {
    conn.execute_batch(
        "PRAGMA foreign_keys = ON; PRAGMA busy_timeout = 5000; PRAGMA synchronous = NORMAL;",
    )
}
