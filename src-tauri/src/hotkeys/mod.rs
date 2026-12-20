//! Global shortcut handling.
//!
//! Alt+Space is activated through two paths:
//!
//! 1. A low-level Windows keyboard hook intercepts the combination before
//!    another app's hook can consume it. This keeps Lumen responsive when a
//!    launcher such as Raycast is already running and listening for Alt+Space.
//! 2. The standard OS registration (through the global-shortcut plugin) is
//!    kept as a second path and as the extension point for a future settings
//!    UI. If another app already owns the combination at the OS level, the
//!    hook alone is enough and no conflict is reported.
//!
//! The default accelerator lives in one place. A future configurable shortcut
//! must update both the accelerator string and the hook's key match.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use serde::Serialize;
use tauri::{AppHandle, Manager};
use tauri_plugin_global_shortcut::{GlobalShortcutExt, Shortcut, ShortcutState};

use crate::window;

/// Default accelerator. Kept as an accelerator string so it can become a user
/// preference without changing the registration flow.
pub const DEFAULT_SHORTCUT: &str = "Alt+Space";

/// Minimum time between two toggle events. Protects against key auto-repeat
/// and against the hook and OS registration both firing for one press.
const TOGGLE_DEBOUNCE: Duration = Duration::from_millis(220);

#[derive(Default)]
pub struct HotkeyState {
    registered: AtomicBool,
    last_trigger: Mutex<Option<Instant>>,
    error: Mutex<Option<String>>,
    shortcut: Mutex<Option<String>>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HotkeyStatus {
    pub registered: bool,
    pub shortcut: String,
    pub error: Option<String>,
}

/// Toggle Lumen at most once per debounce window.
fn trigger_toggle(app: &AppHandle) {
    let state = app.state::<HotkeyState>();
    let mut last_trigger = state.last_trigger.lock().unwrap_or_else(|e| e.into_inner());
    let now = Instant::now();
    if let Some(previous) = *last_trigger {
        if now.duration_since(previous) < TOGGLE_DEBOUNCE {
            return;
        }
    }
    *last_trigger = Some(now);
    drop(last_trigger);

    // Toggle immediately when hidden. When visible, ask the frontend to play
    // its short closing animation before hiding the window.
    window::toggle(app);
}

/// Build the global-shortcut plugin with Lumen's toggle handler.
pub fn plugin() -> tauri::plugin::TauriPlugin<tauri::Wry> {
    tauri_plugin_global_shortcut::Builder::new()
        .with_handler(|app, _shortcut, event| {
            if event.state() == ShortcutState::Pressed {
                trigger_toggle(app);
            }
        })
        .build()
}

fn register(app: &AppHandle, accelerator: &str) -> Result<(), String> {
    let shortcut: Shortcut = accelerator
        .parse()
        .map_err(|error| format!("invalid accelerator “{accelerator}”: {error}"))?;

    app.global_shortcut()
        .register(shortcut)
        .map_err(|error| error.to_string())
}

/// Activate Lumen's default global shortcut.
///
/// Succeeds when either the low-level hook or the standard OS registration is
/// active, because both deliver Alt+Space to Lumen. Fails only when neither
/// path could be installed, so the UI can explain the conflict.
pub fn activate(app: &AppHandle) -> Result<(), String> {
    let hook_result = hook::install(app);
    let register_result = register(app, DEFAULT_SHORTCUT);

    match (&hook_result, &register_result) {
        (Err(hook_error), Err(register_error)) => Err(format!(
            "keyboard hook: {hook_error}; OS registration: {register_error}"
        )),
        (hook, register) => {
            if let Err(error) = hook {
                eprintln!(
                    "lumen: low-level hotkey hook unavailable ({error}); using OS registration"
                );
            }
            if let Err(error) = register {
                eprintln!(
                    "lumen: OS hotkey registration unavailable ({error}); using keyboard hook"
                );
            }

            let state = app.state::<HotkeyState>();
            *state.shortcut.lock().unwrap_or_else(|e| e.into_inner()) =
                Some(DEFAULT_SHORTCUT.to_string());
            state.registered.store(true, Ordering::SeqCst);
            Ok(())
        }
    }
}

pub fn set_error(app: &AppHandle, error: String) {
    *app.state::<HotkeyState>()
        .error
        .lock()
        .unwrap_or_else(|e| e.into_inner()) = Some(error);
}

pub fn status(app: &AppHandle) -> HotkeyStatus {
    let state = app.state::<HotkeyState>();
    let registered = state.registered.load(Ordering::SeqCst);
    let shortcut = state
        .shortcut
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .clone()
        .unwrap_or_else(|| DEFAULT_SHORTCUT.to_string());
    let error = state.error.lock().unwrap_or_else(|e| e.into_inner()).clone();
    HotkeyStatus {
        registered,
        shortcut,
        error,
    }
}

#[cfg(target_os = "windows")]
mod hook {
    use super::*;
    use std::sync::mpsc;
    use std::sync::OnceLock;

    use windows_sys::Win32::UI::WindowsAndMessaging::{
        CallNextHookEx, DispatchMessageW, GetMessageW, SetWindowsHookExW, TranslateMessage,
        UnhookWindowsHookEx, KBDLLHOOKSTRUCT, MSG, WH_KEYBOARD_LL, WM_KEYDOWN, WM_SYSKEYDOWN,
    };

    const VK_SPACE: u32 = 0x20;
    const LLKHF_ALTDOWN: u32 = 0x20;
    /// A held shortcut repeats every few dozen milliseconds after the initial
    /// keyboard repeat delay. Ignoring presses that follow the previous one too
    /// closely keeps one hold from toggling twice, without relying on key-up
    /// events that can be lost when focus moves while the key is down.
    const REPEAT_GUARD: Duration = Duration::from_millis(600);

    static EVENT_SENDER: OnceLock<mpsc::Sender<()>> = OnceLock::new();
    static LAST_INTERCEPTED: Mutex<Option<Instant>> = Mutex::new(None);

    /// Low-level keyboard hook. It sees Alt+Space before apps and before other
    /// hooks installed earlier, swallows the key-down, and signals the worker
    /// thread. Key-up is passed on so no stale state can build up.
    unsafe extern "system" fn keyboard_proc(code: i32, wparam: usize, lparam: isize) -> isize {
        if code >= 0 {
            let event = &*(lparam as *const KBDLLHOOKSTRUCT);
            if event.vkCode == VK_SPACE {
                let message = wparam as u32;
                let is_key_down = message == WM_KEYDOWN || message == WM_SYSKEYDOWN;

                if is_key_down && (event.flags & LLKHF_ALTDOWN) != 0 {
                    let now = Instant::now();
                    let mut last = LAST_INTERCEPTED
                        .lock()
                        .unwrap_or_else(|e| e.into_inner());
                    let should_trigger = match *last {
                        Some(previous) => now.duration_since(previous) >= REPEAT_GUARD,
                        None => true,
                    };
                    *last = Some(now);
                    drop(last);

                    if should_trigger {
                        if let Some(sender) = EVENT_SENDER.get() {
                            let _ = sender.send(());
                        }
                    }
                    return 1;
                }
            }
        }

        CallNextHookEx(std::ptr::null_mut(), code, wparam, lparam)
    }

    pub(super) fn install(app: &AppHandle) -> Result<(), String> {
        let (event_tx, event_rx) = mpsc::channel::<()>();
        let (ready_tx, ready_rx) = mpsc::sync_channel::<Result<(), String>>(1);

        EVENT_SENDER
            .set(event_tx)
            .map_err(|_| "hotkey hook is already installed".to_string())?;

        // Toggle from a worker thread so the low-level hook callback returns
        // immediately, well inside the Windows hook timeout.
        let app_for_worker = app.clone();
        std::thread::Builder::new()
            .name("lumen-hotkey-worker".into())
            .spawn(move || {
                while event_rx.recv().is_ok() {
                    trigger_toggle(&app_for_worker);
                }
            })
            .map_err(|error| format!("could not start hotkey worker: {error}"))?;

        std::thread::Builder::new()
            .name("lumen-hotkey-hook".into())
            .spawn(move || {
                let hook = unsafe {
                    SetWindowsHookExW(WH_KEYBOARD_LL, Some(keyboard_proc), std::ptr::null_mut(), 0)
                };
                if hook.is_null() {
                    let _ = ready_tx.send(Err(format!(
                        "SetWindowsHookExW failed: {}",
                        std::io::Error::last_os_error()
                    )));
                    return;
                }

                let _ = ready_tx.send(Ok(()));

                // Low-level hooks are dispatched through their owner's queue.
                let mut message: MSG = unsafe { std::mem::zeroed() };
                unsafe {
                    loop {
                        if GetMessageW(&mut message, std::ptr::null_mut(), 0, 0) <= 0 {
                            break;
                        }
                        TranslateMessage(&message);
                        DispatchMessageW(&message);
                    }
                    UnhookWindowsHookEx(hook);
                }
            })
            .map_err(|error| format!("could not start hotkey hook thread: {error}"))?;

        match ready_rx.recv() {
            Ok(result) => result,
            Err(_) => Err("hotkey hook thread stopped before installing".into()),
        }
    }
}

#[cfg(not(target_os = "windows"))]
mod hook {
    use super::*;

    pub(super) fn install(_app: &AppHandle) -> Result<(), String> {
        Err("the low-level keyboard hook is only available on Windows".into())
    }
}
