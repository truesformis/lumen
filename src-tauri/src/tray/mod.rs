//! System tray icon and localized context menu.
//!
//! Left click opens Lumen. The menu offers: Open Lumen, Open Clipboard
//! History, Settings, Check for Updates and Exit. The menu labels follow the
//! interface language and are rebuilt when the language setting changes.

use tauri::menu::{Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Emitter, Runtime};

use crate::window;

pub const TRAY_ID: &str = "lumen-tray";

pub const EVENT_TRAY_ACTION: &str = "lumen://tray-action";

fn labels(language: &str) -> [&'static str; 5] {
    match language {
        "it" => [
            "Apri Lumen",
            "Apri cronologia appunti",
            "Impostazioni",
            "Controlla aggiornamenti",
            "Esci",
        ],
        "de" => [
            "Lumen öffnen",
            "Zwischenablageverlauf öffnen",
            "Einstellungen",
            "Nach Updates suchen",
            "Beenden",
        ],
        _ => [
            "Open Lumen",
            "Open Clipboard History",
            "Settings",
            "Check for Updates",
            "Exit",
        ],
    }
}

fn build_menu<R: Runtime>(app: &AppHandle<R>, language: &str) -> tauri::Result<Menu<R>> {
    let [open, clipboard, settings, updates, exit] = labels(language);
    let open_item = MenuItem::with_id(app, "open", open, true, None::<&str>)?;
    let clipboard_item = MenuItem::with_id(app, "clipboard", clipboard, true, None::<&str>)?;
    let settings_item = MenuItem::with_id(app, "settings", settings, true, None::<&str>)?;
    let updates_item = MenuItem::with_id(app, "updates", updates, true, None::<&str>)?;
    let exit_item = MenuItem::with_id(app, "exit", exit, true, None::<&str>)?;
    let separator = PredefinedMenuItem::separator(app)?;
    Menu::with_items(
        app,
        &[
            &open_item,
            &clipboard_item,
            &settings_item,
            &updates_item,
            &separator,
            &exit_item,
        ],
    )
}

/// Create (or replace) the Lumen tray icon with the menu for `language`.
pub fn install(app: &AppHandle, language: &str) -> tauri::Result<()> {
    if app.tray_by_id(TRAY_ID).is_some() {
        let _ = app.remove_tray_by_id(TRAY_ID);
    }
    let menu = build_menu(app, language)?;
    let mut builder = TrayIconBuilder::with_id(TRAY_ID)
        .tooltip("Lumen")
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(|app, event| match event.id.as_ref() {
            "open" => window::show(app),
            "clipboard" => crate::hotkeys::emit_open_clipboard(app),
            "settings" => {
                window::show(app);
                let _ = app.emit(EVENT_TRAY_ACTION, "settings");
            }
            "updates" => {
                window::show(app);
                let _ = app.emit(EVENT_TRAY_ACTION, "check-updates");
            }
            "exit" => crate::exit_app(app),
            _ => {}
        })
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                window::show(tray.app_handle());
            }
        });
    if let Some(icon) = app.default_window_icon() {
        builder = builder.icon(icon.clone());
    }
    builder.build(app)?;
    Ok(())
}

/// Rebuild the tray menu after the interface language changes.
pub fn refresh_language(app: &AppHandle, language: &str) {
    if let Err(error) = install(app, language) {
        crate::elog!("lumen: tray menu could not be rebuilt: {error}");
    }
}
