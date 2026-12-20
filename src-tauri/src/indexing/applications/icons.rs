//! Asynchronous icon worker. Extraction runs on its own thread, never during
//! search or while the indexer worker holds its command loop. Results are
//! cached in SQLite together with the icon source they came from.

use std::sync::mpsc::Receiver;
use std::sync::Arc;
use std::thread;

use tauri::{AppHandle, Emitter};

use crate::database::repository;
use crate::database::Database;
use crate::system;

use super::EVENT_APPS_UPDATED;

pub enum IconMsg {
    Scan,
}

const ICON_BATCH: usize = 16;

pub fn spawn_icon_worker(app: AppHandle, db: Arc<Database>, rx: Receiver<IconMsg>) {
    let _ = thread::Builder::new()
        .name("lumen-icons".into())
        .spawn(move || {
            while rx.recv().is_ok() {
                loop {
                    let pending = {
                        let conn = db.reader();
                        repository::pending_icon_apps(&conn)
                    };
                    if pending.is_empty() {
                        break;
                    }
                    let mut processed = 0usize;
                    for batch in pending.chunks(ICON_BATCH) {
                        match rx.try_recv() {
                            // Coalesce duplicate scan requests; keep working.
                            Ok(IconMsg::Scan) | Err(std::sync::mpsc::TryRecvError::Empty) => {}
                            Err(std::sync::mpsc::TryRecvError::Disconnected) => return,
                        }
                        let mut updates: Vec<(i64, Option<Vec<u8>>)> = Vec::with_capacity(batch.len());
                        for app in batch {
                            let icon = system::extract_icon_from_source(
                                &app.icon_source,
                                &app.target_path,
                            );
                            updates.push((app.id, icon));
                        }
                        let checked_at = repository::now_secs();
                        {
                            let mut conn = db.writer();
                            let _ = repository::save_app_icons(&mut conn, &updates, checked_at);
                        }
                        processed += batch.len();
                        let _ = app.emit(EVENT_APPS_UPDATED, ());
                    }
                    if processed == 0 {
                        break;
                    }
                }
            }
        });
}
