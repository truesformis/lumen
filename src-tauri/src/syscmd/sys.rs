//! Typed Windows API calls for the native command system.
//!
//! No shell interpreter (cmd.exe / PowerShell) is used, and no user-supplied
//! text reaches the OS: every function takes fixed arguments or validated
//! numbers. Operations run with the user's normal privileges; the only
//! privilege requested is SeShutdownPrivilege for shutdown/restart, which
//! Windows grants to interactive users.

use std::ffi::OsStr;
use std::mem::{size_of, zeroed};
use std::os::windows::ffi::OsStrExt;
use std::time::Duration;

use windows::Win32::Media::Audio::Endpoints::IAudioEndpointVolume;
use windows::Win32::Media::Audio::{
    eConsole, eRender, IMMDeviceEnumerator, MMDeviceEnumerator,
};
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CoUninitialize, CLSCTX_ALL, COINIT_MULTITHREADED,
};
use windows_sys::Win32::Foundation::{
    CloseHandle, FILETIME, HWND, LUID, BOOL,
};
use windows_sys::Win32::Security::{
    AdjustTokenPrivileges, LookupPrivilegeValueW, LUID_AND_ATTRIBUTES, SE_PRIVILEGE_ENABLED,
    TOKEN_ADJUST_PRIVILEGES, TOKEN_PRIVILEGES, TOKEN_QUERY,
};
use windows_sys::Win32::Storage::FileSystem::GetDiskFreeSpaceExW;
use windows_sys::Win32::System::Power::{
    GetSystemPowerStatus, SetSuspendState, SYSTEM_POWER_STATUS,
};
use windows_sys::Win32::System::Shutdown::{ExitWindowsEx, LockWorkStation};
use windows_sys::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};
use windows_sys::Win32::System::Threading::{
    GetCurrentProcess, GetSystemTimes, OpenProcessToken,
};
use windows_sys::Win32::UI::Shell::SHEmptyRecycleBinW;

const EWX_POWEROFF: u32 = 0x0000_0008;
const EWX_REBOOT: u32 = 0x0000_0002;
const SHERB_NOCONFIRMATION: u32 = 0x0000_0001;
const SHERB_NOPROGRESSUI: u32 = 0x0000_0002;
const SHERB_NOSOUND: u32 = 0x0000_0004;

fn wide(text: &str) -> Vec<u16> {
    OsStr::new(text)
        .encode_wide()
        .chain(std::iter::once(0))
        .collect()
}

// ---------------------------------------------------------------- power ----

fn enable_shutdown_privilege() -> Result<(), String> {
    unsafe {
        let mut token = std::ptr::null_mut();
        if OpenProcessToken(
            GetCurrentProcess(),
            TOKEN_ADJUST_PRIVILEGES | TOKEN_QUERY,
            &mut token,
        ) == 0
        {
            return Err(format!(
                "Windows did not allow access to the power token: {}",
                std::io::Error::last_os_error()
            ));
        }
        let name = wide("SeShutdownPrivilege");
        let mut luid = LUID {
            LowPart: 0,
            HighPart: 0,
        };
        if LookupPrivilegeValueW(std::ptr::null(), name.as_ptr(), &mut luid) == 0 {
            let error = std::io::Error::last_os_error();
            CloseHandle(token);
            return Err(format!("Windows did not find the shutdown privilege: {error}"));
        }
        let mut privileges: TOKEN_PRIVILEGES = zeroed();
        privileges.PrivilegeCount = 1;
        privileges.Privileges[0] = LUID_AND_ATTRIBUTES {
            Luid: luid,
            Attributes: SE_PRIVILEGE_ENABLED,
        };
        let ok = AdjustTokenPrivileges(
            token,
            0,
            &privileges,
            0,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
        );
        let error = std::io::Error::last_os_error();
        CloseHandle(token);
        if ok == 0 {
            return Err(format!("Windows denied the shutdown privilege: {error}"));
        }
        // AdjustTokenPrivileges reports success even when the privilege was
        // not assigned; ERROR_NOT_ALL_ASSIGNED (1300) means it was refused.
        if error.raw_os_error() == Some(1300) {
            return Err("Windows denied the shutdown privilege.".into());
        }
        Ok(())
    }
}

fn exit_windows(flags: u32, action: &str) -> Result<(), String> {
    enable_shutdown_privilege()?;
    let ok = unsafe { ExitWindowsEx(flags, 0) };
    if ok == 0 {
        Err(format!(
            "Windows refused to {action}: {}",
            std::io::Error::last_os_error()
        ))
    } else {
        Ok(())
    }
}

pub fn shutdown() -> Result<(), String> {
    exit_windows(EWX_POWEROFF, "shut down")
}

pub fn restart() -> Result<(), String> {
    exit_windows(EWX_REBOOT, "restart")
}

pub fn lock_workstation() -> Result<(), String> {
    let ok = unsafe { LockWorkStation() };
    if ok == 0 {
        Err(format!(
            "Windows refused to lock the screen: {}",
            std::io::Error::last_os_error()
        ))
    } else {
        Ok(())
    }
}

pub fn sleep() -> Result<(), String> {
    let ok = unsafe { SetSuspendState(0, 0, 0) };
    if ok == 0 {
        Err(format!(
            "Windows refused to enter sleep: {}",
            std::io::Error::last_os_error()
        ))
    } else {
        Ok(())
    }
}

pub fn empty_recycle_bin() -> Result<(), String> {
    let result = unsafe {
        SHEmptyRecycleBinW(
            std::ptr::null_mut::<std::ffi::c_void>() as HWND,
            std::ptr::null(),
            SHERB_NOCONFIRMATION | SHERB_NOPROGRESSUI | SHERB_NOSOUND,
        )
    };
    if result < 0 {
        Err(format!(
            "Windows could not empty the Recycle Bin (error 0x{:08X}).",
            result as u32
        ))
    } else {
        Ok(())
    }
}

// ---------------------------------------------------------------- audio ----

fn with_endpoint<T>(
    action: impl FnOnce(&IAudioEndpointVolume) -> windows::core::Result<T>,
) -> Result<T, String> {
    unsafe {
        let init = CoInitializeEx(None, COINIT_MULTITHREADED);
        let init_ok = init.is_ok();
        let result = (|| -> windows::core::Result<T> {
            let enumerator: IMMDeviceEnumerator =
                CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
            let device = enumerator.GetDefaultAudioEndpoint(eRender, eConsole)?;
            let endpoint: IAudioEndpointVolume = device.Activate(CLSCTX_ALL, None)?;
            action(&endpoint)
        })();
        if init_ok {
            CoUninitialize();
        }
        result.map_err(|error| format!("Windows audio is not available: {error}"))
    }
}

/// Current master volume as 0..=100 and whether the output is muted.
pub fn volume_state() -> Result<(u8, bool), String> {
    with_endpoint(|endpoint| unsafe {
        let scalar = endpoint.GetMasterVolumeLevelScalar()?;
        let muted = endpoint.GetMute()?.as_bool();
        Ok(((scalar.clamp(0.0, 1.0) * 100.0).round() as u8, muted))
    })
}

pub fn set_volume(level: u8) -> Result<(), String> {
    let clamped = level.min(100);
    with_endpoint(|endpoint| unsafe {
        endpoint.SetMasterVolumeLevelScalar(clamped as f32 / 100.0, std::ptr::null())
    })
}

pub fn change_volume(delta: i32) -> Result<u8, String> {
    let (current, _) = volume_state()?;
    let next = (current as i32 + delta).clamp(0, 100) as u8;
    set_volume(next)?;
    Ok(next)
}

pub fn set_mute(muted: bool) -> Result<(), String> {
    with_endpoint(|endpoint| unsafe { endpoint.SetMute(muted, std::ptr::null()) })
}

// -------------------------------------------------------------- system -----

pub struct BatteryInfo {
    pub present: bool,
    pub percent: Option<u8>,
    pub charging: bool,
    /// `Some(true)` when connected to power, `Some(false)` on battery.
    pub ac_online: Option<bool>,
}

pub fn battery_info() -> BatteryInfo {
    let mut status: SYSTEM_POWER_STATUS = unsafe { zeroed() };
    let ok = unsafe { GetSystemPowerStatus(&mut status) };
    if ok == 0 {
        return BatteryInfo {
            present: false,
            percent: None,
            charging: false,
            ac_online: None,
        };
    }
    let no_battery = status.BatteryFlag & 128 != 0 || status.BatteryFlag == 255;
    BatteryInfo {
        present: !no_battery,
        percent: if status.BatteryLifePercent <= 100 {
            Some(status.BatteryLifePercent)
        } else {
            None
        },
        charging: status.BatteryFlag & 8 != 0,
        ac_online: match status.ACLineStatus {
            0 => Some(false),
            1 => Some(true),
            _ => None,
        },
    }
}

/// (total physical bytes, available physical bytes)
pub fn memory_info() -> Result<(u64, u64), String> {
    let mut status: MEMORYSTATUSEX = unsafe { zeroed() };
    status.dwLength = size_of::<MEMORYSTATUSEX>() as u32;
    let ok = unsafe { GlobalMemoryStatusEx(&mut status) };
    if ok == 0 {
        Err("Windows did not report memory information.".into())
    } else {
        Ok((status.ullTotalPhys, status.ullAvailPhys))
    }
}

fn filetime_to_u64(ft: FILETIME) -> u64 {
    ((ft.dwHighDateTime as u64) << 32) | ft.dwLowDateTime as u64
}

fn cpu_times() -> Result<(u64, u64, u64), String> {
    let mut idle: FILETIME = unsafe { zeroed() };
    let mut kernel: FILETIME = unsafe { zeroed() };
    let mut user: FILETIME = unsafe { zeroed() };
    let ok = unsafe { GetSystemTimes(&mut idle, &mut kernel, &mut user) };
    if ok == 0 {
        return Err("Windows did not report CPU times.".into());
    }
    Ok((
        filetime_to_u64(idle),
        filetime_to_u64(kernel),
        filetime_to_u64(user),
    ))
}

/// Sample processor load over a short interval (about 200 ms). Only called
/// when a CPU command is recognized, never on every keystroke.
pub fn cpu_usage_percent() -> Result<f64, String> {
    let (idle1, kernel1, user1) = cpu_times()?;
    std::thread::sleep(Duration::from_millis(200));
    let (idle2, kernel2, user2) = cpu_times()?;
    let idle = idle2.saturating_sub(idle1);
    // Kernel time includes idle time.
    let kernel = kernel2.saturating_sub(kernel1);
    let user = user2.saturating_sub(user1);
    let total = kernel.saturating_add(user);
    if total == 0 {
        return Ok(0.0);
    }
    let busy = total.saturating_sub(idle);
    Ok(((busy as f64 / total as f64) * 100.0).clamp(0.0, 100.0))
}

/// (drive root, free bytes available, total bytes) for the Windows drive.
pub fn disk_info() -> Result<(String, u64, u64), String> {
    let system_drive = std::env::var("SystemDrive").unwrap_or_else(|_| "C:".into());
    let root = format!("{}\\", system_drive.trim_end_matches('\\'));
    let wide_root = wide(&root);
    let mut free_available: u64 = 0;
    let mut total: u64 = 0;
    let mut total_free: u64 = 0;
    let ok = unsafe {
        GetDiskFreeSpaceExW(
            wide_root.as_ptr(),
            &mut free_available,
            &mut total,
            &mut total_free,
        )
    };
    if ok == 0 {
        Err(format!(
            "Windows did not report disk space for {root}: {}",
            std::io::Error::last_os_error()
        ))
    } else {
        Ok((root, free_available, total))
    }
}

pub struct OsInfo {
    pub product: String,
    pub display_version: String,
    pub build: String,
    pub arch: String,
    pub cpus: usize,
    pub computer: String,
}

pub fn os_info() -> OsInfo {
    use winreg::enums::HKEY_LOCAL_MACHINE;
    use winreg::RegKey;

    let mut product = String::new();
    let mut display_version = String::new();
    let mut build = String::new();
    if let Ok(key) = RegKey::predef(HKEY_LOCAL_MACHINE)
        .open_subkey(r"SOFTWARE\Microsoft\Windows NT\CurrentVersion")
    {
        product = key.get_value::<String, _>("ProductName").unwrap_or_default();
        display_version = key
            .get_value::<String, _>("DisplayVersion")
            .or_else(|_| key.get_value::<String, _>("ReleaseId"))
            .unwrap_or_default();
        build = key
            .get_value::<String, _>("CurrentBuild")
            .or_else(|_| key.get_value::<String, _>("CurrentBuildNumber"))
            .unwrap_or_default();
        if let Ok(ubr) = key.get_value::<u32, _>("UBR") {
            if !build.is_empty() {
                build = format!("{build}.{ubr}");
            }
        }
    }
    // Windows 11 keeps "Windows 10" in ProductName for compatibility.
    let build_number: u32 = build
        .split('.')
        .next()
        .and_then(|part| part.parse().ok())
        .unwrap_or(0);
    if build_number >= 22000 && product.starts_with("Windows 10") {
        product = product.replacen("Windows 10", "Windows 11", 1);
    }
    if product.is_empty() {
        product = "Windows".into();
    }
    OsInfo {
        product,
        display_version,
        build,
        arch: std::env::consts::ARCH.to_string(),
        cpus: std::thread::available_parallelism()
            .map(|n| n.get())
            .unwrap_or(0),
        computer: std::env::var("COMPUTERNAME").unwrap_or_default(),
    }
}

// Keep the BOOL import used on every cfg path so warnings stay quiet.
#[allow(dead_code)]
fn _bool_marker(value: BOOL) -> BOOL {
    value
}
