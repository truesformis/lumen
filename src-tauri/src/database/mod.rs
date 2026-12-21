//! Local SQLite storage. A dedicated writer connection is shared by the
//! indexer and commands; searches use a separate WAL reader connection.

pub mod repository;
pub mod schema;
pub mod settings;

use std::path::{Path, PathBuf};
use std::sync::Mutex;

use rusqlite::Connection;

pub struct Database {
    #[allow(dead_code)]
    pub path: PathBuf,
    reader: Mutex<Connection>,
    writer: Mutex<Connection>,
}

impl Database {
    pub fn open(path: &Path) -> Result<Self, String> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).map_err(|e| format!("create data dir: {e}"))?;
        }
        let mut writer = Connection::open(path).map_err(|e| format!("open database: {e}"))?;
        schema::init(&writer).map_err(|e| format!("init schema: {e}"))?;
        let reader = Connection::open(path).map_err(|e| format!("open reader: {e}"))?;
        schema::configure_connection(&reader).map_err(|e| format!("configure reader: {e}"))?;
        let db = Self {
            path: path.to_path_buf(),
            reader: Mutex::new(reader),
            writer: Mutex::new(writer),
        };
        // Recover from an interrupted indexing run: the stored index stays
        // usable, and roots left in "scanning" are reconciled again later.
        {
            let w = db.writer();
            let _ = w.execute(
                "UPDATE root_state SET status = 'pending' WHERE status = 'scanning'",
                [],
            );
        }
        Ok(db)
    }

    pub fn reader(&self) -> std::sync::MutexGuard<'_, Connection> {
        self.reader.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub fn writer(&self) -> std::sync::MutexGuard<'_, Connection> {
        self.writer.lock().unwrap_or_else(|e| e.into_inner())
    }
}
