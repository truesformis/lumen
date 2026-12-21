//! Key/value application settings stored in the local SQLite database.

use rusqlite::{params, Connection, OptionalExtension};

pub fn get(conn: &Connection, key: &str) -> Option<String> {
    conn.query_row(
        "SELECT value FROM app_settings WHERE key = ?1",
        params![key],
        |row| row.get::<_, String>(0),
    )
    .optional()
    .ok()
    .flatten()
}

pub fn set(conn: &Connection, key: &str, value: &str) -> Result<(), String> {
    conn.execute(
        "INSERT INTO app_settings(key, value) VALUES (?1, ?2)
         ON CONFLICT(key) DO UPDATE SET value = excluded.value",
        params![key, value],
    )
    .map(|_| ())
    .map_err(|e| format!("Could not save the setting: {e}"))
}

pub fn delete(conn: &Connection, key: &str) -> Result<(), String> {
    conn.execute("DELETE FROM app_settings WHERE key = ?1", params![key])
        .map(|_| ())
        .map_err(|e| format!("Could not update the setting: {e}"))
}

pub fn get_bool(conn: &Connection, key: &str, default: bool) -> bool {
    match get(conn, key).as_deref() {
        Some("1") | Some("true") => true,
        Some("0") | Some("false") => false,
        _ => default,
    }
}

pub fn set_bool(conn: &Connection, key: &str, value: bool) -> Result<(), String> {
    set(conn, key, if value { "1" } else { "0" })
}

pub fn get_i64(conn: &Connection, key: &str, default: i64) -> i64 {
    get(conn, key)
        .and_then(|value| value.parse::<i64>().ok())
        .unwrap_or(default)
}

pub fn set_i64(conn: &Connection, key: &str, value: i64) -> Result<(), String> {
    set(conn, key, &value.to_string())
}
