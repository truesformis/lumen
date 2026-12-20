//! Filesystem watcher wrapper built on `notify`.

use std::sync::mpsc::Sender;

use notify::{Event, RecommendedWatcher};

pub fn create_watcher(tx: Sender<Event>) -> notify::Result<RecommendedWatcher> {
    notify::recommended_watcher(move |result: notify::Result<Event>| {
        if let Ok(event) = result {
            let _ = tx.send(event);
        }
    })
}
