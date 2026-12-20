//! Installed-application discovery, deduplication and catalog refresh.
//!
//! Sources are scanned once per refresh on the background indexer thread:
//! Start Menu shortcuts, registry App Paths / installed-app entries, packaged
//! (Store/MSIX) applications and a small built-in Windows hint list. Icons are
//! extracted later by the icon worker and cached in SQLite.

pub mod builtin;
pub mod icons;
pub mod merge;
pub mod packaged;
pub mod registry;
pub mod shortcuts;

#[cfg(test)]
mod tests;

use std::sync::mpsc::{self, Sender};
use std::sync::Arc;

use tauri::AppHandle;

use crate::database::repository::{self, AppRecord, AppSyncReport};
use crate::database::Database;

use builtin::builtin_candidates;
use merge::{merge_candidates, AppCandidate};
use packaged::discover_packaged;
use registry::discover_registry;
use shortcuts::discover_start_menu;

pub const EVENT_APPS_UPDATED: &str = "lumen://apps-updated";

pub(crate) const PRIORITY_START_MENU_USER: u32 = 100;
pub(crate) const PRIORITY_START_MENU_ALL_USERS: u32 = 95;
pub(crate) const PRIORITY_PACKAGED: u32 = 90;
pub(crate) const PRIORITY_LAUNCH_MIN: u32 = 90;
pub(crate) const PRIORITY_REGISTRY_UNINSTALL: u32 = 80;
pub(crate) const PRIORITY_REGISTRY_APP_PATHS: u32 = 70;
pub(crate) const PRIORITY_BUILTIN: u32 = 60;

/// Collect and merge every discovery source. Pure with respect to SQLite and
/// safe to call from tests with injected candidates.
pub fn build_catalog(
    start_menu: Vec<AppCandidate>,
    registry: Vec<AppCandidate>,
    packaged: Vec<AppCandidate>,
    builtins: Vec<AppCandidate>,
) -> Vec<AppRecord> {
    let mut candidates = Vec::new();
    candidates.extend(start_menu);
    candidates.extend(packaged);
    candidates.extend(registry);
    candidates.extend(builtins);
    merge_candidates(candidates)
}

pub fn discover_catalog() -> Vec<AppRecord> {
    build_catalog(
        discover_start_menu(),
        discover_registry(),
        discover_packaged(),
        builtin_candidates(),
    )
}

/// Refresh the persistent application catalog. Preserves file/content
/// indexes and application ids; only metadata and stale rows change.
pub fn refresh_apps(db: &Database) -> Result<AppSyncReport, String> {
    let catalog = discover_catalog();
    let mut writer = db.writer();
    let report = repository::sync_apps(&mut writer, &catalog)?;
    drop(writer);
    Ok(report)
}

pub struct IconWorker {
    tx: Sender<icons::IconMsg>,
}

impl IconWorker {
    pub fn start(app: AppHandle, db: Arc<Database>) -> Self {
        let (tx, rx) = mpsc::channel();
        icons::spawn_icon_worker(app, db, rx);
        Self { tx }
    }

    pub fn scan(&self) {
        let _ = self.tx.send(icons::IconMsg::Scan);
    }
}
