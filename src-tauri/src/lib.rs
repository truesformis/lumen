mod clipboard;
mod commands;
mod database;
mod fileops;
mod hotkeys;
mod indexing;
mod quicklook;
mod search;
mod smart;
mod system;
mod websearch;
mod window;

use std::sync::Arc;

use tauri::Manager;

pub fn run() {
    tauri::Builder::default()
        // On Windows, Tao's raw-input registration otherwise prevents our
        // low-level keyboard hook from receiving keys while Lumen's own
        // WebView2 window has focus (tauri-apps/wry#1761). Lumen does not use
        // Tauri device events, so releasing that registration is safe and lets
        // Alt+Space toggle the window closed again while Lumen is focused.
        .device_event_filter(tauri::DeviceEventFilter::Always)
        // The single-instance plugin must be registered first. A second launch
        // wakes the existing instance instead of creating a second hotkey owner.
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            window::show(app);
        }))
        .plugin(hotkeys::plugin())
        .manage(window::AppState::default())
        .manage(hotkeys::HotkeyState::default())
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
        ])
        .setup(|app| {
            let window = app
                .get_webview_window("main")
                .expect("Lumen main window must exist");

            if let Err(error) = window::prepare(&window) {
                eprintln!("lumen: failed to prepare window: {error}");
            }

            // Local data stays in the per-user application data directory.
            let data_dir = app.path().app_data_dir()?;
            let db_path = data_dir.join("lumen.db");
            let db = Arc::new(
                database::Database::open(&db_path)
                    .map_err(|e| std::io::Error::new(std::io::ErrorKind::Other, e))?,
            );
            {
                let conn = db.writer();
                database::repository::seed_default_roots(&conn)
                    .map_err(|e| std::io::Error::new(std::io::ErrorKind::Other, e.to_string()))?;
            }
            let manager = indexing::IndexManager::start(app.handle().clone(), db.clone());
            app.manage(db.clone());
            app.manage(manager);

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

            if let Err(error) = hotkeys::activate(app.handle()) {
                // Keep Lumen usable even when Alt+Space cannot be captured:
                // surface the window and let the UI explain the conflict.
                eprintln!("lumen: failed to register global shortcut: {error}");
                hotkeys::set_error(app.handle(), error);
                window::show(app.handle());
            }

            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("error while running Lumen");
}
