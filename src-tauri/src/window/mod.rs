//! Main window lifecycle: framing, placement, monitor selection, visibility,
//! blur-to-close and native window styling.

use std::sync::atomic::{AtomicU32, AtomicU64, Ordering};
use std::sync::Mutex;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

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
/// Show Lumen with the Clipboard History panel open.
pub const EVENT_OPEN_CLIPBOARD: &str = "lumen://open-clipboard";

/// Focus is ignored for a short moment after showing, so window transitions
/// and the initial activation cannot close Lumen by accident.
const SHOW_BLUR_GRACE_MS: u64 = 450;

/// Duration of the animated native resize, in milliseconds.
const RESIZE_ANIMATION_MS: f64 = 200.0;
/// Pause between two frames of the animated native resize.
const RESIZE_FRAME_MS: u64 = 8;

/// Shared mutable state for the current logical content height and blur rules.
pub struct AppState {
    content_height: AtomicU32,
    /// Logical height the native window currently shows, in whole pixels.
    animated_height: AtomicU32,
    /// Bumped on every resize request and on show/hide, so older animation
    /// loops stop before their next frame.
    resize_generation: AtomicU64,
    /// Serializes native resize calls between the animation loop and `show`.
    resize_lock: Mutex<()>,
    /// Unix milliseconds before which a focus loss must not hide Lumen.
    ignore_blur_until: AtomicU64,
    /// Number of Lumen-owned native modal dialogs currently open.
    modal_depth: AtomicU32,
}

impl Default for AppState {
    fn default() -> Self {
        Self {
            content_height: AtomicU32::new(EMPTY_HEIGHT as u32),
            animated_height: AtomicU32::new(EMPTY_HEIGHT as u32),
            resize_generation: AtomicU64::new(0),
            resize_lock: Mutex::new(()),
            ignore_blur_until: AtomicU64::new(0),
            modal_depth: AtomicU32::new(0),
        }
    }
}

fn now_millis() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

/// Keep Lumen open while one of its own native dialogs (for example the
/// folder picker) has focus.
pub fn begin_modal(app: &AppHandle) {
    if let Some(state) = app.try_state::<AppState>() {
        state.modal_depth.fetch_add(1, Ordering::SeqCst);
    }
}

pub fn end_modal(app: &AppHandle) {
    if let Some(state) = app.try_state::<AppState>() {
        let _ = state
            .modal_depth
            .fetch_update(Ordering::SeqCst, Ordering::SeqCst, |value| {
                Some(value.saturating_sub(1))
            });
        // The dialog closing returns focus to Lumen; do not treat the
        // activation change as a click outside.
        state
            .ignore_blur_until
            .store(now_millis() + 300, Ordering::SeqCst);
    }
}

fn should_hide_on_blur(app: &AppHandle) -> bool {
    let Some(state) = app.try_state::<AppState>() else {
        return false;
    };
    if state.modal_depth.load(Ordering::SeqCst) > 0 {
        return false;
    }
    if now_millis() < state.ignore_blur_until.load(Ordering::SeqCst) {
        return false;
    }
    let Some(window) = app.get_webview_window("main") else {
        return false;
    };
    if !window.is_visible().unwrap_or(false) {
        return false;
    }
    // Do not hide while the pointer is captured by a Lumen-owned popup.
    true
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

    let app_handle = window.app_handle().clone();
    window.on_window_event(move |event| match event {
        // Keep Lumen alive in the background when a close is requested (for
        // example Alt+F4). Only hiding is allowed; the process exits when the
        // user ends it from Task Manager.
        tauri::WindowEvent::CloseRequested { api, .. } => {
            api.prevent_close();
            if crate::preferences::quit_on_close(&app_handle) {
                crate::exit_app(&app_handle);
            } else {
                hide(&app_handle);
            }
        }
        // Clicking anywhere outside Lumen (another window, the desktop, the
        // taskbar) moves focus away from our window and hides it immediately.
        // Settings, Clipboard History and all other Lumen panels live inside
        // this same window, so clicking them never triggers this path.
        tauri::WindowEvent::Focused(false) => {
            if should_hide_on_blur(&app_handle) {
                hide(&app_handle);
            }
        }
        _ => {}
    });

    Ok(())
}

fn system_setup(hwnd: isize) {
    #[cfg(target_os = "windows")]
    {
        crate::system::hide_from_taskbar(hwnd);
        crate::system::disable_round_corners(hwnd);
        crate::system::remove_native_border(hwnd);
        crate::system::strip_native_caption(hwnd);
        // Corners are rounded by CSS; no window region (it gives hard edges).
    }
    #[cfg(not(target_os = "windows"))]
    let _ = hwnd;
}

/// Center the window on one display and apply its size.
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
        crate::system::hide_from_taskbar(hwnd);
        // Re-clip to the client area on every size change so the rounded
        // region always matches the panel and hides the native frame margins.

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
        state.resize_generation.fetch_add(1, Ordering::SeqCst);
        state.content_height.store(EMPTY_HEIGHT as u32, Ordering::Relaxed);
        state.animated_height.store(EMPTY_HEIGHT as u32, Ordering::SeqCst);
        state
            .ignore_blur_until
            .store(now_millis() + SHOW_BLUR_GRACE_MS, Ordering::SeqCst);
    }

    if let Err(error) = place_and_center(&window, WINDOW_WIDTH, EMPTY_HEIGHT, true) {
        crate::elog!("lumen: failed to place window: {error}");
    }

    if let Err(error) = window.show() {
        crate::elog!("lumen: failed to show window: {error}");
        return;
    }

    // Re-assert native styling after the window becomes visible. Hiding a
    // window can reset DWM/taskbar style state on some Windows builds.
    if let Ok(hwnd) = hwnd_of(&window) {
        #[cfg(target_os = "windows")]
        {
            crate::system::hide_from_taskbar(hwnd);
            crate::system::disable_round_corners(hwnd);
            crate::system::remove_native_border(hwnd);
            crate::system::strip_native_caption(hwnd);
            crate::system::activate(hwnd);
        }
        #[cfg(not(target_os = "windows"))]
        let _ = hwnd;
    }

    let _ = window.set_focus();
    let _ = window.emit(EVENT_OPENED, ());
}

/// Hide the window. The process stays alive and keeps its global shortcut.
pub fn hide(app: &AppHandle) {
    if let Some(state) = app.try_state::<AppState>() {
        state.resize_generation.fetch_add(1, Ordering::SeqCst);
    }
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
                crate::elog!("lumen: could not queue taskbar style: {error}");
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

/// Show Lumen (when hidden) and ask the frontend to open Clipboard History.
pub fn show_clipboard(app: &AppHandle) {
    let Some(window) = app.get_webview_window("main") else {
        return;
    };
    if !window.is_visible().unwrap_or(false) {
        show(app);
    }
    let _ = app.emit(EVENT_OPEN_CLIPBOARD, ());
}

/// Resize the window to fit the current content height, keeping it centered on
/// the display it currently lives on. Repeated calls with the same rounded
/// height are ignored so native sizing and repositioning run only when the
/// panel really needs different dimensions.
pub fn resize_to_content(app: &AppHandle, height_logical: f64) -> Result<(), String> {
    let Some(window) = app.get_webview_window("main") else {
        return Ok(());
    };

    let requested = height_logical
        .clamp(MIN_HEIGHT, MAX_HEIGHT)
        .round() as u32;
    let previous = app.try_state::<AppState>().map(|state| {
        state
            .content_height
            .swap(requested, Ordering::SeqCst)
    });
    if previous == Some(requested) {
        return Ok(());
    }

    // Resizing while hidden (for example after a native blur-hide) must not
    // make the window visible again or move it back on screen. Keep the last
    // size for the next call: `show` resets the stored height, so a stale
    // value could skip a needed resize after reopening.
    if !window.is_visible().unwrap_or(false) {
        if let (Some(state), Some(previous)) = (app.try_state::<AppState>(), previous) {
            state.content_height.store(previous, Ordering::SeqCst);
        }
        return Ok(());
    }

    match app.try_state::<AppState>() {
        Some(state) => {
            animate_window_height(app, &state, requested as f64);
            Ok(())
        }
        None => place_and_center(&window, WINDOW_WIDTH, requested as f64, false).map(|_| ()),
    }
}

/// Animate the window height from the value it currently shows to
/// `target_logical`, keeping the window centered. A new request bumps
/// `resize_generation`, so older loops stop before their next frame.
fn animate_window_height(app: &AppHandle, state: &AppState, target_logical: f64) {
    let generation = state.resize_generation.fetch_add(1, Ordering::SeqCst) + 1;
    let app = app.clone();
    let spawned = std::thread::Builder::new()
        .name("lumen-window-resize".into())
        .spawn(move || {
            let Some(state) = app.try_state::<AppState>() else {
                return;
            };
            let started = Instant::now();
            let start = {
                let _guard = state
                    .resize_lock
                    .lock()
                    .unwrap_or_else(|poison| poison.into_inner());
                state.animated_height.load(Ordering::SeqCst) as f64
            };
            let mut last_sent = start.round() as i64;

            loop {
                let progress =
                    (started.elapsed().as_secs_f64() * 1000.0 / RESIZE_ANIMATION_MS).clamp(0.0, 1.0);
                // Cubic ease-out: quick start, soft landing.
                let eased = 1.0 - (1.0 - progress).powi(3);
                let current = start + (target_logical - start) * eased;
                let rounded = current.round() as i64;
                let done = progress >= 1.0;

                if done || rounded != last_sent {
                    let _guard = state
                        .resize_lock
                        .lock()
                        .unwrap_or_else(|poison| poison.into_inner());
                    if state.resize_generation.load(Ordering::SeqCst) != generation {
                        return;
                    }
                    let Some(window) = app.get_webview_window("main") else {
                        return;
                    };
                    if !window.is_visible().unwrap_or(false) {
                        return;
                    }
                    let height = if done {
                        target_logical
                    } else {
                        rounded as f64
                    };
                    match place_and_center(&window, WINDOW_WIDTH, height, false) {
                        Ok(applied) => {
                            last_sent = rounded;
                            let shown = if done { applied } else { height };
                            state
                                .animated_height
                                .store(shown.round() as u32, Ordering::SeqCst);
                        }
                        Err(error) => {
                            crate::elog!("lumen: animated resize failed: {error}");
                            return;
                        }
                    }
                }

                if done {
                    return;
                }
                std::thread::sleep(Duration::from_millis(RESIZE_FRAME_MS));
            }
        });
    if let Err(error) = spawned {
        crate::elog!("lumen: could not start resize animation: {error}");
    }
}
