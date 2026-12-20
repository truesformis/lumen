//! Registry discovery: App Paths and installed-application (Uninstall) keys.
//! Inaccessible keys and malformed values are skipped, never fatal.

use std::path::Path;

use winreg::enums::{HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE};
use winreg::RegKey;

use crate::system;

use super::merge::{AppCandidate};
use super::shortcuts::should_skip_name;
use super::{PRIORITY_REGISTRY_APP_PATHS, PRIORITY_REGISTRY_UNINSTALL};

pub fn prettify_exe_name(file_name: &str) -> String {
    let stem = file_name
        .strip_suffix(".exe")
        .or_else(|| file_name.strip_suffix(".EXE"))
        .or_else(|| file_name.strip_suffix(".com"))
        .or_else(|| file_name.strip_suffix(".COM"))
        .unwrap_or(file_name);
    let mut out = String::new();
    let mut prev_lower = false;
    for ch in stem.chars() {
        if ch == '_' || ch == '-' {
            out.push(' ');
            prev_lower = false;
            continue;
        }
        if ch.is_uppercase() && prev_lower {
            out.push(' ');
        }
        out.push(ch);
        prev_lower = ch.is_lowercase() || ch.is_ascii_digit();
    }
    let trimmed = out.trim();
    let mut display: String = trimmed.chars().collect();
    if let Some(first) = display.chars().next() {
        if first.is_lowercase() {
            let upper: String = first.to_uppercase().chain(display.chars().skip(1)).collect();
            display = upper;
        }
    }
    display
}

fn is_blocked_target(target: &str) -> bool {
    let lower = target.to_lowercase();
    let base = Path::new(&lower)
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_default();
    base.starts_with("unins")
        || base.starts_with("unwise")
        || matches!(
            base.as_str(),
            "rundll32.exe"
                | "msiexec.exe"
                | "regsvr32.exe"
                | "cmd.exe"
                | "wscript.exe"
                | "cscript.exe"
                | "mshta.exe"
                | "explorer.exe"
                | "control.exe"
        )
}

fn is_packaged_install_path(target: &str) -> bool {
    target.to_lowercase().contains("\\windowsapps\\")
}

fn is_launchable_exe(target: &str) -> bool {
    let ext = Path::new(target)
        .extension()
        .map(|e| e.to_string_lossy().to_lowercase())
        .unwrap_or_default();
    matches!(ext.as_str(), "exe" | "com")
}

fn clean_path(raw: &str) -> String {
    let expanded = system::expand_env_vars(raw.trim());
    crate::database::repository::strip_verbatim(expanded.trim().trim_matches('"').trim())
}

fn looks_like_helper_exe(target: &str) -> bool {
    let base = Path::new(target)
        .file_name()
        .map(|n| n.to_string_lossy().to_lowercase())
        .unwrap_or_default();
    let stem = base.rsplit_once('.').map(|(s, _)| s).unwrap_or(&base);
    [
        "unins",
        "uninstall",
        "unwise",
        "update",
        "updater",
        "install",
        "setup",
        "helper",
        "crash",
        "report",
        "bugreport",
        "service",
        "clicktorun",
        "vcredist",
        "dotnet",
        "directx",
        "repair",
        "msiexec",
        "rundll32",
        "regsvr32",
        "cmd",
        "wscript",
        "cscript",
        "mshta",
    ]
    .iter()
    .any(|token| stem.contains(token))
}

/// Parse a `DisplayIcon` value into an executable path when the icon points
/// to an existing `.exe`/`.com`. Icon files (`.ico`, `.dll`) and uninstallers
/// are not launch targets.
pub fn display_icon_executable(raw: &str) -> Option<String> {
    let text = raw.trim();
    if text.is_empty() {
        return None;
    }
    let path_part = if let Some(rest) = text.strip_prefix('"') {
        rest.split('"').next().unwrap_or("").to_string()
    } else if let Some((before, after)) = text.rsplit_once(',') {
        let after = after.trim();
        if after.is_empty()
            || after.starts_with('-')
            || after.chars().all(|c| c.is_ascii_digit())
        {
            before.trim().to_string()
        } else {
            text.to_string()
        }
    } else {
        text.to_string()
    };
    let path = clean_path(&path_part);
    if path.is_empty()
        || !is_launchable_exe(&path)
        || is_blocked_target(&path)
        || looks_like_helper_exe(&path)
        || is_packaged_install_path(&path)
    {
        return None;
    }
    if !Path::new(&path).is_file() {
        return None;
    }
    Some(path)
}

/// Parse App Paths under an explicit registry root/subkey. Tests point this at
/// a temporary HKCU subkey.
pub fn discover_app_paths_from(root: &RegKey, subkey_path: &str) -> Vec<AppCandidate> {
    let Ok(key) = root.open_subkey(subkey_path) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for sub_name in key.enum_keys().flatten() {
        let Ok(app_key) = key.open_subkey(&sub_name) else {
            continue;
        };
        let Ok(raw_path): Result<String, _> = app_key.get_value("") else {
            continue;
        };
        let path = clean_path(&raw_path);
        if path.is_empty()
            || !is_launchable_exe(&path)
            || is_blocked_target(&path)
            || is_packaged_install_path(&path)
        {
            continue;
        }
        if !Path::new(&path).is_file() {
            continue;
        }
        let friendly: Option<String> = app_key
            .get_value("FriendlyAppName")
            .ok()
            .map(|s: String| s.trim().to_string())
            .filter(|s| !s.is_empty());
        let mut display = friendly.unwrap_or_else(|| prettify_exe_name(&sub_name));
        if display.is_empty() || should_skip_name(&display) {
            continue;
        }
        // Diagnostic/helper names registered in ALL CAPS (IEXPLORE, IEDIAG).
        if display.len() <= 20
            && display.chars().any(|c| c.is_ascii_alphabetic())
            && display == display.to_uppercase()
        {
            continue;
        }
        if let Some(first) = display.chars().next() {
            if first.is_lowercase() {
                display = first
                    .to_uppercase()
                    .chain(display.chars().skip(1))
                    .collect();
            }
        }
        let install_location = Path::new(&path)
            .parent()
            .map(|p| p.to_string_lossy().to_string())
            .unwrap_or_default();
        let publisher = system::file_company_name(&path).unwrap_or_default();
        out.push(AppCandidate {
            name: display,
            target_path: path.clone(),
            shortcut_path: None,
            arguments: String::new(),
            working_dir: None,
            source: "App Paths".into(),
            discovery_source: "registry_app_paths".into(),
            publisher,
            install_location,
            app_identifier: sub_name.trim().to_lowercase(),
            launch_kind: "executable".into(),
            icon_source: path,
            can_elevate: true,
            package_names: Vec::new(),
            app_id_hints: Vec::new(),
            hint_only: false,
            preferred_name: false,
            aliases: Vec::new(),
            priority: PRIORITY_REGISTRY_APP_PATHS,
        });
    }
    out
}

/// Parse installed-application entries under an explicit registry root/subkey.
pub fn discover_uninstall_from(root: &RegKey, subkey_path: &str) -> Vec<AppCandidate> {
    let Ok(key) = root.open_subkey(subkey_path) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for sub_name in key.enum_keys().flatten() {
        let Ok(app_key) = key.open_subkey(&sub_name) else {
            continue;
        };
        // Skip system components, child patches and update/hotfix entries.
        if app_key.get_value::<u32, _>("SystemComponent").unwrap_or(0) == 1 {
            continue;
        }
        if let Ok(parent) = app_key.get_value::<String, _>("ParentKeyName") {
            if !parent.trim().is_empty() {
                continue;
            }
        }
        if let Ok(parent) = app_key.get_value::<String, _>("ParentDisplayName") {
            if !parent.trim().is_empty() {
                continue;
            }
        }
        if let Ok(release) = app_key.get_value::<String, _>("ReleaseType") {
            let lower = release.to_lowercase();
            if lower.contains("update") || lower.contains("hotfix") || lower.contains("security") {
                continue;
            }
        }
        let Ok(display_name): Result<String, _> = app_key.get_value("DisplayName") else {
            continue;
        };
        let display_name = display_name.trim().to_string();
        if display_name.is_empty() || should_skip_name(&display_name) {
            continue;
        }
        let Ok(display_icon): Result<String, _> = app_key.get_value("DisplayIcon") else {
            continue;
        };
        let Some(target) = display_icon_executable(&display_icon) else {
            continue;
        };
        let install_location = app_key
            .get_value::<String, _>("InstallLocation")
            .ok()
            .map(|s| clean_path(&s))
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| {
                Path::new(&target)
                    .parent()
                    .map(|p| p.to_string_lossy().to_string())
                    .unwrap_or_default()
            });
        let publisher = app_key
            .get_value::<String, _>("Publisher")
            .ok()
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .or_else(|| system::file_company_name(&target))
            .unwrap_or_default();
        let working_dir = if !install_location.is_empty() && Path::new(&install_location).is_dir() {
            Some(install_location.clone())
        } else {
            None
        };
        out.push(AppCandidate {
            name: display_name,
            target_path: target.clone(),
            shortcut_path: None,
            arguments: String::new(),
            working_dir,
            source: "Installed app".into(),
            discovery_source: "registry_uninstall".into(),
            publisher,
            install_location,
            app_identifier: String::new(),
            launch_kind: "executable".into(),
            icon_source: target,
            can_elevate: true,
            package_names: Vec::new(),
            app_id_hints: Vec::new(),
            hint_only: false,
            preferred_name: false,
            aliases: Vec::new(),
            priority: PRIORITY_REGISTRY_UNINSTALL,
        });
    }
    out
}

pub fn discover_registry() -> Vec<AppCandidate> {
    let mut out = Vec::new();
    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    let hklm = RegKey::predef(HKEY_LOCAL_MACHINE);
    out.extend(discover_app_paths_from(
        &hkcu,
        r"SOFTWARE\Microsoft\Windows\CurrentVersion\App Paths",
    ));
    out.extend(discover_app_paths_from(
        &hklm,
        r"SOFTWARE\Microsoft\Windows\CurrentVersion\App Paths",
    ));
    out.extend(discover_app_paths_from(
        &hklm,
        r"SOFTWARE\WOW6432Node\Microsoft\Windows\CurrentVersion\App Paths",
    ));
    out.extend(discover_uninstall_from(
        &hkcu,
        r"SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall",
    ));
    out.extend(discover_uninstall_from(
        &hklm,
        r"SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall",
    ));
    out.extend(discover_uninstall_from(
        &hklm,
        r"SOFTWARE\WOW6432Node\Microsoft\Windows\CurrentVersion\Uninstall",
    ));
    out
}
