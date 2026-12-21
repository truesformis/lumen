//! Automatic updates built on the official Tauri updater plugin.
//!
//! The plugin is registered with the configuration from `tauri.conf.json`
//! (`plugins.updater`). Signing keys and endpoints are empty in the repository
//! by default: this module reports `not_configured` until a real public key
//! and HTTPS endpoint are set (or supplied through `LUMEN_UPDATER_PUBKEY` /
//! `LUMEN_UPDATER_ENDPOINTS` for a development build). Downloads are verified
//! against the configured public key before any installer runs; user data in
//! `%APPDATA%\com.lumen.launcher` is never touched by an update.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, Manager};
use tauri_plugin_updater::{Update, UpdaterExt};
use url::Url;

use crate::database::{settings, Database};

pub const EVENT_UPDATE_AVAILABLE: &str = "lumen://update-available";
pub const EVENT_UPDATE_PROGRESS: &str = "lumen://update-progress";
const KEY_POSTPONED_VERSION: &str = "updates.postponed_version";
const MAX_ENDPOINTS: usize = 5;
const AUTO_CHECK_DELAY: Duration = Duration::from_secs(12);

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct UpdateInfo {
    pub version: String,
    pub current_version: String,
    pub notes: Option<String>,
    pub date: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateStatus {
    pub current_version: String,
    pub configured: bool,
    /// "idle" | "not_configured" | "up_to_date" | "available" | "downloading"
    /// | "installing" | "error" | "signature_error"
    pub state: String,
    pub available: Option<UpdateInfo>,
    pub postponed_version: Option<String>,
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateProgress {
    /// "downloading" | "verifying" | "installing" | "error"
    pub phase: String,
    pub downloaded: u64,
    pub total: Option<u64>,
    pub percent: Option<f64>,
    pub message: Option<String>,
}

#[derive(Default, Clone)]
struct Stage {
    state: Option<String>,
    error: Option<String>,
}

#[derive(Default)]
pub struct UpdateState {
    pending: Mutex<Option<Update>>,
    available: Mutex<Option<UpdateInfo>>,
    stage: Mutex<Stage>,
    busy: AtomicBool,
}

fn set_stage(app: &AppHandle, state: &str, error: Option<String>) {
    let handle = app.state::<UpdateState>();
    let mut stage = handle.stage.lock().unwrap_or_else(|e| e.into_inner());
    stage.state = Some(state.to_string());
    stage.error = error;
}

fn updater_plugin_config(app: &AppHandle) -> Option<&serde_json::Value> {
    app.config().plugins.0.get("updater")
}

fn configured_pubkey(app: &AppHandle) -> String {
    if let Ok(value) = std::env::var("LUMEN_UPDATER_PUBKEY") {
        let trimmed = value.trim();
        if !trimmed.is_empty() {
            return trimmed.to_string();
        }
    }
    updater_plugin_config(app)
        .and_then(|config| config.get("pubkey"))
        .and_then(|value| value.as_str())
        .map(|value| value.trim().to_string())
        .unwrap_or_default()
}

fn https_url(text: &str) -> Result<Url, String> {
    let url = Url::parse(text.trim()).map_err(|error| format!("Invalid update endpoint: {error}"))?;
    if url.scheme() != "https" {
        return Err("Update endpoints must use HTTPS.".into());
    }
    Ok(url)
}

fn configured_endpoints(app: &AppHandle) -> Result<Vec<Url>, String> {
    if let Ok(value) = std::env::var("LUMEN_UPDATER_ENDPOINTS") {
        let parts: Vec<&str> = value
            .split(',')
            .map(|part| part.trim())
            .filter(|part| !part.is_empty())
            .collect();
        if !parts.is_empty() {
            if parts.len() > MAX_ENDPOINTS {
                return Err("Too many update endpoints.".into());
            }
            return parts.into_iter().map(https_url).collect();
        }
    }
    let mut endpoints = Vec::new();
    if let Some(list) = updater_plugin_config(app)
        .and_then(|config| config.get("endpoints"))
        .and_then(|value| value.as_array())
    {
        for entry in list.iter().take(MAX_ENDPOINTS) {
            if let Some(text) = entry.as_str() {
                let text = text.trim();
                if !text.is_empty() {
                    endpoints.push(https_url(text)?);
                }
            }
        }
    }
    Ok(endpoints)
}

/// True when both a public signing key and at least one HTTPS endpoint exist.
pub fn is_configured(app: &AppHandle) -> bool {
    !configured_pubkey(app).is_empty()
        && configured_endpoints(app)
            .map(|list| !list.is_empty())
            .unwrap_or(false)
}

fn postponed_version(db: &Database) -> Option<String> {
    let conn = db.reader();
    settings::get(&conn, KEY_POSTPONED_VERSION).filter(|value| !value.trim().is_empty())
}

fn is_postponed(db: &Database, version: &str) -> bool {
    postponed_version(db).as_deref() == Some(version)
}

pub fn current_version(app: &AppHandle) -> String {
    app.package_info().version.to_string()
}

pub fn status(app: &AppHandle, db: &Database) -> UpdateStatus {
    let configured = is_configured(app);
    let handle = app.state::<UpdateState>();
    let stage = handle.stage.lock().unwrap_or_else(|e| e.into_inner()).clone();
    let available = handle
        .available
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .clone();
    let state = match stage.state {
        Some(state) => state,
        None => {
            if !configured {
                "not_configured".to_string()
            } else if available.is_some() {
                "available".to_string()
            } else {
                "idle".to_string()
            }
        }
    };
    UpdateStatus {
        current_version: current_version(app),
        configured,
        state,
        available,
        postponed_version: postponed_version(db),
        error: stage.error,
    }
}

fn build_updater(
    app: &AppHandle,
) -> Result<tauri_plugin_updater::Updater, String> {
    let pubkey = configured_pubkey(app);
    if pubkey.is_empty() {
        return Err("The update signing public key is not configured.".into());
    }
    let endpoints = configured_endpoints(app)?;
    if endpoints.is_empty() {
        return Err("No update endpoint is configured.".into());
    }
    let mut builder = app
        .updater_builder()
        .pubkey(pubkey)
        .timeout(Duration::from_secs(30));
    if std::env::var("LUMEN_UPDATER_ENDPOINTS").is_ok() {
        builder = builder
            .endpoints(endpoints)
            .map_err(|error| error.to_string())?;
    }
    builder.build().map_err(|error| error.to_string())
}

fn classify_error(message: &str) -> &'static str {
    let lower = message.to_lowercase();
    if lower.contains("signature") || lower.contains("minisign") {
        "signature_error"
    } else {
        "error"
    }
}

/// Check the configured endpoints. Never installs anything. Emits
/// `lumen://update-available` for an automatic check unless the user postponed
/// that version.
pub async fn check(app: &AppHandle, db: &Database, silent: bool) -> UpdateStatus {
    let state_handle = app.state::<UpdateState>();
    if state_handle.busy.swap(true, Ordering::SeqCst) {
        return status(app, db);
    }
    if !is_configured(app) {
        state_handle.busy.store(false, Ordering::SeqCst);
        set_stage(app, "not_configured", None);
        return status(app, db);
    }
    let updater = match build_updater(app) {
        Ok(updater) => updater,
        Err(error) => {
            state_handle.busy.store(false, Ordering::SeqCst);
            set_stage(app, classify_error(&error), Some(error));
            return status(app, db);
        }
    };
    let outcome = updater.check().await;
    match outcome {
        Ok(Some(update)) => {
            let info = UpdateInfo {
                version: update.version.clone(),
                current_version: update.current_version.clone(),
                notes: update
                    .body
                    .as_ref()
                    .map(|body| body.chars().take(4000).collect::<String>()),
                date: update.date.map(|date| date.to_string()),
            };
            {
                let mut pending = state_handle.pending.lock().unwrap_or_else(|e| e.into_inner());
                *pending = Some(update);
            }
            {
                let mut available = state_handle.available.lock().unwrap_or_else(|e| e.into_inner());
                *available = Some(info.clone());
            }
            set_stage(app, "available", None);
            if silent && !is_postponed(db, &info.version) {
                let _ = app.emit(EVENT_UPDATE_AVAILABLE, &info);
            }
        }
        Ok(None) => {
            *state_handle.pending.lock().unwrap_or_else(|e| e.into_inner()) = None;
            *state_handle.available.lock().unwrap_or_else(|e| e.into_inner()) = None;
            set_stage(app, "up_to_date", None);
        }
        Err(error) => {
            *state_handle.pending.lock().unwrap_or_else(|e| e.into_inner()) = None;
            *state_handle.available.lock().unwrap_or_else(|e| e.into_inner()) = None;
            let message = error.to_string();
            set_stage(app, classify_error(&message), Some(message));
        }
    }
    state_handle.busy.store(false, Ordering::SeqCst);
    status(app, db)
}

/// Download, verify the signature and start the installer. On Windows the
/// official installer replaces the program files and keeps `%APPDATA%` user
/// data untouched; the app exits before the install begins.
pub async fn download_and_install(app: &AppHandle, db: &Database) -> Result<UpdateStatus, String> {
    let state_handle = app.state::<UpdateState>();
    if !is_configured(app) {
        return Err("Automatic updates are not configured in this build.".into());
    }
    let pending = state_handle
        .pending
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .clone();
    let update = match pending {
        Some(update) => update,
        None => {
            let checked = check(app, db, true).await;
            if checked.state != "available" {
                return Err(checked.error.unwrap_or_else(|| {
                    "No update is ready to download. Check for updates first.".into()
                }));
            }
            state_handle
                .pending
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .clone()
                .ok_or_else(|| "No update is ready to download.".to_string())?
        }
    };
    if state_handle.busy.swap(true, Ordering::SeqCst) {
        return Err("An update task is already running.".into());
    }
    set_stage(app, "downloading", None);
    let _ = app.emit(
        EVENT_UPDATE_PROGRESS,
        &UpdateProgress {
            phase: "downloading".into(),
            downloaded: 0,
            total: None,
            percent: Some(0.0),
            message: None,
        },
    );

    let progress_app = app.clone();
    let finish_app = app.clone();
    let mut downloaded: u64 = 0;
    let install_update = update.clone();
    let result = install_update
        .download_and_install(
            move |chunk_length, content_length| {
                downloaded += chunk_length as u64;
                let percent = content_length
                    .filter(|total| *total > 0)
                    .map(|total| ((downloaded as f64 / total as f64) * 100.0).min(100.0));
                let _ = progress_app.emit(
                    EVENT_UPDATE_PROGRESS,
                    &UpdateProgress {
                        phase: "downloading".into(),
                        downloaded,
                        total: content_length.map(|total| total as u64),
                        percent,
                        message: None,
                    },
                );
            },
            move || {
                let _ = finish_app.emit(
                    EVENT_UPDATE_PROGRESS,
                    &UpdateProgress {
                        phase: "installing".into(),
                        downloaded: 0,
                        total: None,
                        percent: None,
                        message: None,
                    },
                );
            },
        )
        .await;

    match result {
        Ok(()) => {
            set_stage(app, "installing", None);
            state_handle.busy.store(false, Ordering::SeqCst);
            #[cfg(not(target_os = "windows"))]
            {
                app.restart();
            }
            Ok(status(app, db))
        }
        Err(error) => {
            let message = error.to_string();
            // Keep the verified update description so the user can retry.
            *state_handle.pending.lock().unwrap_or_else(|e| e.into_inner()) = Some(update);
            set_stage(app, classify_error(&message), Some(message.clone()));
            state_handle.busy.store(false, Ordering::SeqCst);
            let _ = app.emit(
                EVENT_UPDATE_PROGRESS,
                &UpdateProgress {
                    phase: "error".into(),
                    downloaded: 0,
                    total: None,
                    percent: None,
                    message: Some(message.clone()),
                },
            );
            Err(message)
        }
    }
}

/// Remember a version the user does not want to be reminded about. Automatic
/// checks skip it; a manual check still reports it.
pub fn postpone(app: &AppHandle, db: &Database, version: &str) -> Result<UpdateStatus, String> {
    let trimmed = version.trim();
    if trimmed.is_empty() || trimmed.len() > 64 {
        return Err("The update version is not valid.".into());
    }
    let known = app
        .state::<UpdateState>()
        .available
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .as_ref()
        .map(|info| info.version.as_str())
        == Some(trimmed);
    if !known {
        return Err("This update is no longer available to postpone.".into());
    }
    {
        let conn = db.writer();
        settings::set(&conn, KEY_POSTPONED_VERSION, trimmed)?;
    }
    Ok(status(app, db))
}

/// Quiet automatic check shortly after startup. Errors stay in the status and
/// never interrupt the user.
pub fn schedule_auto_check(app: AppHandle, db: Arc<Database>) {
    std::thread::spawn(move || {
        std::thread::sleep(AUTO_CHECK_DELAY);
        if !is_configured(&app) {
            return;
        }
        let check_app = app.clone();
        tauri::async_runtime::spawn(async move {
            let result = check(&check_app, &db, true).await;
            if result.state == "error" || result.state == "signature_error" {
                crate::elog!(
                    "lumen: automatic update check failed: {}",
                    result.error.unwrap_or_default()
                );
            }
        });
    });
}
