mod clipboard;
mod commands;
mod database;
mod extensions;
mod fileops;
mod hashing;
mod hotkeys;
mod indexing;
mod logging;
mod preferences;
mod quicklook;
mod search;
mod smart;
mod syscmd;
mod system;
mod tray;
mod updater;
mod websearch;
mod window;

use std::sync::Arc;

use tauri::{AppHandle, Manager};
use tauri_plugin_global_shortcut::GlobalShortcutExt;

/// Print a diagnostic line and append it to the local log file opened by
/// `logging::init`. Used instead of `eprintln!` so Settings → System → Open
/// logs shows useful startup and background information.
#[macro_export]
macro_rules! elog {
    ($($arg:tt)*) => {{
        let message = format!($($arg)*);
        eprintln!("{message}");
        $crate::logging::append(&message);
    }};
}

/// Stop background monitoring before the process exits (tray → Exit, close
/// behaviour "quit", or the app menu).
pub fn shutdown_background(app: &AppHandle) {
    if let Some(shared) = app.try_state::<Arc<clipboard::ClipboardShared>>() {
        shared.stop();
    }
    let _ = app.global_shortcut().unregister_all();
    logging::append("Lumen exiting");
}

/// Exit cleanly, releasing the clipboard monitor and global shortcuts.
pub fn exit_app(app: &AppHandle) {
    shutdown_background(app);
    app.exit(0);
}

pub fn run() {
    tauri::Builder::default()
        // On Windows, Tao's raw-input registration could steal keys from the
        // global-shortcut handler while Lumen's WebView2 window has focus.
        // Lumen does not use Tauri device events, so releasing that
        // registration is safe and lets the shortcut toggle the window closed
        // again while Lumen is focused.
        .device_event_filter(tauri::DeviceEventFilter::Always)
        // The single-instance plugin must be registered first. A second launch
        // wakes the existing instance instead of creating a second hotkey owner.
        .plugin(tauri_plugin_single_instance::init(|app, args, _cwd| {
            // A background autostart task that finds Lumen already running
            // must not pop the window open.
            if args.iter().any(|arg| arg == "--autostart") {
                return;
            }
            window::show(app);
        }))
        .plugin(hotkeys::plugin())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .manage(window::AppState::default())
        .manage(hotkeys::HotkeyState::default())
        .manage(updater::UpdateState::default())
        .manage(Arc::new(quicklook::QuickLookService::new()))
        .manage(Arc::new(smart::currency::CurrencyShared::new()))
        .manage(Arc::new(websearch::WebShared::new()))
        .invoke_handler(tauri::generate_handler![
            commands::resize_window,
            commands::hide_window,
            commands::open_result,
            commands::copy_text,
            commands::frontend_ready,
            commands::search::search_local,
            commands::search::duplicates_scan,
            commands::indexing::index_status,
            commands::indexing::get_settings,
            commands::indexing::pick_folder,
            commands::indexing::add_root,
            commands::indexing::remove_root,
            commands::indexing::add_exclusion,
            commands::indexing::remove_exclusion,
            commands::indexing::rebuild_index,
            commands::indexing::reindex_now,
            commands::indexing::cancel_indexing,
            commands::indexing::clear_usage_history,
            commands::applications::open_app,
            commands::applications::open_app_location,
            commands::applications::app_actions,
            commands::applications::copy_app_executable_path,
            commands::applications::show_app_properties,
            commands::files::open_file,
            commands::files::open_file_location,
            commands::files::open_containing_folder,
            commands::files::copy_path,
            commands::files::copy_filename,
            commands::files::copy_file,
            commands::files::paste_files,
            commands::files::rename_file,
            commands::files::delete_file,
            commands::files::open_terminal,
            commands::files::show_properties,
            commands::files::open_with,
            commands::files::duplicate_file,
            commands::files::create_shortcut,
            commands::files::compress_to_zip,
            commands::files::extract_zip,
            commands::files::clipboard_has_files,
            commands::quicklook::quicklook_preview,
            commands::clipboard::clipboard_get_settings,
            commands::clipboard::clipboard_update_settings,
            commands::clipboard::clipboard_history_list,
            commands::clipboard::clipboard_entry_image,
            commands::clipboard::clipboard_entry_copy,
            commands::clipboard::clipboard_entry_set_pinned,
            commands::clipboard::clipboard_entry_delete,
            commands::clipboard::clipboard_history_clear,
            commands::smart::smart_query,
            commands::smart::currency_status,
            commands::smart::currency_refresh,
            commands::smart::currency_set_auto_refresh,
            commands::websearch::web_get_settings,
            commands::websearch::web_update_settings,
            commands::websearch::web_set_api_key,
            commands::websearch::web_clear_api_key,
            commands::websearch::web_search,
            commands::websearch::web_clear_cache,
            commands::settings::app_settings_get,
            commands::settings::shortcut_recorder_set,
            commands::settings::app_settings_update_general,
            commands::settings::app_settings_update_search,
            commands::settings::app_settings_reset,
            commands::settings::app_open_logs,
            commands::settings::app_exit,
            commands::settings::app_version,
            commands::syscmd::system_command_execute,
            commands::extensions::extensions_list,
            commands::extensions::extensions_set_enabled,
            commands::extensions::extensions_reload,
            commands::extensions::extensions_open_folder,
            commands::extensions::extensions_search,
            commands::extensions::extension_command_execute,
            commands::extensions::extensions_pick_zip,
            commands::extensions::extensions_install_zip,
            commands::extensions::extensions_install_folder,
            commands::extensions::extensions_remove,
            commands::extensions::extensions_approve_permissions,
            commands::extensions::extensions_get_config,
            commands::extensions::extensions_update_config,
            commands::updater::update_status,
            commands::updater::update_check,
            commands::updater::update_download_and_install,
            commands::updater::update_postpone,
        ])
        .setup(|app| {
            let window = app
                .get_webview_window("main")
                .expect("Lumen main window must exist");

            #[cfg(target_os = "windows")]
            crate::system::init_shortcut_capture(app.handle().clone());
            if let Err(error) = window::prepare(&window) {
                crate::elog!("lumen: failed to prepare window: {error}");
            }

            // Local data stays in the per-user application data directory.
            let data_dir = app.path().app_data_dir()?;
            logging::init(data_dir.join("logs"));
            crate::elog!("lumen: starting Lumen {}", env!("CARGO_PKG_VERSION"));

            let db_path = data_dir.join("lumen.db");
            let db = Arc::new(
                database::Database::open(&db_path)
                    .map_err(|e| std::io::Error::new(std::io::ErrorKind::Other, e))?,
            );
            {
                let conn = db.writer();
                database::repository::seed_default_roots(&conn)
                    .map_err(|e| std::io::Error::new(std::io::ErrorKind::Other, e.to_string()))?;
                // Encrypt any legacy plain-text Brave key with Windows DPAPI.
                websearch::migrate_legacy_api_key(&conn);
            }

            // Extension registry: installs the bundled example on first run.
            let extensions_state = extensions::ExtensionsState::init(&data_dir, &db);
            app.manage(extensions_state);

            let manager = indexing::IndexManager::start(app.handle().clone(), db.clone());
            app.manage(db.clone());
            app.manage(manager);

            // System tray icon with localization from the saved language.
            let language = {
                let conn = db.reader();
                preferences::load_general(&conn).language
            };
            if let Err(error) = tray::install(app.handle(), &language) {
                crate::elog!("lumen: tray icon could not be created: {error}");
            }

            // Register the configured global shortcuts. On failure, fall back
            // to Alt+Space so Lumen stays reachable, and keep the error for
            // the interface (the configured shortcut is not overwritten).
            let hotkey_config = {
                let conn = db.reader();
                preferences::hotkey_config(&conn)
            };
            if let Err(error) = hotkeys::apply(app.handle(), &hotkey_config) {
                crate::elog!("lumen: configured global shortcut failed: {error}");
                let defaults = hotkeys::HotkeyConfig::default();
                if hotkey_config != defaults {
                    if let Err(default_error) = hotkeys::apply(app.handle(), &defaults) {
                        crate::elog!("lumen: default global shortcut failed: {default_error}");
                        hotkeys::set_error(app.handle(), default_error);
                        window::show(app.handle());
                    } else {
                        hotkeys::set_error(app.handle(), error);
                    }
                } else {
                    hotkeys::set_error(app.handle(), error);
                    window::show(app.handle());
                }
            }

            // Clipboard History monitor (local only, respects settings).
            let clipboard_shared = clipboard::start_monitor(app.handle().clone(), db.clone());
            app.manage(clipboard_shared);

            // Refresh cached exchange rates when due, without blocking startup.
            let currency_shared = app
                .state::<Arc<smart::currency::CurrencyShared>>()
                .inner()
                .clone();
            smart::currency::refresh_in_background(
                app.handle().clone(),
                db.clone(),
                &currency_shared,
                false,
            );

            // Quiet automatic update check a few seconds after startup. Does
            // nothing until a signing key and endpoint are configured.
            updater::schedule_auto_check(app.handle().clone(), db.clone());

            // Open on launch unless the user chose to start minimized or this
            // launch came from the Windows startup entry. The first-run
            // welcome opens once even when "Start minimized" is on.
            let general = {
                let conn = db.reader();
                preferences::load_general(&conn)
            };
            if preferences::should_show_on_startup(&general, preferences::launched_by_autostart()) {
                window::show(app.handle());
            }

            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("error while running Lumen");
}
