//! Thin Windows-specific helpers for monitor placement, window styling,
//! taskbar visibility and launching items through the Windows shell.

pub mod secret;

/// Files and operation read from the Windows clipboard (`CF_HDROP` plus the
/// preferred drop effect used by Explorer for cut versus copy).
#[derive(Debug, Clone, Default)]
pub struct ClipboardFiles {
    pub paths: Vec<std::path::PathBuf>,
    pub cut: bool,
}

#[cfg(target_os = "windows")]
mod platform {
    use std::ffi::{OsStr, OsString};
    use std::mem::{size_of, zeroed};
    use std::os::windows::ffi::{OsStrExt, OsStringExt};
    use std::ptr;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::OnceLock;

    use tauri::{AppHandle, Emitter};

    use super::ClipboardFiles;
    use windows_sys::Win32::Foundation::{GlobalFree, HWND, POINT, RECT};
    use windows_sys::Win32::Graphics::Dwm::{
        DwmSetWindowAttribute, DWMWA_BORDER_COLOR, DWMWA_COLOR_NONE,
        DWMWA_WINDOW_CORNER_PREFERENCE,
    };
    use windows_sys::Win32::Graphics::Gdi::{
        ClientToScreen, CreateCompatibleDC, CreateRoundRectRgn, DeleteDC, DeleteObject, GetDIBits,
        GetMonitorInfoW, GetObjectW, MonitorFromPoint, SetWindowRgn, BITMAP, BITMAPINFO,
        BITMAPINFOHEADER, DIB_RGB_COLORS, HGDIOBJ, MONITORINFO, MONITOR_DEFAULTTONEAREST,
    };
    use windows_sys::Win32::System::DataExchange::{
        CloseClipboard, EmptyClipboard, GetClipboardData, IsClipboardFormatAvailable, OpenClipboard,
        RegisterClipboardFormatW, SetClipboardData,
    };
    use windows_sys::Win32::System::Memory::{
        GlobalAlloc, GlobalLock, GlobalSize, GlobalUnlock, GMEM_MOVEABLE,
    };
    use windows_sys::Win32::System::Threading::{
        GetCurrentThread, SetThreadPriority, THREAD_PRIORITY_BELOW_NORMAL,
    };
    use windows_sys::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI};
    use windows_sys::Win32::UI::Shell::{
        DefSubclassProc, SetWindowSubclass, SHFileOperationW, SHGetFileInfoW, ShellExecuteExW,
        ShellExecuteW, FOF_ALLOWUNDO, FOF_NOERRORUI, FOF_NOCONFIRMATION, FOF_SILENT, FO_DELETE,
        SEE_MASK_INVOKEIDLIST, SHFILEINFOW, SHFILEOPSTRUCTW, SHELLEXECUTEINFOW, SHGFI_ICON,
        SHGFI_LARGEICON,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        BringWindowToTop, DestroyIcon, GetClientRect, GetCursorPos, GetIconInfo,
        GetWindowLongPtrW, GetWindowRect, SetForegroundWindow, SetWindowLongPtrW, SetWindowPos,
        ICONINFO, STYLESTRUCT, GWL_EXSTYLE, GWL_STYLE, SWP_FRAMECHANGED, SWP_NOACTIVATE,
        SWP_NOMOVE, SWP_NOSIZE, SWP_NOZORDER, SW_SHOWNORMAL, WM_NCACTIVATE, WM_NCCALCSIZE,
        WM_NCPAINT, WM_STYLECHANGING, WS_CAPTION, WS_EX_APPWINDOW, WS_EX_TOOLWINDOW,
    };

    /// Work area and effective DPI of one display, in physical pixels.
    #[derive(Debug, Clone, Copy)]
    pub struct DisplayBounds {
        pub left: i32,
        pub top: i32,
        pub right: i32,
        pub bottom: i32,
        pub dpi: u32,
    }

    impl DisplayBounds {
        pub fn width(self) -> i32 {
            self.right - self.left
        }

        pub fn height(self) -> i32 {
            self.bottom - self.top
        }
    }

    /// Display that currently contains the mouse cursor.
    pub fn display_under_cursor() -> DisplayBounds {
        let mut point = POINT { x: 0, y: 0 };
        // If the cursor cannot be read, fall back to the primary display.
        if unsafe { GetCursorPos(&mut point) } == 0 {
            return display_from_point(POINT { x: 0, y: 0 });
        }
        display_from_point(point)
    }

    /// Display that currently contains the window (by its center point).
    pub fn display_for_window(hwnd: isize) -> DisplayBounds {
        let mut rect: RECT = unsafe { zeroed() };
        let ok = unsafe { GetWindowRect(hwnd as HWND, &mut rect) };
        if ok == 0 || rect.right <= rect.left || rect.bottom <= rect.top {
            return display_under_cursor();
        }
        let center = POINT {
            x: rect.left + (rect.right - rect.left) / 2,
            y: rect.top + (rect.bottom - rect.top) / 2,
        };
        display_from_point(center)
    }

    fn display_from_point(point: POINT) -> DisplayBounds {
        unsafe {
            let monitor = MonitorFromPoint(point, MONITOR_DEFAULTTONEAREST);
            let mut info: MONITORINFO = zeroed();
            info.cbSize = size_of::<MONITORINFO>() as u32;

            let mut dpi_x: u32 = 96;
            let mut dpi_y: u32 = 96;
            let dpi_ok = GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut dpi_x, &mut dpi_y) >= 0;
            let dpi = if dpi_ok { dpi_x.max(96) } else { 96 };

            if GetMonitorInfoW(monitor, &mut info) != 0 {
                let work = info.rcWork;
                DisplayBounds {
                    left: work.left,
                    top: work.top,
                    right: work.right,
                    bottom: work.bottom,
                    dpi,
                }
            } else {
                // Extremely defensive fallback; this branch is not expected on Windows 11.
                DisplayBounds {
                    left: 0,
                    top: 0,
                    right: 1920,
                    bottom: 1040,
                    dpi,
                }
            }
        }
    }

    /// Remove the taskbar button and the Alt+Tab entry, so Lumen behaves like
    /// a background system panel.
    pub fn hide_from_taskbar(hwnd: isize) {
        unsafe {
            let style = GetWindowLongPtrW(hwnd as HWND, GWL_EXSTYLE);
            let new_style = (style | WS_EX_TOOLWINDOW as isize) & !(WS_EX_APPWINDOW as isize);
            if new_style != style {
                SetWindowLongPtrW(hwnd as HWND, GWL_EXSTYLE, new_style);
            }
        }
    }

    const BORDERLESS_SUBCLASS_ID: usize = 0x4C55_4D45;
    const WM_SYSKEYDOWN: u32 = 0x0104;
    const WM_SYSCHAR: u32 = 0x0106;
    const WM_SYSCOMMAND: u32 = 0x0112;
    const SC_KEYMENU: usize = 0xF100;
    const VK_SPACE: usize = 0x20;

    pub const EVENT_SHORTCUT_CAPTURE: &str = "lumen://shortcut-capture";
    static SHORTCUT_RECORDING: AtomicBool = AtomicBool::new(false);
    static SHORTCUT_APP: OnceLock<AppHandle> = OnceLock::new();

    /// Store the app handle used to forward the native Alt+Space key press to
    /// the shortcut recorder. Chromium does not deliver Alt+Space keydown to
    /// the page, so the frameless window subclass captures it directly.
    pub fn init_shortcut_capture(app: AppHandle) {
        let _ = SHORTCUT_APP.set(app);
    }

    /// Tell the window subclass whether the shortcut recorder is listening.
    pub fn set_shortcut_recording(active: bool) {
        SHORTCUT_RECORDING.store(active, Ordering::SeqCst);
    }

    fn notify_alt_space_recording() {
        if SHORTCUT_RECORDING.swap(false, Ordering::SeqCst) {
            if let Some(app) = SHORTCUT_APP.get() {
                let _ = app.emit(EVENT_SHORTCUT_CAPTURE, "Alt+Space");
            }
        }
    }

    /// Window subclass that keeps the frameless window truly caption-free.
    ///
    /// Tao keeps `WS_CAPTION` on undecorated windows (for shadow and resize
    /// behaviour) and Windows can later repaint the native caption strip over
    /// the webview after focus or theme changes. Filter that style bit out at
    /// its source and swallow non-client painting, while keeping
    /// `WS_THICKFRAME` / `WS_SYSMENU` for shadow, resize and native window
    /// behaviour.
    unsafe extern "system" fn borderless_proc(
        hwnd: HWND,
        msg: u32,
        wparam: usize,
        lparam: isize,
        _id: usize,
        _data: usize,
    ) -> isize {
        match msg {
            WM_STYLECHANGING if wparam as i32 == GWL_STYLE => {
                if lparam != 0 {
                    let styles = &mut *(lparam as *mut STYLESTRUCT);
                    styles.styleNew &= !WS_CAPTION;
                }
                DefSubclassProc(hwnd, msg, wparam, lparam)
            }
            // The plain RECT form falls through to DefWindowProc, which would
            // otherwise restore caption insets.
            WM_NCCALCSIZE if wparam == 0 => 0,
            WM_NCPAINT => 0,
            // Alt+Space opens the native window menu by default. Lumen uses
            // Alt+Space as its launcher shortcut, and the shortcut recorder
            // must be able to capture it again after a shortcut change.
            WM_SYSKEYDOWN if wparam == VK_SPACE => {
                notify_alt_space_recording();
                0
            }
            WM_SYSCHAR if wparam == VK_SPACE => {
                notify_alt_space_recording();
                0
            }
            // Chromium routes Alt+Space through the native window menu command.
            // Swallow it and forward the key press to an active recorder.
            WM_SYSCOMMAND if (wparam & 0xFFF0) == SC_KEYMENU && lparam == VK_SPACE as isize => {
                notify_alt_space_recording();
                0
            }
            // Still notify Tao of activation, but skip the non-client repaint.
            WM_NCACTIVATE => DefSubclassProc(hwnd, msg, wparam, -1),
            _ => DefSubclassProc(hwnd, msg, wparam, lparam),
        }
    }

    /// Permanently remove the native caption strip from the frameless window.
    pub fn strip_native_caption(hwnd: isize) {
        let window = hwnd as HWND;
        unsafe {
            let _ = SetWindowSubclass(
                window,
                Some(borderless_proc),
                BORDERLESS_SUBCLASS_ID,
                0,
            );
            let style = GetWindowLongPtrW(window, GWL_STYLE);
            let new_style = style & !(WS_CAPTION as isize);
            if new_style != style {
                SetWindowLongPtrW(window, GWL_STYLE, new_style);
            }
            // Recalculate the frame after the style change, without activating
            // or moving the window.
            SetWindowPos(
                window,
                ptr::null_mut(),
                0,
                0,
                0,
                0,
                SWP_FRAMECHANGED | SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE,
            );
        }
    }

    /// Turn off the DWM rounded corners. DWM draws a thin edge along its own
    /// rounded corners, which shows as a line around the panel. The panel's
    /// CSS border-radius already rounds the corners.
    pub fn disable_round_corners(hwnd: isize) {
        let preference: u32 = 1; // DWMWCP_DONOTROUND
        unsafe {
            DwmSetWindowAttribute(
                hwnd as HWND,
                DWMWA_WINDOW_CORNER_PREFERENCE as u32,
                &preference as *const u32 as *const _,
                size_of::<u32>() as u32,
            );
        }
    }

    /// Remove the native DWM window border.
    ///
    /// Suppress the DWM border in addition to disabling the native shadow.
    /// The rounded panel clip is applied separately by `apply_rounded_region`.
    pub fn remove_native_border(hwnd: isize) {
        let color: u32 = DWMWA_COLOR_NONE;
        unsafe {
            DwmSetWindowAttribute(
                hwnd as HWND,
                DWMWA_BORDER_COLOR as u32,
                &color as *const u32 as *const _,
                size_of::<u32>() as u32,
            );
        }
    }

    /// Client area relative to the outer window rect: (left inset, top inset,
    /// width, height) in physical pixels.
    fn client_frame(hwnd: isize) -> Option<(i32, i32, i32, i32)> {
        let window = hwnd as HWND;
        unsafe {
            let mut window_rect: RECT = zeroed();
            let mut client_rect: RECT = zeroed();
            let mut client_origin = POINT { x: 0, y: 0 };
            if GetWindowRect(window, &mut window_rect) == 0
                || GetClientRect(window, &mut client_rect) == 0
                || ClientToScreen(window, &mut client_origin) == 0
            {
                return None;
            }

            let width = client_rect.right - client_rect.left;
            let height = client_rect.bottom - client_rect.top;
            if width <= 0 || height <= 0 {
                return None;
            }

            Some((
                client_origin.x - window_rect.left,
                client_origin.y - window_rect.top,
                width,
                height,
            ))
        }
    }

    /// Invisible margins between the outer window rect and the client area:
    /// (left, top, right, bottom) in physical pixels. Tauri adds shadow margins
    /// on Windows, so centering the outer rect would visibly shift the panel.
    pub fn client_insets(hwnd: isize) -> Option<(i32, i32, i32, i32)> {
        let (left, top, width, height) = client_frame(hwnd)?;
        unsafe {
            let mut window_rect: RECT = zeroed();
            if GetWindowRect(hwnd as HWND, &mut window_rect) == 0 {
                return None;
            }
            Some((
                left,
                top,
                window_rect.right - window_rect.left - left - width,
                window_rect.bottom - window_rect.top - top - height,
            ))
        }
    }

    /// Clip the native window (including its acrylic backdrop) to a rounded
    /// rectangle that fits the real client area. CSS alone cannot clip the OS
    /// backdrop.
    ///
    /// Window regions use parent-window coordinates, while Tauri adds
    /// invisible shadow margins around the client area on Windows. The region
    /// must therefore start at the client origin and cover the client size,
    /// otherwise the panel is shifted and its right/bottom edges are cut off.
    /// Clipping to the client area also removes the native frame margins, which
    /// otherwise paint a light strip around the floating panel.
    pub fn apply_rounded_region(hwnd: isize, radius_px: f64) {
        let Some((left, top, width, height)) = client_frame(hwnd) else {
            return;
        };
        let radius = (radius_px.round() as i32).clamp(1, width.min(height) / 2);
        let diameter = radius * 2;

        unsafe {
            // The +1 keeps the right and bottom edges inside the region.
            let region = CreateRoundRectRgn(
                left,
                top,
                left + width + 1,
                top + height + 1,
                diameter,
                diameter,
            );
            if !region.is_null() {
                // SetWindowRgn takes ownership of the region handle.
                SetWindowRgn(hwnd as HWND, region, 1);
            }
        }
    }

    /// Bring Lumen to the foreground and give it keyboard focus.
    pub fn activate(hwnd: isize) {
        unsafe {
            BringWindowToTop(hwnd as HWND);
            SetForegroundWindow(hwnd as HWND);
        }
    }

    /// Open a URL, folder, file or installed application with the default
    /// Windows shell handler.
    ///
    /// The verb is left unset on purpose: packaged (Store) apps registered in
    /// App Paths fail silently when ShellExecuteW is given an explicit "open"
    /// verb, while the default verb launches them correctly.
    pub fn shell_open(target: &str) -> Result<(), String> {
        shell_execute(None, target, None, None)
    }

    fn wide(text: &str) -> Vec<u16> {
        OsStr::new(text).encode_wide().chain(std::iter::once(0)).collect()
    }

    fn shell_execute(verb: Option<&str>, file: &str, params: Option<&str>, dir: Option<&str>) -> Result<(), String> {
        let operation = verb.map(wide);
        let file_w = wide(file);
        let params_w = params.filter(|p| !p.trim().is_empty()).map(wide);
        let dir_w = dir.filter(|d| !d.trim().is_empty()).map(wide);
        let result = unsafe {
            ShellExecuteW(
                ptr::null_mut(),
                operation.as_ref().map_or(ptr::null(), |v| v.as_ptr()),
                file_w.as_ptr(),
                params_w.as_ref().map_or(ptr::null(), |v| v.as_ptr()),
                dir_w.as_ref().map_or(ptr::null(), |v| v.as_ptr()),
                SW_SHOWNORMAL,
            )
        };
        let code = result as isize;
        if code > 32 {
            Ok(())
        } else {
            Err(format!("Windows shell returned code {code}"))
        }
    }

    /// Open Explorer with the item selected (or the folder itself).
    pub fn reveal_in_explorer(path: &str) -> Result<(), String> {
        use std::os::windows::process::CommandExt;
        use std::process::Command;
        let target = std::path::Path::new(path);
        let mut cmd = Command::new("explorer.exe");
        if target.is_dir() {
            cmd.raw_arg(format!("\"{}\"", path));
        } else {
            cmd.raw_arg(format!("/select,\"{}\"", path));
        }
        cmd.spawn().map(|_| ()).map_err(|e| format!("explorer: {e}"))
    }

    /// Extract the Windows shell icon of a file, shortcut or executable as PNG.
    pub fn extract_icon_png(path: &str) -> Option<Vec<u8>> {
        let path_w = wide(path);
        unsafe {
            let mut info: SHFILEINFOW = zeroed();
            let result = SHGetFileInfoW(
                path_w.as_ptr(),
                0,
                &mut info,
                size_of::<SHFILEINFOW>() as u32,
                SHGFI_ICON | SHGFI_LARGEICON,
            );
            if result == 0 || info.hIcon.is_null() {
                return None;
            }
            let png = icon_to_png(info.hIcon);
            DestroyIcon(info.hIcon);
            png
        }
    }

    pub(super) unsafe fn icon_to_png(hicon: *mut std::ffi::c_void) -> Option<Vec<u8>> {
        let mut icon_info: ICONINFO = zeroed();
        if GetIconInfo(hicon, &mut icon_info) == 0 {
            return None;
        }
        if icon_info.hbmColor.is_null() {
            if !icon_info.hbmMask.is_null() {
                DeleteObject(icon_info.hbmMask as HGDIOBJ);
            }
            return None;
        }
        let mut bitmap: BITMAP = zeroed();
        let ok = GetObjectW(
            icon_info.hbmColor as HGDIOBJ,
            size_of::<BITMAP>() as i32,
            &mut bitmap as *mut BITMAP as *mut std::ffi::c_void,
        );
        let width = bitmap.bmWidth;
        let height = bitmap.bmHeight.abs();
        if ok == 0 || width <= 0 || height <= 0 || width > 512 || height > 512 {
            DeleteObject(icon_info.hbmColor as HGDIOBJ);
            DeleteObject(icon_info.hbmMask as HGDIOBJ);
            return None;
        }
        let dc = CreateCompatibleDC(ptr::null_mut());
        let mut bmi: BITMAPINFO = zeroed();
        bmi.bmiHeader.biSize = size_of::<BITMAPINFOHEADER>() as u32;
        bmi.bmiHeader.biWidth = width;
        bmi.bmiHeader.biHeight = -height; // top-down
        bmi.bmiHeader.biPlanes = 1;
        bmi.bmiHeader.biBitCount = 32;
        bmi.bmiHeader.biCompression = DIB_RGB_COLORS;
        let mut bgra = vec![0u8; (width * height * 4) as usize];
        let lines = GetDIBits(
            dc,
            icon_info.hbmColor,
            0,
            height as u32,
            bgra.as_mut_ptr() as *mut std::ffi::c_void,
            &mut bmi,
            DIB_RGB_COLORS,
        );
        if !dc.is_null() {
            DeleteDC(dc);
        }
        DeleteObject(icon_info.hbmColor as HGDIOBJ);
        DeleteObject(icon_info.hbmMask as HGDIOBJ);
        if lines == 0 {
            return None;
        }
        let has_alpha = bgra.chunks_exact(4).any(|p| p[3] != 0);
        let mut rgba = Vec::with_capacity(bgra.len());
        for px in bgra.chunks_exact(4) {
            let (b, g, r, a) = (px[0], px[1], px[2], px[3]);
            if has_alpha {
                // Shell icons are straight alpha; keep RGB even when alpha is 0.
                rgba.extend_from_slice(&[r, g, b, a]);
            } else {
                let alpha = if r == 0 && g == 0 && b == 0 { 0 } else { 255 };
                rgba.extend_from_slice(&[r, g, b, alpha]);
            }
        }
        let mut out = Vec::new();
        {
            let mut encoder = png::Encoder::new(&mut out, width as u32, height as u32);
            encoder.set_color(png::ColorType::Rgba);
            encoder.set_depth(png::BitDepth::Eight);
            let mut writer = encoder.write_header().ok()?;
            writer.write_image_data(&rgba).ok()?;
        }
        Some(out)
    }

    const CF_UNICODETEXT: u32 = 13;
    const CF_HDROP: u32 = 15;
    const DROPEFFECT_COPY: u32 = 1;
    const DROPEFFECT_MOVE: u32 = 2;

    fn wide_null(text: &str) -> Vec<u16> {
        OsStr::new(text).encode_wide().chain(std::iter::once(0)).collect()
    }

    unsafe fn open_clipboard_retry() -> Result<(), String> {
        for _ in 0..25 {
            if OpenClipboard(ptr::null_mut()) != 0 {
                return Ok(());
            }
            std::thread::sleep(std::time::Duration::from_millis(40));
        }
        Err("The clipboard is busy. Try again.".into())
    }

    unsafe fn write_clipboard_entry(format: u32, bytes: &[u8]) -> Result<(), String> {
        let handle = GlobalAlloc(GMEM_MOVEABLE, bytes.len().max(1));
        if handle.is_null() {
            return Err("Could not allocate clipboard memory.".into());
        }
        let ptr = GlobalLock(handle) as *mut u8;
        if ptr.is_null() {
            GlobalFree(handle);
            return Err("Could not lock clipboard memory.".into());
        }
        if !bytes.is_empty() {
            std::ptr::copy_nonoverlapping(bytes.as_ptr(), ptr, bytes.len());
        }
        GlobalUnlock(handle);
        if SetClipboardData(format, handle).is_null() {
            GlobalFree(handle);
            return Err("Could not write to the clipboard.".into());
        }
        Ok(())
    }

    fn write_clipboard_entries(entries: &[(u32, Vec<u8>)]) -> Result<(), String> {
        unsafe {
            open_clipboard_retry()?;
            let result = (|| -> Result<(), String> {
                let _ = EmptyClipboard();
                for (format, bytes) in entries {
                    write_clipboard_entry(*format, bytes)?;
                }
                Ok(())
            })();
            CloseClipboard();
            result
        }
    }

    pub fn copy_text_to_clipboard(text: &str) -> Result<(), String> {
        let units = wide_null(text);
        let bytes = unsafe {
            std::slice::from_raw_parts(units.as_ptr() as *const u8, units.len() * 2).to_vec()
        };
        write_clipboard_entries(&[(CF_UNICODETEXT, bytes)])
    }

    /// Put one or more file references on the clipboard as `CF_HDROP` with the
    /// Explorer "Preferred DropEffect" value so paste into Explorer copies or
    /// moves the items exactly like Explorer's own Ctrl+C / Ctrl+X.
    pub fn copy_files_to_clipboard(paths: &[String], cut: bool) -> Result<(), String> {
        if paths.is_empty() {
            return Err("There are no items to copy.".into());
        }
        let mut units: Vec<u16> = Vec::new();
        for path in paths {
            if path.is_empty() || path.contains('\0') {
                return Err("The item path is not valid.".into());
            }
            units.extend(OsStr::new(path).encode_wide());
            units.push(0);
        }
        units.push(0);
        let header_size = 20usize; // sizeof(DROPFILES)
        let mut bytes = vec![0u8; header_size + units.len() * 2];
        unsafe {
            let p = bytes.as_mut_ptr();
            *(p as *mut u32) = header_size as u32; // pFiles
            *(p.add(4) as *mut i32) = 0; // pt.x
            *(p.add(8) as *mut i32) = 0; // pt.y
            *(p.add(12) as *mut i32) = 0; // fNC
            *(p.add(16) as *mut i32) = 1; // fWide
            std::ptr::copy_nonoverlapping(
                units.as_ptr() as *const u8,
                p.add(header_size),
                units.len() * 2,
            );
        }
        let effect_name = wide_null("Preferred DropEffect");
        let effect_format = unsafe { RegisterClipboardFormatW(effect_name.as_ptr()) };
        let effect = if cut { DROPEFFECT_MOVE } else { DROPEFFECT_COPY };
        let mut entries = vec![(CF_HDROP, bytes)];
        if effect_format != 0 {
            entries.push((effect_format, effect.to_le_bytes().to_vec()));
        }
        write_clipboard_entries(&entries)
    }

    /// Read file references and the cut/copy effect from the Windows clipboard.
    pub fn read_clipboard_files() -> Result<ClipboardFiles, String> {
        unsafe {
            if IsClipboardFormatAvailable(CF_HDROP) == 0 {
                return Ok(ClipboardFiles::default());
            }
            open_clipboard_retry()?;
            let result = (|| -> Result<ClipboardFiles, String> {
                let handle = GetClipboardData(CF_HDROP);
                if handle.is_null() {
                    return Err("Could not read the clipboard.".into());
                }
                let ptr = GlobalLock(handle) as *const u8;
                if ptr.is_null() {
                    return Err("Could not lock the clipboard.".into());
                }
                let size = GlobalSize(handle);
                let bytes = std::slice::from_raw_parts(ptr, size).to_vec();
                GlobalUnlock(handle);
                if bytes.len() < 20 {
                    return Err("The clipboard file list is not valid.".into());
                }
                let read_u32 = |offset: usize| {
                    u32::from_le_bytes([
                        bytes[offset],
                        bytes[offset + 1],
                        bytes[offset + 2],
                        bytes[offset + 3],
                    ])
                };
                let p_files = read_u32(0) as usize;
                let f_wide = read_u32(16) as i32;
                if f_wide == 0 || p_files < 20 || p_files >= bytes.len() {
                    return Err("The clipboard file list is not in Unicode format.".into());
                }
                let units_len = (bytes.len() - p_files) / 2;
                let mut units = Vec::with_capacity(units_len);
                for chunk in bytes[p_files..].chunks_exact(2) {
                    units.push(u16::from_le_bytes([chunk[0], chunk[1]]));
                }
                let mut paths: Vec<std::path::PathBuf> = Vec::new();
                let mut current: Vec<u16> = Vec::new();
                for unit in units {
                    if unit == 0 {
                        if current.is_empty() {
                            break;
                        }
                        let os = OsString::from_wide(&current);
                        paths.push(std::path::PathBuf::from(os));
                        current.clear();
                    } else {
                        current.push(unit);
                    }
                }
                let mut cut = false;
                let effect_name = wide_null("Preferred DropEffect");
                let effect_format = RegisterClipboardFormatW(effect_name.as_ptr());
                if effect_format != 0 && IsClipboardFormatAvailable(effect_format) != 0 {
                    let effect = GetClipboardData(effect_format);
                    if !effect.is_null() {
                        let effect_ptr = GlobalLock(effect) as *const u8;
                        if !effect_ptr.is_null() {
                            let effect_size = GlobalSize(effect);
                            if effect_size >= 4 {
                                let slice = std::slice::from_raw_parts(effect_ptr, 4);
                                let value = u32::from_le_bytes([
                                    slice[0], slice[1], slice[2], slice[3],
                                ]);
                                cut = (value & DROPEFFECT_MOVE) != 0;
                            }
                            GlobalUnlock(effect);
                        }
                    }
                }
                Ok(ClipboardFiles { paths, cut })
            })();
            CloseClipboard();
            result
        }
    }

    /// Open the native Windows properties dialog for a file or folder.
    pub fn show_properties(path: &str) -> Result<(), String> {
        let verb = wide_null("properties");
        let file = wide_null(path);
        let mut info: SHELLEXECUTEINFOW = unsafe { zeroed() };
        info.cbSize = size_of::<SHELLEXECUTEINFOW>() as u32;
        info.fMask = SEE_MASK_INVOKEIDLIST;
        info.lpVerb = verb.as_ptr();
        info.lpFile = file.as_ptr();
        info.nShow = SW_SHOWNORMAL;
        let ok = unsafe { ShellExecuteExW(&mut info) };
        if ok != 0 {
            Ok(())
        } else {
            Err(format!(
                "Windows could not show properties ({}).",
                std::io::Error::last_os_error()
            ))
        }
    }

    /// Show the native Windows "Open with" application picker for a file.
    pub fn open_with(path: &str) -> Result<(), String> {
        use std::process::Command;
        let system_root = std::env::var("SystemRoot").unwrap_or_else(|_| r"C:\Windows".into());
        let helper = std::path::Path::new(&system_root)
            .join("System32")
            .join("OpenWith.exe");
        if helper.is_file() {
            Command::new(helper)
                .arg(path)
                .spawn()
                .map(|_| ())
                .map_err(|e| format!("Could not open the Open with dialog: {e}"))
        } else {
            let dir = std::path::Path::new(path)
                .parent()
                .map(|p| p.to_string_lossy().to_string());
            shell_execute(Some("openas"), path, None, dir.as_deref())
                .map_err(|e| format!("Could not open the Open with dialog: {e}"))
        }
    }

    /// Open a terminal in the given directory. Windows Terminal is preferred;
    /// Windows PowerShell is the fallback. No shell command string is built.
    pub fn open_terminal(directory: &str) -> Result<(), String> {
        use std::process::Command;
        if !std::path::Path::new(directory).is_dir() {
            return Err("The folder is no longer on disk.".into());
        }
        if Command::new("wt.exe")
            .arg("-d")
            .arg(directory)
            .spawn()
            .is_ok()
        {
            return Ok(());
        }
        Command::new("powershell.exe")
            .arg("-NoExit")
            .current_dir(directory)
            .spawn()
            .map(|_| ())
            .map_err(|e| format!("Could not open a terminal: {e}"))
    }

    /// Move a file or folder to the Recycle Bin without a shell prompt.
    pub fn recycle_path(path: &str) -> Result<(), String> {
        let mut from: Vec<u16> = OsStr::new(path).encode_wide().collect();
        from.push(0);
        from.push(0);
        let mut op: SHFILEOPSTRUCTW = unsafe { zeroed() };
        op.wFunc = FO_DELETE;
        op.pFrom = from.as_ptr();
        op.fFlags = (FOF_ALLOWUNDO | FOF_NOCONFIRMATION | FOF_SILENT | FOF_NOERRORUI) as u16;
        let result = unsafe { SHFileOperationW(&mut op) };
        if result == 0 {
            Ok(())
        } else {
            Err(format!("Windows shell returned code {result}"))
        }
    }

    pub fn pick_folder_dialog() -> Option<String> {
        rfd::FileDialog::new()
            .set_title("Add a folder to Lumen")
            .pick_folder()
            .map(|p| p.to_string_lossy().to_string())
    }

    /// Take ownership of a GDI bitmap, read it as top-down RGBA pixels and
    /// release the native handle. Used for Windows shell video thumbnails.
    pub fn take_hbitmap_rgba(hbitmap: *mut std::ffi::c_void) -> Option<(u32, u32, Vec<u8>)> {
        if hbitmap.is_null() {
            return None;
        }
        unsafe {
            let mut bitmap: BITMAP = zeroed();
            let ok = GetObjectW(
                hbitmap as HGDIOBJ,
                size_of::<BITMAP>() as i32,
                &mut bitmap as *mut BITMAP as *mut std::ffi::c_void,
            );
            let width = bitmap.bmWidth;
            let height = bitmap.bmHeight.abs();
            let result = (|| {
                if ok == 0 || width <= 0 || height <= 0 || width > 4096 || height > 4096 {
                    return None;
                }
                let dc = CreateCompatibleDC(ptr::null_mut());
                if dc.is_null() {
                    return None;
                }
                let mut bmi: BITMAPINFO = zeroed();
                bmi.bmiHeader.biSize = size_of::<BITMAPINFOHEADER>() as u32;
                bmi.bmiHeader.biWidth = width;
                bmi.bmiHeader.biHeight = -height; // top-down
                bmi.bmiHeader.biPlanes = 1;
                bmi.bmiHeader.biBitCount = 32;
                bmi.bmiHeader.biCompression = DIB_RGB_COLORS;
                let mut bgra = vec![0u8; (width * height * 4) as usize];
                let lines = GetDIBits(
                    dc,
                    hbitmap as HGDIOBJ,
                    0,
                    height as u32,
                    bgra.as_mut_ptr() as *mut std::ffi::c_void,
                    &mut bmi,
                    DIB_RGB_COLORS,
                );
                DeleteDC(dc);
                if lines == 0 {
                    return None;
                }
                let has_alpha = bgra.chunks_exact(4).any(|px| px[3] != 0);
                let mut rgba = Vec::with_capacity(bgra.len());
                for px in bgra.chunks_exact(4) {
                    let (b, g, r, a) = (px[0], px[1], px[2], px[3]);
                    let alpha = if has_alpha { a } else { 255 };
                    rgba.extend_from_slice(&[r, g, b, alpha]);
                }
                Some((width as u32, height as u32, rgba))
            })();
            DeleteObject(hbitmap as HGDIOBJ);
            result
        }
    }

    /// Keep background indexing polite so typing and apps stay responsive.
    pub fn lower_thread_priority() {
        unsafe {
            SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_BELOW_NORMAL);
        }
    }
}

#[cfg(target_os = "windows")]
mod app_support;

#[cfg(target_os = "windows")]
mod clipboard_history;

#[cfg(target_os = "windows")]
mod http;

#[cfg(target_os = "windows")]
pub use clipboard_history::{
    clipboard_sequence, read_clipboard_snapshot, write_png_to_clipboard, CapturedContent,
    ClipboardSnapshot,
};

#[cfg(target_os = "windows")]
pub use http::http_get;

#[cfg(target_os = "windows")]
pub use app_support::{
    create_shortcut, expand_env_vars, extract_icon_from_source, file_company_name,
    launch_application, read_shortcut, start_menu_dirs, ComGuard, StartMenuDir,
};

#[cfg(test)]
pub use app_support::{
    build_executable_command_line, validate_executable_target, validate_packaged_target,
    validate_protocol_target,
};

#[cfg(target_os = "windows")]
pub use platform::{
    activate, client_insets, copy_files_to_clipboard,
    copy_text_to_clipboard, display_for_window, display_under_cursor, extract_icon_png,
    hide_from_taskbar, init_shortcut_capture, lower_thread_priority, open_terminal, open_with,
    disable_round_corners, pick_folder_dialog, read_clipboard_files, recycle_path,
    remove_native_border, reveal_in_explorer, set_shortcut_recording, shell_open,
    show_properties, strip_native_caption, take_hbitmap_rgba,
};
