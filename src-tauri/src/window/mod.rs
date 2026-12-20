//! Main window lifecycle: framing, placement, monitor selection, visibility
//! and native window styling.

use std::sync::atomic::{AtomicU32, Ordering};

use tauri::{AppHandle, Emitter, Manager, PhysicalPosition, PhysicalSize, WebviewWindow};

/// Logical width of the search panel.
pub const WINDOW_WIDTH: f64 = 704.0;

/// Logical height of the idle search bar plus its quiet empty-state row.
/// Keep in sync with `.search-row` + `.empty-state` in `globals.css`.
pub const EMPTY_HEIGHT: f64 = 120.0;

pub const MIN_HEIGHT: f64 = 64.0;
pub const MAX_HEIGHT: f64 = 760.0;

/// Corner radius in logical pixels. Keep in sync with CSS `--radius-panel`.
pub const CORNER_RADIUS: f64 = 20.0;

pub const EVENT_OPENED: &str = "lumen://opened";
pub const EVENT_DISMISS_REQUEST: &str = "lumen://dismiss-request";

/// Shared mutable state for the current logical content height.
pub struct AppState {
    content_height: AtomicU32,
}

impl Default for AppState {
    fn default() -> Self {
        Self {
            content_height: AtomicU32::new(EMPTY_HEIGHT as u32),
        }
    }
}

fn hwnd_of(window: &WebviewWindow) -> Result<isize, String> {
    let handle = window
        .hwnd()
        .map_err(|error| format!("could not read window handle: {error}"))?;
    Ok(handle.0 as isize)
}

/// Prepare the native window once at startup.
pub fn prepare(window: &WebviewWindow) -> Result<(), String> {
    let hwnd = hwnd_of(window)?;
    system_setup(hwnd);

    // Keep Lumen alive in the background when a close is requested (for
    // example Alt+F4). Only hiding is allowed; the process exits when the user
    // ends it from Task Manager.
    let window_for_close = window.clone();
    window.on_window_event(move |event| {
        if let tauri::WindowEvent::CloseRequested { api, .. } = event {
            api.prevent_close();
            let _ = window_for_close.hide();
        }
    });

    Ok(())
}

fn system_setup(hwnd: isize) {
    #[cfg(target_os = "windows")]
    {
        crate::system::hide_from_taskbar(hwnd);
        crate::system::prefer_round_corners(hwnd);
        crate::system::strip_native_caption(hwnd);
    }
    #[cfg(not(target_os = "windows"))]
    let _ = hwnd;
}

/// Center the window on one display and apply its size and rounded region.
/// Returns the logical height after clamping to the display work area.
pub fn place_and_center(
    window: &WebviewWindow,
    width_logical: f64,
    height_logical: f64,
    use_cursor_display: bool,
) -> Result<f64, String> {
    let hwnd = hwnd_of(window)?;

    #[cfg(target_os = "windows")]
    let display = if use_cursor_display {
        crate::system::display_under_cursor()
    } else {
        crate::system::display_for_window(hwnd)
    };
    #[cfg(not(target_os = "windows"))]
    let display = {
        let _ = (hwnd, use_cursor_display);
        return Err("Lumen window placement is implemented for Windows 11".into());
    };

    #[cfg(target_os = "windows")]
    {
        let scale = (display.dpi as f64 / 96.0).max(1.0);
        let work_height = display.height() as f64;

        // Leave a small breathing margin so the panel never touches the edges.
        let max_height_logical = ((work_height - 16.0 * scale) / scale).max(MIN_HEIGHT);
        let clamped_height = height_logical.clamp(MIN_HEIGHT, MAX_HEIGHT.min(max_height_logical));

        let width_px = (width_logical * scale).round().max(1.0) as i32;
        let height_px = (clamped_height * scale).round().max(1.0) as i32;

        // Tauri's physical sizes are in physical pixels, which matches Win32
        // monitor coordinates even with mixed-DPI multi-monitor setups.
        // Center the visible client area, not the outer rect with its
        // invisible shadow margins.
        let (inset_left, inset_top) = crate::system::client_insets(hwnd)
            .map(|(left, top, _, _)| (left, top))
            .unwrap_or((0, 0));
        let x = display.left + (display.width() - width_px) / 2 - inset_left;
        let y = display.top + (display.height() - height_px) / 2 - inset_top;

        window
            .set_size(PhysicalSize::new(width_px as u32, height_px as u32))
            .map_err(|error| format!("could not size window: {error}"))?;
        window
            .set_position(PhysicalPosition::new(x, y))
            .map_err(|error| format!("could not position window: {error}"))?;

        // Apply the clipped region on the event loop after the resize and move
        // are processed, so the client rect reflects the new size.
        let radius = CORNER_RADIUS * scale;
        window
            .run_on_main_thread(move || {
                crate::system::apply_rounded_region(hwnd, radius);
            })
            .map_err(|error| format!("could not apply window region: {error}"))?;
        crate::system::hide_from_taskbar(hwnd);

        Ok(clamped_height)
    }
}

/// Show Lumen centered on the display under the mouse cursor.
pub fn show(app: &AppHandle) {
    let Some(window) = app.get_webview_window("main") else {
        return;
    };

    // Every open starts from the quiet empty state.
    if let Some(state) = app.try_state::<AppState>() {
        state.content_height.store(EMPTY_HEIGHT as u32, Ordering::Relaxed);
    }

    if let Err(error) = place_and_center(&window, WINDOW_WIDTH, EMPTY_HEIGHT, true) {
        eprintln!("lumen: failed to place window: {error}");
    }

    if let Err(error) = window.show() {
        eprintln!("lumen: failed to show window: {error}");
        return;
    }

    // Re-assert native styling after the window becomes visible. Hiding a
    // window can reset DWM/taskbar style state on some Windows builds.
    if let Ok(hwnd) = hwnd_of(&window) {
        let radius = CORNER_RADIUS * window.scale_factor().unwrap_or(1.0);
        #[cfg(target_os = "windows")]
        {
            crate::system::hide_from_taskbar(hwnd);
            crate::system::prefer_round_corners(hwnd);
            crate::system::strip_native_caption(hwnd);
            // Queue after show and the placement resize so the region uses the
            // final client rect.
            if let Err(error) = window.run_on_main_thread(move || {
                crate::system::apply_rounded_region(hwnd, radius);
            }) {
                eprintln!("lumen: could not queue window region: {error}");
            }
            crate::system::activate(hwnd);
        }
        #[cfg(not(target_os = "windows"))]
        let _ = (hwnd, radius);
    }

    let _ = window.set_focus();
    let _ = window.emit(EVENT_OPENED, ());
}

/// Hide the window. The process stays alive and keeps its global shortcut.
pub fn hide(app: &AppHandle) {
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.hide();

        #[cfg(target_os = "windows")]
        {
            // Hiding can make the window manager restore the taskbar style.
            // Re-apply it, then once more on the event loop after Tauri has
            // finished hiding the window.
            if let Ok(hwnd) = hwnd_of(&window) {
                crate::system::hide_from_taskbar(hwnd);
            }
            let window_for_style = window.clone();
            if let Err(error) = window.run_on_main_thread(move || {
                if let Ok(hwnd) = hwnd_of(&window_for_style) {
                    crate::system::hide_from_taskbar(hwnd);
                }
            }) {
                eprintln!("lumen: could not queue taskbar style: {error}");
            }
        }
    }
}

/// Toggle Lumen from the global shortcut.
pub fn toggle(app: &AppHandle) {
    let Some(window) = app.get_webview_window("main") else {
        return;
    };

    if window.is_visible().unwrap_or(false) {
        // The frontend plays a quick exit animation and then calls
        // `hide_window`; this keeps closing graceful instead of abrupt.
        let _ = window.emit(EVENT_DISMISS_REQUEST, ());
    } else {
        show(app);
    }
}

/// Resize the window to fit the current content height, keeping it centered on
/// the display it currently lives on.
pub fn resize_to_content(app: &AppHandle, height_logical: f64) -> Result<(), String> {
    let Some(window) = app.get_webview_window("main") else {
        return Ok(());
    };

    let requested = height_logical.clamp(MIN_HEIGHT, MAX_HEIGHT);
    if let Some(state) = app.try_state::<AppState>() {
        state
            .content_height
            .store(requested.round() as u32, Ordering::Relaxed);
    }

    place_and_center(&window, WINDOW_WIDTH, requested, false)?;
    Ok(())
}
