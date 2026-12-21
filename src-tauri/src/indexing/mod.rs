//! Background indexing coordinator. One worker thread owns scans, the
//! filesystem watcher and the app catalog refresh; searches never wait on it.

pub mod applications;
pub mod content;
pub mod file_indexer;
pub mod scanner;
pub mod watcher;

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex, RwLock};
use std::time::{Duration, Instant};

use notify::event::{AccessKind, AccessMode};
use notify::{Event, EventKind, RecommendedWatcher, Watcher};
use serde::Serialize;
use tauri::{AppHandle, Emitter};

use crate::database::repository::{self, RootRecord};
use crate::database::Database;

pub const EVENT_INDEX_STATUS: &str = "lumen://index-status";
const LIVE_DEBOUNCE: Duration = Duration::from_millis(450);
const APP_REFRESH_INTERVAL: Duration = Duration::from_secs(300);

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct IndexStatus {
    pub indexing: bool,
    pub phase: String,
    pub current_root: Option<String>,
    pub files_indexed: i64,
    pub roots_ready: usize,
    pub roots_total: usize,
    pub apps_indexed: i64,
    pub last_completed: Option<i64>,
    pub error: Option<String>,
}

impl Default for IndexStatus {
    fn default() -> Self {
        Self {
            indexing: false,
            phase: "idle".into(),
            current_root: None,
            files_indexed: 0,
            roots_ready: 0,
            roots_total: 0,
            apps_indexed: 0,
            last_completed: None,
            error: None,
        }
    }
}

enum WorkerMsg {
    RefreshApps,
    ReconcileAll,
    RootAdded(i64),
    RootRemoved(i64, String),
    ExclusionsChanged,
    LivePaths(Vec<PathBuf>),
}

pub struct IndexManager {
    db: Arc<Database>,
    cmd_tx: Mutex<Sender<WorkerMsg>>,
    cancel: Arc<AtomicBool>,
    status: Arc<Mutex<IndexStatus>>,
    roots: Arc<RwLock<Vec<RootRecord>>>,
    exclusions: Arc<RwLock<HashSet<String>>>,
}

impl IndexManager {
    pub fn start(app: AppHandle, db: Arc<Database>) -> Arc<Self> {
        let (cmd_tx, cmd_rx) = mpsc::channel::<WorkerMsg>();
        let (evt_tx, evt_rx) = mpsc::channel::<Event>();
        let cancel = Arc::new(AtomicBool::new(false));
        let status = Arc::new(Mutex::new(IndexStatus::default()));
        let roots = Arc::new(RwLock::new(Vec::new()));
        let exclusions = Arc::new(RwLock::new(HashSet::new()));

        let manager = Arc::new(Self {
            db: db.clone(),
            cmd_tx: Mutex::new(cmd_tx.clone()),
            cancel: cancel.clone(),
            status: status.clone(),
            roots: roots.clone(),
            exclusions: exclusions.clone(),
        });

        // Initial state from the persisted database. Do not hold the reader
        // guard while calling helpers that open their own reader connection.
        let (root_list, apps) = {
            let conn = db.reader();
            let root_list = repository::list_roots(&conn);
            let apps: i64 = conn
                .query_row("SELECT COUNT(*) FROM apps", [], |r| r.get(0))
                .unwrap_or(0);
            (root_list, apps)
        };
        let exclusion_list = file_indexer::load_exclusions(&db);
        {
            let mut st = status.lock().unwrap();
            st.roots_total = root_list.len();
            st.roots_ready = root_list.iter().filter(|r| r.status == "ready").count();
            st.files_indexed = root_list.iter().map(|r| r.indexed_count).sum();
            st.apps_indexed = apps;
        }
        *roots.write().unwrap() = root_list;
        *exclusions.write().unwrap() = exclusion_list;

        // Content extraction runs on its own worker thread so large documents
        // never delay scans, live updates or searches.
        let (content_tx, content_rx) = mpsc::channel::<content::ContentMsg>();
        content::spawn(db.clone(), cancel.clone(), content_rx);

        // Icons are extracted on their own worker so slow shell lookups never
        // delay discovery, indexing or search.
        let icon_worker = applications::IconWorker::start(app.clone(), db.clone());

        let worker = Worker {
            app,
            db,
            cancel,
            status,
            roots,
            exclusions,
            roots_map: HashMap::new(),
            content_tx,
            icon_worker,
        };
        std::thread::Builder::new()
            .name("lumen-indexer".into())
            .spawn(move || worker.run(cmd_rx, evt_rx, evt_tx, cmd_tx))
            .expect("start indexer worker");

        manager
    }

    pub fn status(&self) -> IndexStatus {
        self.status.lock().unwrap().clone()
    }

    fn send(&self, msg: WorkerMsg) {
        let guard = self.cmd_tx.lock().unwrap_or_else(|e| e.into_inner());
        let _ = guard.send(msg);
    }

    pub fn refresh_apps(&self) {
        self.send(WorkerMsg::RefreshApps);
    }

    pub fn reindex_all(&self) {
        self.cancel.store(false, Ordering::SeqCst);
        self.send(WorkerMsg::ReconcileAll);
    }

    pub fn root_added(&self, id: i64) {
        self.cancel.store(false, Ordering::SeqCst);
        self.send(WorkerMsg::RootAdded(id));
    }

    pub fn root_removed(&self, id: i64, path: String) {
        self.reload_roots_cache();
        self.send(WorkerMsg::RootRemoved(id, path));
    }

    pub fn exclusions_changed(&self) {
        let exclusions = file_indexer::load_exclusions(&self.db);
        *self.exclusions.write().unwrap() = exclusions;
        self.cancel.store(false, Ordering::SeqCst);
        self.send(WorkerMsg::ExclusionsChanged);
    }

    pub fn cancel(&self) {
        self.cancel.store(true, Ordering::SeqCst);
        let mut st = self.status.lock().unwrap();
        if st.indexing {
            st.phase = "cancelling".into();
        }
    }

    pub fn path_changed(&self, path: PathBuf) {
        self.send(WorkerMsg::LivePaths(vec![path]));
    }

    pub fn reload_roots_cache(&self) {
        let conn = self.db.reader();
        *self.roots.write().unwrap() = repository::list_roots(&conn);
    }
}

struct Worker {
    app: AppHandle,
    db: Arc<Database>,
    cancel: Arc<AtomicBool>,
    status: Arc<Mutex<IndexStatus>>,
    roots: Arc<RwLock<Vec<RootRecord>>>,
    exclusions: Arc<RwLock<HashSet<String>>>,
    roots_map: HashMap<i64, PathBuf>,
    content_tx: Sender<content::ContentMsg>,
    icon_worker: applications::IconWorker,
}

impl Worker {
    fn request_content_scan(&self) {
        let _ = self.content_tx.send(content::ContentMsg::Scan);
    }

    fn emit_status(&self) {
        let snapshot = self.status.lock().unwrap().clone();
        let _ = self.app.emit(EVENT_INDEX_STATUS, snapshot);
    }

    fn update_totals(&self) {
        let conn = self.db.reader();
        let root_list = repository::list_roots(&conn);
        let apps: i64 = conn
            .query_row("SELECT COUNT(*) FROM apps", [], |r| r.get(0))
            .unwrap_or(0);
        let mut st = self.status.lock().unwrap();
        st.roots_total = root_list.len();
        st.roots_ready = root_list.iter().filter(|r| r.status == "ready").count();
        st.files_indexed = root_list.iter().map(|r| r.indexed_count).sum();
        st.apps_indexed = apps;
        drop(st);
        *self.roots.write().unwrap() = root_list;
    }

    fn reload_roots_map(&mut self, watcher: &mut Option<RecommendedWatcher>) {
        let conn = self.db.reader();
        let list = repository::list_roots(&conn);
        drop(conn);
        let mut map = HashMap::new();
        for root in &list {
            map.insert(root.id, PathBuf::from(&root.path));
            if !self.roots_map.contains_key(&root.id) {
                if let Some(w) = watcher.as_mut() {
                    if let Err(error) = w.watch(Path::new(&root.path), notify::RecursiveMode::Recursive) {
                        crate::elog!("lumen: watcher could not watch {}: {error}", root.path);
                    }
                }
            }
        }
        for (id, path) in &self.roots_map {
            if !map.contains_key(id) {
                if let Some(w) = watcher.as_mut() {
                    let _ = w.unwatch(path);
                }
            }
        }
        self.roots_map = map;
        *self.roots.write().unwrap() = list;
    }

    fn run(
        mut self,
        cmd_rx: Receiver<WorkerMsg>,
        evt_rx: Receiver<Event>,
        evt_tx: Sender<Event>,
        initial_tx: Sender<WorkerMsg>,
    ) {
        #[cfg(target_os = "windows")]
        crate::system::lower_thread_priority();
        let watcher_result = watcher::create_watcher(evt_tx);
        let mut watcher: Option<RecommendedWatcher> = match watcher_result {
            Ok(w) => Some(w),
            Err(error) => {
                crate::elog!("lumen: filesystem watcher unavailable: {error}");
                None
            }
        };
        self.reload_roots_map(&mut watcher);
        self.update_totals();
        self.emit_status();

        // Initial work: refresh the app catalog, then reconcile roots in the
        // background. The persisted index answers searches immediately.
        let _ = initial_tx.send(WorkerMsg::RefreshApps);
        let _ = initial_tx.send(WorkerMsg::ReconcileAll);

        let mut pending: Vec<PathBuf> = Vec::new();
        let mut last_event: Option<Instant> = None;
        let mut last_app_refresh = Instant::now();

        loop {
            // Periodic application refresh keeps the catalog current when apps
            // are installed or removed while Lumen is running.
            if last_app_refresh.elapsed() >= APP_REFRESH_INTERVAL {
                last_app_refresh = Instant::now();
                self.handle_command(WorkerMsg::RefreshApps, &mut watcher);
            }
            let timeout = if pending.is_empty() {
                Duration::from_millis(200)
            } else {
                Duration::from_millis(60)
            };
            match cmd_rx.recv_timeout(timeout) {
                Ok(msg) => {
                    // Flush live events first so they are not delayed behind a scan.
                    if !pending.is_empty() {
                        self.flush_live(&mut pending);
                        last_event = None;
                    }
                    self.handle_command(msg, &mut watcher);
                    // Commands may return immediately; keep processing.
                }
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => break,
            }

            let mut got_event = false;
            while let Ok(event) = evt_rx.try_recv() {
                if is_ignored_event(&event) {
                    continue;
                }
                for path in event.paths {
                    // The FTS index lives in AppData, outside watched roots,
                    // but ignore any path not under a root defensively.
                    pending.push(path);
                }
                got_event = true;
            }
            if got_event {
                last_event = Some(Instant::now());
            }
            if !pending.is_empty()
                && last_event
                    .map(|t| t.elapsed() >= LIVE_DEBOUNCE)
                    .unwrap_or(true)
            {
                self.flush_live(&mut pending);
                last_event = None;
            }
        }
    }

    fn flush_live(&mut self, pending: &mut Vec<PathBuf>) {
        let paths: Vec<PathBuf> = pending.drain(..).collect();
        let exclusions = self.exclusions.read().unwrap().clone();
        let roots_snapshot = self.roots.read().unwrap().clone();
        let Some(watcher_guard) = self.roots_map.clone().into_iter().next().map(|_| ()) else {
            return;
        };
        let _ = watcher_guard;
        let mut touched_roots: HashSet<i64> = HashSet::new();
        for path in paths {
            let Some((root_id, root_path)) = roots_snapshot
                .iter()
                .filter_map(|r| {
                    let rp = PathBuf::from(&r.path);
                    if path.starts_with(&rp) { Some((r.id, rp)) } else { None }
                })
                .max_by_key(|(_, rp)| rp.components().count())
            else {
                continue;
            };
            if file_indexer::apply_live_path(&self.db, root_id, &root_path, &path, &exclusions).is_ok() {
                touched_roots.insert(root_id);
            }
        }
        if !touched_roots.is_empty() {
            self.update_totals();
            self.emit_status();
            self.request_content_scan();
        }
    }

    fn handle_command(&mut self, msg: WorkerMsg, watcher: &mut Option<RecommendedWatcher>) {
        match msg {
            WorkerMsg::RefreshApps => {
                let started = Instant::now();
                match applications::refresh_apps(&self.db) {
                    Ok(report) => {
                        crate::elog!(
                            "lumen: application catalog refreshed: {} apps ({} added, {} updated, {} removed, {} icons pending) in {} ms",
                            report.total,
                            report.inserted,
                            report.updated,
                            report.removed,
                            report.icons_pending,
                            started.elapsed().as_millis()
                        );
                        if report.icons_pending > 0 {
                            self.icon_worker.scan();
                        }
                        self.update_totals();
                        self.emit_status();
                        // Results already on screen refresh their metadata and
                        // show cached icons as soon as they are stored.
                        let _ = self.app.emit(applications::EVENT_APPS_UPDATED, ());
                    }
                    Err(error) => {
                        crate::elog!("lumen: app discovery failed: {error}");
                    }
                }
            }
            WorkerMsg::ReconcileAll => {
                self.reload_roots_map(watcher);
                self.reconcile_roots(None);
            }
            WorkerMsg::RootAdded(id) => {
                self.reload_roots_map(watcher);
                self.reconcile_roots(Some(id));
            }
            WorkerMsg::RootRemoved(id, old_path) => {
                if let Some(w) = watcher.as_mut() {
                    let _ = w.unwatch(Path::new(&old_path));
                }
                self.roots_map.remove(&id);
                self.reload_roots_map(watcher);
                self.update_totals();
                self.emit_status();
            }
            WorkerMsg::ExclusionsChanged => {
                let exclusions = file_indexer::load_exclusions(&self.db);
                *self.exclusions.write().unwrap() = exclusions;
                // Exclusions changed: recompute each root so newly excluded
                // entries disappear and no-longer-excluded entries return.
                self.reload_roots_map(watcher);
                self.reconcile_roots(None);
            }
            WorkerMsg::LivePaths(paths) => {
                let exclusions = self.exclusions.read().unwrap().clone();
                let roots_snapshot = self.roots.read().unwrap().clone();
                for path in paths {
                    let Some((root_id, root_path)) = roots_snapshot
                        .iter()
                        .filter_map(|r| {
                            let rp = PathBuf::from(&r.path);
                            if path.starts_with(&rp) { Some((r.id, rp)) } else { None }
                        })
                        .max_by_key(|(_, rp)| rp.components().count())
                    else {
                        continue;
                    };
                    let _ = file_indexer::apply_live_path(&self.db, root_id, &root_path, &path, &exclusions);
                }
                self.update_totals();
                self.emit_status();
                self.request_content_scan();
            }
        }
    }

    fn reconcile_roots(&mut self, only: Option<i64>) {
        self.cancel.store(false, Ordering::SeqCst);
        let exclusions = self.exclusions.read().unwrap().clone();
        let roots_snapshot = self.roots.read().unwrap().clone();
        let targets: Vec<RootRecord> = roots_snapshot
            .into_iter()
            .filter(|r| only.map_or(true, |id| r.id == id))
            .collect();
        {
            let mut st = self.status.lock().unwrap();
            st.indexing = true;
            st.phase = "scanning".into();
            st.error = None;
        }
        self.emit_status();

        for (idx, root) in targets.iter().enumerate() {
            if self.cancel.load(Ordering::SeqCst) {
                break;
            }
            {
                let mut st = self.status.lock().unwrap();
                if matches!(st.phase.as_str(), "cancelling") {
                    st.phase = "scanning".into();
                }
                st.current_root = Some(root.label.clone());
            }
            self.emit_status();
            let root_path = PathBuf::from(&root.path);
            match file_indexer::reconcile_root(&self.db, root.id, &root_path, &exclusions, &self.cancel) {
                Ok((changed, deleted, renamed, total)) => {
                    crate::elog!(
                        "lumen: indexed {}: {total} entries ({changed} changed, {deleted} removed, {renamed} renamed)",
                        root.label
                    );
                }
                Err(error) => {
                    crate::elog!("lumen: index error for {}: {error}", root.label);
                    self.status.lock().unwrap().error = Some(error);
                }
            }
            self.update_totals();
            let mut st = self.status.lock().unwrap();
            st.current_root = Some(format!("{}/{}", idx + 1, targets.len()));
            drop(st);
            self.emit_status();
        }

        let cancelled = self.cancel.load(Ordering::SeqCst);
        {
            let mut st = self.status.lock().unwrap();
            st.indexing = false;
            st.phase = if cancelled { "cancelled".into() } else { "idle".into() };
            st.current_root = None;
            if !cancelled {
                st.last_completed = Some(repository::now_secs());
            }
        }
        self.update_totals();
        self.emit_status();
        // Backfill or refresh document contents after every reconciliation.
        self.request_content_scan();
    }
}

fn is_ignored_event(event: &Event) -> bool {
    match &event.kind {
        EventKind::Access(AccessKind::Close(AccessMode::Write)) => false,
        EventKind::Access(_) => true,
        EventKind::Other => true,
        _ => false,
    }
}
