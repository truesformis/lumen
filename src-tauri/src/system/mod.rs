//! Thin Windows-specific helpers for monitor placement, window styling,
//! taskbar visibility and launching items through the Windows shell.

#[cfg(target_os = "windows")]
mod platform {
    use std::ffi::OsStr;
    use std::mem::{size_of, zeroed};
    use std::os::windows::ffi::OsStrExt;
    use std::ptr;

    use windows_sys::Win32::Foundation::{GlobalFree, HWND, POINT, RECT};
    use windows_sys::Win32::Graphics::Dwm::{
        DwmSetWindowAttribute, DWMWA_WINDOW_CORNER_PREFERENCE,
    };
    use windows_sys::Win32::Graphics::Gdi::{
        ClientToScreen, CreateCompatibleDC, CreateRoundRectRgn, DeleteDC, DeleteObject, GetDIBits,
        GetMonitorInfoW, GetObjectW, MonitorFromPoint, SetWindowRgn, BITMAP, BITMAPINFO,
        BITMAPINFOHEADER, DIB_RGB_COLORS, HGDIOBJ, MONITORINFO, MONITOR_DEFAULTTONEAREST,
    };
    use windows_sys::Win32::System::DataExchange::{
        CloseClipboard, EmptyClipboard, OpenClipboard, SetClipboardData,
    };
    use windows_sys::Win32::System::Memory::{
        GlobalAlloc, GlobalLock, GlobalUnlock, GMEM_MOVEABLE,
    };
    use windows_sys::Win32::System::Threading::{
        GetCurrentThread, SetThreadPriority, THREAD_PRIORITY_BELOW_NORMAL,
    };
    use windows_sys::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI};
    use windows_sys::Win32::UI::Shell::{
        DefSubclassProc, SetWindowSubclass, SHFileOperationW, SHGetFileInfoW, ShellExecuteW,
        FOF_ALLOWUNDO, FOF_NOERRORUI, FOF_NOCONFIRMATION, FOF_SILENT, FO_DELETE, SHFILEINFOW,
        SHFILEOPSTRUCTW, SHGFI_ICON, SHGFI_LARGEICON,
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

    /// Ask DWM for rounded corners. The exact 20px radius is also enforced by
    /// `apply_rounded_region`.
    pub fn prefer_round_corners(hwnd: isize) {
        let preference: u32 = 2; // DWMWCP_ROUND
        unsafe {
            DwmSetWindowAttribute(
                hwnd as HWND,
                DWMWA_WINDOW_CORNER_PREFERENCE as u32,
                &preference as *const u32 as *const _,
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

    pub fn open_shortcut(path: &str, working_dir: Option<&str>) -> Result<(), String> {
        shell_execute(None, path, None, working_dir)
    }

    pub fn open_executable(
        exe: &str,
        args: &str,
        working_dir: Option<&str>,
        as_admin: bool,
    ) -> Result<(), String> {
        let verb = if as_admin { Some("runas") } else { None };
        shell_execute(verb, exe, Some(args), working_dir)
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

    unsafe fn icon_to_png(hicon: *mut std::ffi::c_void) -> Option<Vec<u8>> {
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

    fn set_clipboard_bytes(format: u32, bytes: &[u8]) -> Result<(), String> {
        unsafe {
            let mut opened = false;
            for _ in 0..8 {
                if OpenClipboard(ptr::null_mut()) != 0 {
                    opened = true;
                    break;
                }
                std::thread::sleep(std::time::Duration::from_millis(15));
            }
            if !opened {
                return Err("Clipboard is busy".into());
            }
            let _ = EmptyClipboard();
            let handle = GlobalAlloc(GMEM_MOVEABLE, bytes.len());
            if handle.is_null() {
                CloseClipboard();
                return Err("Could not allocate clipboard memory".into());
            }
            let ptr = GlobalLock(handle) as *mut u8;
            if ptr.is_null() {
                GlobalFree(handle);
                CloseClipboard();
                return Err("Could not lock clipboard memory".into());
            }
            std::ptr::copy_nonoverlapping(bytes.as_ptr(), ptr, bytes.len());
            GlobalUnlock(handle);
            if SetClipboardData(format, handle as *mut std::ffi::c_void).is_null() {
                GlobalFree(handle);
                CloseClipboard();
                return Err("Could not write to clipboard".into());
            }
            CloseClipboard();
            Ok(())
        }
    }

    pub fn copy_text_to_clipboard(text: &str) -> Result<(), String> {
        let mut units: Vec<u16> = OsStr::new(text).encode_wide().collect();
        units.push(0);
        let bytes = unsafe {
            std::slice::from_raw_parts(units.as_ptr() as *const u8, units.len() * 2)
        };
        // CF_UNICODETEXT = 13
        set_clipboard_bytes(13, bytes)
    }

    pub fn copy_file_to_clipboard(path: &str) -> Result<(), String> {
        let mut units: Vec<u16> = OsStr::new(path).encode_wide().collect();
        units.push(0);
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
        // CF_HDROP = 15
        set_clipboard_bytes(15, &bytes)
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
pub use platform::{
    activate, apply_rounded_region, client_insets, copy_file_to_clipboard, copy_text_to_clipboard,
    display_for_window, display_under_cursor, extract_icon_png, hide_from_taskbar,
    lower_thread_priority, open_executable, open_shortcut, pick_folder_dialog,
    prefer_round_corners, recycle_path, reveal_in_explorer, shell_open, strip_native_caption,
    take_hbitmap_rgba,
};
