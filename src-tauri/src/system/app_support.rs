//! Windows-native support for application discovery and launching:
//! shell-link resolution, known folders, executable metadata, icon extraction
//! and secure launch paths (CreateProcessW, packaged activation, protocol).
//! No shell command strings or script hosts are used for normal launches.

use std::ffi::OsStr;
use std::mem::{size_of, zeroed};
use std::os::windows::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use std::ptr;

use windows::core::{GUID, Interface, PCWSTR, PWSTR};
use windows::Win32::Foundation::CloseHandle;
use windows::Win32::Storage::FileSystem::{
    GetFileVersionInfoSizeW, GetFileVersionInfoW, VerQueryValueW, FILE_ATTRIBUTE_NORMAL,
};
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CoTaskMemFree, CoUninitialize, IPersistFile, CLSCTX_INPROC_SERVER,
    CLSCTX_LOCAL_SERVER, COINIT_MULTITHREADED, STGM_READ,
};
use windows::Win32::System::Threading::{
    CreateProcessW, PROCESS_CREATION_FLAGS, PROCESS_INFORMATION, STARTUPINFOW,
};
use windows::Win32::UI::Shell::{
    ApplicationActivationManager, IApplicationActivationManager, IShellLinkW, SHGetFileInfoW,
    SHGetKnownFolderPath, SHParseDisplayName, AO_NONE, FOLDERID_CommonPrograms, FOLDERID_Programs,
    SHFILEINFOW, SHGFI_ICON, SHGFI_LARGEICON, SHGFI_PIDL,
};
use windows::Win32::UI::Shell::Common::ITEMIDLIST;
use windows::Win32::UI::WindowsAndMessaging::DestroyIcon;

use super::platform::icon_to_png;

/// CLSID_ShellLink (not generated as a constant by the windows crate).
const CLSID_SHELL_LINK: GUID = GUID::from_u128(0x00021401_0000_0000_c000_000000000046);

/// Keeps COM initialized as MTA for the duration of a native call. MTA is
/// required so blocking WinRT `.join()` calls do not deadlock the caller.
pub struct ComGuard {
    uninit: bool,
}

impl ComGuard {
    /// Enter a multithreaded COM apartment. S_OK / S_FALSE mean this call
    /// initialized COM; RPC_E_CHANGED_MODE means COM is already initialized in
    /// another apartment and must not be balanced with CoUninitialize here.
    pub fn mta() -> Self {
        let hr = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
        Self {
            uninit: hr.is_ok(),
        }
    }
}

impl Drop for ComGuard {
    fn drop(&mut self) {
        if self.uninit {
            unsafe { CoUninitialize() };
        }
    }
}

fn wide(text: &str) -> Vec<u16> {
    OsStr::new(text).encode_wide().chain(std::iter::once(0)).collect()
}

fn from_wide_buf(buf: &[u16]) -> String {
    let end = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    String::from_utf16_lossy(&buf[..end])
}

/// Expand `%NAME%` environment references without invoking a shell.
pub fn expand_env_vars(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut rest = input;
    while let Some(start) = rest.find('%') {
        out.push_str(&rest[..start]);
        let after = &rest[start + 1..];
        if let Some(end) = after.find('%') {
            let name = &after[..end];
            if !name.is_empty() && !name.contains('%') {
                if let Ok(value) = std::env::var(name) {
                    out.push_str(&value);
                    rest = &after[end + 1..];
                    continue;
                }
            }
            out.push('%');
            out.push_str(name);
            out.push('%');
            rest = &after[end + 1..];
        } else {
            out.push('%');
            rest = after;
        }
    }
    out.push_str(rest);
    out
}

#[derive(Debug, Clone, Default)]
pub struct ShortcutInfo {
    pub target: String,
    pub arguments: String,
    pub working_dir: Option<String>,
}

/// Read a `.lnk` with the native shell-link COM object. Returns an error for
/// missing, corrupt or non-file shortcuts instead of panicking.
pub fn read_shortcut(path: &str) -> Result<ShortcutInfo, String> {
    if !Path::new(path).is_file() {
        return Err("Shortcut file is missing".into());
    }
    let _com = ComGuard::mta();
    unsafe {
        let link: IShellLinkW = CoCreateInstance(&CLSID_SHELL_LINK, None, CLSCTX_INPROC_SERVER)
            .map_err(|e| format!("shell link unavailable: {e}"))?;
        let persist: IPersistFile = link
            .cast()
            .map_err(|e| format!("shell link persistence unavailable: {e}"))?;
        persist
            .Load(PCWSTR(wide(path).as_ptr()), STGM_READ)
            .map_err(|e| format!("invalid shortcut: {e}"))?;

        let mut target_buf = vec![0u16; 1024];
        link.GetPath(&mut target_buf, ptr::null_mut(), 0)
            .map_err(|e| format!("shortcut target unavailable: {e}"))?;
        let mut args_buf = vec![0u16; 4096];
        link.GetArguments(&mut args_buf)
            .map_err(|e| format!("shortcut arguments unavailable: {e}"))?;
        let mut dir_buf = vec![0u16; 1024];
        link.GetWorkingDirectory(&mut dir_buf)
            .map_err(|e| format!("shortcut working directory unavailable: {e}"))?;
        let target = from_wide_buf(&target_buf).trim().to_string();
        let arguments = from_wide_buf(&args_buf);
        let working_dir = from_wide_buf(&dir_buf).trim().to_string();
        Ok(ShortcutInfo {
            target,
            arguments,
            working_dir: if working_dir.is_empty() {
                None
            } else {
                Some(working_dir)
            },
        })
    }
}

/// Create a Windows `.lnk` shortcut with the native shell-link COM object.
/// The caller chooses a validated, non-existing shortcut path.
pub fn create_shortcut(
    shortcut_path: &str,
    target: &str,
    working_dir: Option<&str>,
) -> Result<(), String> {
    let _com = ComGuard::mta();
    unsafe {
        let link: IShellLinkW = CoCreateInstance(&CLSID_SHELL_LINK, None, CLSCTX_INPROC_SERVER)
            .map_err(|e| format!("shell link unavailable: {e}"))?;
        let target_w = wide(target);
        link.SetPath(PCWSTR(target_w.as_ptr()))
            .map_err(|e| format!("shortcut target unavailable: {e}"))?;
        if let Some(dir) = working_dir.filter(|d| !d.trim().is_empty()) {
            let dir_w = wide(dir);
            link.SetWorkingDirectory(PCWSTR(dir_w.as_ptr()))
                .map_err(|e| format!("shortcut working directory unavailable: {e}"))?;
        }
        let description_w = wide("Created with Lumen");
        let _ = link.SetDescription(PCWSTR(description_w.as_ptr()));
        let persist: IPersistFile = link
            .cast()
            .map_err(|e| format!("shell link persistence unavailable: {e}"))?;
        let path_w = wide(shortcut_path);
        persist
            .Save(PCWSTR(path_w.as_ptr()), true)
            .map_err(|e| format!("could not save shortcut: {e}"))?;
    }
    Ok(())
}

#[derive(Debug, Clone)]
pub struct StartMenuDir {
    pub path: PathBuf,
    pub all_users: bool,
}

/// Current-user and all-users Start Menu program folders from known-folder
/// APIs (environment variables such as PROGRAMDATA can be absent in children).
pub fn start_menu_dirs() -> Vec<StartMenuDir> {
    let _com = ComGuard::mta();
    let mut out = Vec::new();
    for (folder_id, all_users) in [
        (&FOLDERID_Programs, false),
        (&FOLDERID_CommonPrograms, true),
    ] {
        unsafe {
            let Ok(pwstr) = SHGetKnownFolderPath(folder_id, windows::Win32::UI::Shell::KNOWN_FOLDER_FLAG(0), None) else {
                continue;
            };
            if pwstr.0.is_null() {
                continue;
            }
            let mut len = 0usize;
            while *pwstr.0.add(len) != 0 && len < 32768 {
                len += 1;
            }
            let text = String::from_utf16_lossy(std::slice::from_raw_parts(pwstr.0, len));
            CoTaskMemFree(Some(pwstr.0 as *const std::ffi::c_void));
            let path = PathBuf::from(text);
            if path.is_dir() && !out.iter().any(|d: &StartMenuDir| d.path == path) {
                out.push(StartMenuDir { path, all_users });
            }
        }
    }
    out
}

/// File description or company name from the executable's version resource.
pub fn file_version_string(path: &str, key: &str) -> Option<String> {
    if !Path::new(path).is_file() {
        return None;
    }
    let path_w = wide(path);
    unsafe {
        let size = GetFileVersionInfoSizeW(PCWSTR(path_w.as_ptr()), None);
        if size == 0 {
            return None;
        }
        let mut data = vec![0u8; size as usize];
        GetFileVersionInfoW(
            PCWSTR(path_w.as_ptr()),
            None,
            size,
            data.as_mut_ptr() as *mut std::ffi::c_void,
        )
        .ok()?;

        let mut translations: Vec<(u16, u16)> = Vec::new();
        let query = wide(r"\VarFileInfo\Translation");
        let mut ptr: *mut std::ffi::c_void = ptr::null_mut();
        let mut len: u32 = 0;
        if VerQueryValueW(
            data.as_ptr() as *const std::ffi::c_void,
            PCWSTR(query.as_ptr()),
            &mut ptr,
            &mut len,
        )
        .as_bool()
            && !ptr.is_null()
            && len >= 4
        {
            let units = std::slice::from_raw_parts(ptr as *const u16, (len as usize / 2).min(64));
            for pair in units.chunks_exact(2) {
                translations.push((pair[0], pair[1]));
            }
        }
        translations.push((0x0409, 0x04b0));
        for (lang, codepage) in translations {
            let sub = wide(&format!(
                "\\StringFileInfo\\{lang:04x}{codepage:04x}\\{key}"
            ));
            let mut value_ptr: *mut std::ffi::c_void = ptr::null_mut();
            let mut value_len: u32 = 0;
            if VerQueryValueW(
                data.as_ptr() as *const std::ffi::c_void,
                PCWSTR(sub.as_ptr()),
                &mut value_ptr,
                &mut value_len,
            )
            .as_bool()
                && !value_ptr.is_null()
                && value_len > 0
            {
                let units =
                    std::slice::from_raw_parts(value_ptr as *const u16, value_len as usize);
                let text = String::from_utf16_lossy(units)
                    .trim_matches('\0')
                    .trim()
                    .to_string();
                if !text.is_empty() {
                    return Some(text);
                }
            }
        }
    }
    None
}

pub fn file_company_name(path: &str) -> Option<String> {
    file_version_string(path, "CompanyName")
}

/// Extract the shell icon for a stored icon source. Shell locations
/// (`shell:AppsFolder\\<AUMID>`) use PIDL parsing; files and shortcuts use the
/// regular shell icon API. Falls back to the executable target when possible.
pub fn extract_icon_from_source(source: &str, target: &str) -> Option<Vec<u8>> {
    let source = source.trim();
    if !source.is_empty() {
        if source.to_lowercase().starts_with("shell:") {
            if let Some(png) = extract_icon_from_parsing_name(source) {
                return Some(png);
            }
        } else if Path::new(source).exists() {
            if let Some(png) = super::extract_icon_png(source) {
                return Some(png);
            }
        }
    }
    if !target.trim().is_empty() && Path::new(target).is_file() {
        return super::extract_icon_png(target);
    }
    None
}

pub fn extract_icon_from_parsing_name(name: &str) -> Option<Vec<u8>> {
    let _com = ComGuard::mta();
    let name_w = wide(name);
    unsafe {
        let mut pidl: *mut ITEMIDLIST = ptr::null_mut();
        SHParseDisplayName(PCWSTR(name_w.as_ptr()), None, &mut pidl, 0, None).ok()?;
        if pidl.is_null() {
            return None;
        }
        let mut info: SHFILEINFOW = zeroed();
        let result = SHGetFileInfoW(
            PCWSTR(pidl as *const u16),
            FILE_ATTRIBUTE_NORMAL,
            Some(&mut info),
            size_of::<SHFILEINFOW>() as u32,
            SHGFI_PIDL | SHGFI_ICON | SHGFI_LARGEICON,
        );
        CoTaskMemFree(Some(pidl as *const std::ffi::c_void));
        if result == 0 || info.hIcon.0.is_null() {
            return None;
        }
        let png = icon_to_png(info.hIcon.0);
        let _ = DestroyIcon(info.hIcon);
        png
    }
}

fn has_forbidden_path_chars(text: &str) -> bool {
    text.contains('"') || text.contains('\0') || text.contains('\r') || text.contains('\n')
}

/// Validate an executable launch target. Scripts, documents and arbitrary
/// shell targets are rejected; only existing `.exe`/`.com` files are allowed.
pub fn validate_executable_target(target: &str) -> Result<(), String> {
    if target.trim().is_empty() || has_forbidden_path_chars(target) {
        return Err("The application path is not valid.".into());
    }
    let extension = Path::new(target)
        .extension()
        .map(|e| e.to_string_lossy().to_lowercase())
        .unwrap_or_default();
    if extension != "exe" && extension != "com" {
        return Err("Only executable applications can be launched directly.".into());
    }
    if !Path::new(target).is_file() {
        return Err(
            "The application could not be found. It may have been uninstalled or moved.".into(),
        );
    }
    Ok(())
}

/// Build the `CreateProcessW` command line: the validated executable is always
/// quoted and shortcut arguments are passed verbatim as one opaque tail. No
/// shell interprets the string.
pub fn build_executable_command_line(target: &str, arguments: &str) -> Result<String, String> {
    if target.trim().is_empty() || has_forbidden_path_chars(target) {
        return Err("The application path is not valid.".into());
    }
    if arguments.contains('\0') {
        return Err("The application arguments are not valid.".into());
    }
    let mut line = format!("\"{target}\"");
    if !arguments.trim().is_empty() {
        line.push(' ');
        line.push_str(arguments);
    }
    Ok(line)
}

pub fn validate_packaged_target(aumid: &str) -> Result<(), String> {
    let aumid = aumid.trim();
    if aumid.is_empty()
        || !aumid.contains('!')
        || aumid.starts_with('!')
        || aumid.ends_with('!')
        || !aumid
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_' | '!'))
    {
        return Err("The packaged application identifier is not valid.".into());
    }
    Ok(())
}

/// Only Microsoft protocol handlers used by the small built-in catalog are
/// accepted; arbitrary schemes or file paths are rejected.
pub fn validate_protocol_target(target: &str) -> Result<(), String> {
    let lower = target.trim().to_lowercase();
    let Some((scheme, rest)) = lower.split_once(':') else {
        return Err("The application target is not valid.".into());
    };
    if !scheme.starts_with("ms-")
        || rest.contains('/')
        || rest.contains('\\')
        || rest.contains(char::is_whitespace)
        || !scheme
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '.'))
    {
        return Err("This application protocol is not supported.".into());
    }
    Ok(())
}

fn resolve_working_dir(target: &str, working_dir: Option<&str>) -> Option<String> {
    if let Some(dir) = working_dir.map(str::trim).filter(|d| !d.is_empty()) {
        let expanded = expand_env_vars(dir);
        if Path::new(&expanded).is_dir() {
            return Some(expanded);
        }
    }
    Path::new(target)
        .parent()
        .filter(|p| p.is_dir())
        .map(|p| p.to_string_lossy().to_string())
}

/// Launch an executable through CreateProcessW (no shell, no string
/// concatenation beyond quoting the validated program plus its opaque
/// shortcut arguments). Working directory and arguments are preserved.
pub fn launch_executable(
    target: &str,
    arguments: &str,
    working_dir: Option<&str>,
) -> Result<(), String> {
    validate_executable_target(target)?;
    let command_line = build_executable_command_line(target, arguments)?;
    let app_w = wide(target);
    let mut command_w = wide(&command_line);
    let cwd = resolve_working_dir(target, working_dir);
    let cwd_w = cwd.as_deref().map(wide);
    let mut startup: STARTUPINFOW = unsafe { zeroed() };
    startup.cb = size_of::<STARTUPINFOW>() as u32;
    let mut process: PROCESS_INFORMATION = unsafe { zeroed() };
    let cwd_ptr = cwd_w
        .as_ref()
        .map_or(PCWSTR(ptr::null()), |v| PCWSTR(v.as_ptr()));
    unsafe {
        CreateProcessW(
            PCWSTR(app_w.as_ptr()),
            Some(PWSTR(command_w.as_mut_ptr())),
            None,
            None,
            false,
            PROCESS_CREATION_FLAGS(0),
            None,
            cwd_ptr,
            &startup,
            &mut process,
        )
        .map_err(|e| format!("Windows could not start the application: {e}"))?;
        if !process.hProcess.0.is_null() {
            let _ = CloseHandle(process.hProcess);
        }
        if !process.hThread.0.is_null() {
            let _ = CloseHandle(process.hThread);
        }
    }
    Ok(())
}

/// Elevation goes through the shell's `runas` verb (UAC prompt), and only for
/// catalog entries explicitly marked as executable shortcuts.
pub fn launch_executable_elevated(
    target: &str,
    arguments: &str,
    working_dir: Option<&str>,
) -> Result<(), String> {
    validate_executable_target(target)?;
    let cwd = resolve_working_dir(target, working_dir);
    let verb_w = wide("runas");
    let file_w = wide(target);
    let params_w = if arguments.trim().is_empty() {
        None
    } else {
        Some(wide(arguments))
    };
    let dir_w = cwd.as_deref().map(wide);
    let params_ptr = params_w
        .as_ref()
        .map_or(PCWSTR(ptr::null()), |v| PCWSTR(v.as_ptr()));
    let dir_ptr = dir_w
        .as_ref()
        .map_or(PCWSTR(ptr::null()), |v| PCWSTR(v.as_ptr()));
    let result = unsafe {
        windows::Win32::UI::Shell::ShellExecuteW(
            None,
            PCWSTR(verb_w.as_ptr()),
            PCWSTR(file_w.as_ptr()),
            params_ptr,
            dir_ptr,
            windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL,
        )
    };
    let code = result.0 as isize;
    if code > 32 {
        Ok(())
    } else {
        Err(format!(
            "Windows could not run the application as administrator (shell error {code})."
        ))
    }
}

/// Activate a packaged (Store/MSIX) app through IApplicationActivationManager.
pub fn launch_packaged(aumid: &str, arguments: &str) -> Result<(), String> {
    validate_packaged_target(aumid)?;
    if arguments.contains('\0') {
        return Err("The application arguments are not valid.".into());
    }
    let _com = ComGuard::mta();
    let aumid_w = wide(aumid.trim());
    let args_w = wide(arguments);
    unsafe {
        let manager: IApplicationActivationManager =
            CoCreateInstance(&ApplicationActivationManager, None, CLSCTX_LOCAL_SERVER)
                .map_err(|e| format!("Windows application activation is unavailable: {e}"))?;
        manager
            .ActivateApplication(
                PCWSTR(aumid_w.as_ptr()),
                PCWSTR(args_w.as_ptr()),
                AO_NONE,
            )
            .map(|_pid| ())
            .map_err(|e| format!("Windows could not activate the packaged application: {e}"))
    }
}

/// Open a validated Microsoft protocol handler through the Windows shell.
pub fn launch_protocol(target: &str) -> Result<(), String> {
    validate_protocol_target(target)?;
    super::shell_open(target.trim())
        .map_err(|e| format!("Windows could not open the application: {e}"))
}

/// Route a launch from stored catalog metadata. The launch kind is explicit so
/// a file path is never passed to CreateProcessW unless it is a real
/// executable, and protocols are limited to the safe handler scheme.
pub fn launch_application(
    launch_kind: &str,
    target: &str,
    arguments: &str,
    working_dir: Option<&str>,
    as_admin: bool,
) -> Result<(), String> {
    match launch_kind {
        "packaged" => {
            if as_admin {
                return Err("Packaged applications cannot be elevated.".into());
            }
            launch_packaged(target, arguments)
        }
        "protocol" => {
            if as_admin {
                return Err("Protocol applications cannot be elevated.".into());
            }
            launch_protocol(target)
        }
        "executable" | "shortcut" | "" => {
            if as_admin {
                launch_executable_elevated(target, arguments, working_dir)
            } else {
                launch_executable(target, arguments, working_dir)
            }
        }
        _ => Err("This application type cannot be launched.".into()),
    }
}

