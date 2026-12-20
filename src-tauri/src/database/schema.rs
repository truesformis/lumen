//! SQLite schema for Lumen's local catalog, file index, roots and usage data.

use rusqlite::Connection;

pub const SCHEMA_VERSION: i64 = 2;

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
    updated_at INTEGER NOT NULL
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
    indexed_at INTEGER NOT NULL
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

CREATE TABLE IF NOT EXISTS usage (
    item_key TEXT PRIMARY KEY,
    kind TEXT NOT NULL,
    label TEXT NOT NULL,
    target TEXT NOT NULL,
    count INTEGER NOT NULL DEFAULT 1,
    last_used INTEGER NOT NULL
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
    let migrate = matches!(previous, Some(v) if v != SCHEMA_VERSION);
    if migrate {
        // The FTS table definition changed; recreate and rebuild it from the
        // existing files table so the file index itself is preserved.
        conn.execute_batch(
            "DROP TRIGGER IF EXISTS files_ai; DROP TRIGGER IF EXISTS files_ad;
             DROP TRIGGER IF EXISTS files_au; DROP TABLE IF EXISTS files_fts;",
        )?;
    }
    conn.execute_batch(SCHEMA_SQL)?;
    if migrate {
        conn.execute("INSERT INTO files_fts(files_fts) VALUES ('rebuild')", [])?;
    }
    conn.execute(
        "INSERT OR REPLACE INTO meta(key, value) VALUES ('schema_version', ?1)",
        [SCHEMA_VERSION.to_string()],
    )?;
    for pattern in DEFAULT_EXCLUSIONS {
        conn.execute(
            "INSERT OR IGNORE INTO exclusions(pattern, builtin) VALUES (?1, 1)",
            [pattern],
        )?;
    }
    Ok(())
}

pub fn configure_connection(conn: &Connection) -> rusqlite::Result<()> {
    conn.execute_batch(
        "PRAGMA foreign_keys = ON; PRAGMA busy_timeout = 5000; PRAGMA synchronous = NORMAL;",
    )
}
