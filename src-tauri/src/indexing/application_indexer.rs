//! Discovers installed applications from the Start Menu, registry App Paths
//! and a small set of built-in Windows entry points. Icons come from the
//! Windows shell and are stored as PNG in SQLite.

use std::collections::HashSet;
use std::path::{Path, PathBuf};

use crate::database::repository::{self, AppRecord};
use crate::database::Database;
use crate::system;

const SKIP_WORDS: &[&str] = &[
    "uninstall", "unins000", "disinstalla", "website", "help", "readme", "documentation",
    "license", "release notes", "what's new", "on the web", "homepage", "remove", "repair",
    "faqs", "frequently asked", "native message host",
];

fn shortcut_name(path: &Path) -> String {
    path.file_stem()
        .map(|s| s.to_string_lossy().trim().to_string())
        .unwrap_or_default()
}

fn should_skip_name(name: &str) -> bool {
    let lower = name.to_lowercase();
    SKIP_WORDS.iter().any(|w| lower.contains(w))
}

fn is_launchable_target(target: &str) -> bool {
    let lower = target.to_lowercase();
    if lower.starts_with("shell:") || lower.starts_with("ms-") || lower.starts_with('{') {
        return false;
    }
    let ext = Path::new(target)
        .extension()
        .map(|e| e.to_string_lossy().to_lowercase())
        .unwrap_or_default();
    matches!(ext.as_str(), "exe" | "com" | "bat" | "cmd" | "msc" | "cpl")
}

fn looks_like_url_shortcut(bytes: &[u8]) -> bool {
    let head = String::from_utf8_lossy(&bytes[..bytes.len().min(16)]).to_lowercase();
    head.contains("url=") || head.contains("[internet")
}

fn blocked_target(target: &str) -> bool {
    let lower = target.to_lowercase();
    let base = Path::new(&lower)
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_default();
    base.starts_with("unins")
        || matches!(
            base.as_str(),
            "rundll32.exe" | "msiexec.exe" | "regsvr32.exe" | "cmd.exe"
        )
}

fn collect_lnk_files(dir: &Path, out: &mut Vec<PathBuf>, depth: usize) {
    if depth > 6 {
        return;
    }
    let Ok(entries) = std::fs::read_dir(dir) else { return };
    for entry in entries.flatten() {
        let path = entry.path();
        let Ok(ft) = entry.file_type() else { continue };
        if ft.is_symlink() {
            continue;
        }
        if ft.is_dir() {
            collect_lnk_files(&path, out, depth + 1);
        } else if let Some(ext) = path.extension() {
            let ext = ext.to_string_lossy().to_lowercase();
            if ext == "lnk" {
                out.push(path);
            }
        }
    }
}

fn start_menu_dirs() -> Vec<(PathBuf, &'static str)> {
    let mut dirs = Vec::new();
    if let Ok(appdata) = std::env::var("APPDATA") {
        dirs.push((
            PathBuf::from(appdata).join(r"Microsoft\Windows\Start Menu\Programs"),
            "Start Menu",
        ));
    }
    if let Ok(programdata) = std::env::var("PROGRAMDATA") {
        dirs.push((
            PathBuf::from(programdata).join(r"Microsoft\Windows\Start Menu\Programs"),
            "Start Menu (all users)",
        ));
    }
    dirs
}

fn discover_start_menu(
    seen_keys: &mut HashSet<String>,
    seen_names: &mut HashSet<String>,
    seen_targets: &mut HashSet<String>,
    out: &mut Vec<AppRecord>,
) {
    let mut files = Vec::new();
    for (dir, _) in start_menu_dirs() {
        collect_lnk_files(&dir, &mut files, 0);
    }
    // User Start Menu comes first because start_menu_dirs puts APPDATA first.
    for path in files {
        let name = shortcut_name(&path);
        if name.is_empty() || should_skip_name(&name) {
            continue;
        }
        let path_text = repository::strip_verbatim(&path.to_string_lossy());
        let Ok(link) = lnk::ShellLink::open(&path, lnk::encoding::WINDOWS_1252) else {
            continue;
        };
        let Some(target) = link.link_target() else { continue };
        if !is_launchable_target(&target) {
            continue;
        }
        let target = repository::strip_verbatim(&target);
        if blocked_target(&target) {
            continue;
        }
        let args = link
            .string_data()
            .command_line_arguments()
            .clone()
            .unwrap_or_default();
        let working_dir = link
            .string_data()
            .working_dir()
            .clone()
            .filter(|w| !w.trim().is_empty());
        if !Path::new(&target).exists() {
            // Stale shortcut: keep it only if the shortcut itself can launch
            // via the shell (advertised MSI/UWP entries); otherwise skip.
            let lower = target.to_lowercase();
            if !(lower.contains("windowsapps") || lower.contains("system32")) {
                continue;
            }
        }
        let key = format!("{}|{}", target.to_lowercase(), args.trim().to_lowercase());
        let name_lower = name.to_lowercase();
        if seen_keys.contains(&key) || seen_names.contains(&name_lower) {
            continue;
        }
        let target_is_exe = target.to_lowercase().ends_with(".exe");
        let can_elevate = target_is_exe
            && Path::new(&target).is_file()
            && !target.to_lowercase().ends_with("\\explorer.exe");
        let source = if path_text.to_lowercase().starts_with(
            &std::env::var("APPDATA").unwrap_or_default().to_lowercase(),
        ) {
            "Start Menu"
        } else {
            "Start Menu (all users)"
        };
        let icon_png = system::extract_icon_png(&path_text)
            .or_else(|| system::extract_icon_png(&target));
        seen_keys.insert(key);
        seen_names.insert(name_lower);
        seen_targets.insert(target.to_lowercase());
        out.push(AppRecord {
            app_key: format!("sm:{}", target.to_lowercase()),
            name,
            target_path: target,
            shortcut_path: Some(path_text),
            arguments: args,
            working_dir,
            source: source.into(),
            icon_png,
            can_elevate,
        });
    }
}

fn prettify_exe_name(file_name: &str) -> String {
    let stem = file_name
        .strip_suffix(".exe")
        .or_else(|| file_name.strip_suffix(".EXE"))
        .unwrap_or(file_name);
    // Split CamelCase into words, preserve acronyms reasonably.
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
    out.trim().to_string()
}

fn discover_app_paths(
    seen_keys: &mut HashSet<String>,
    seen_names: &mut HashSet<String>,
    seen_targets: &mut HashSet<String>,
    out: &mut Vec<AppRecord>,
) {
    use winreg::enums::{HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE};
    use winreg::RegKey;

    let subkey = r"SOFTWARE\Microsoft\Windows\CurrentVersion\App Paths";
    let mut roots = vec![RegKey::predef(HKEY_CURRENT_USER), RegKey::predef(HKEY_LOCAL_MACHINE)];
    for root in roots.drain(..) {
        let Ok(key) = root.open_subkey(subkey) else { continue };
        for name in key.enum_keys().flatten() {
            let Ok(app_key) = key.open_subkey(&name) else { continue };
            let Ok(path): Result<String, _> = app_key.get_value("") else { continue };
            let path = repository::strip_verbatim(path.trim().trim_matches('"'));
            if path.is_empty() || !Path::new(&path).is_file() {
                continue;
            }
            let lower = path.to_lowercase();
            if !lower.ends_with(".exe") {
                continue;
            }
            let key = format!("{}|", lower);
            // Start Menu shortcuts often carry arguments (for example Chrome's
            // "--source-shortcut-location"), so also dedupe by target path.
            if seen_keys.contains(&key) || seen_targets.contains(&lower) {
                continue;
            }
            let mut display = prettify_exe_name(&name);
            if display.is_empty() || should_skip_name(&display) {
                continue;
            }
            if let Some(first) = display.chars().next() {
                if first.is_lowercase() {
                    display = first.to_uppercase().chain(display.chars().skip(1)).collect();
                }
            }
            // Skip diagnostic/helper executables registered in ALL CAPS
            // (IEXPLORE, IEDIAG) that are not user-facing applications.
            if display.len() <= 20
                && display.chars().any(|c| c.is_ascii_alphabetic())
                && display == display.to_uppercase()
            {
                continue;
            }
            if seen_names.contains(&display.to_lowercase()) {
                continue;
            }
            let icon_png = system::extract_icon_png(&path);
            let can_elevate = !lower.ends_with("\\explorer.exe") && !lower.ends_with("\\rundll32.exe");
            seen_keys.insert(key);
            seen_names.insert(display.to_lowercase());
            seen_targets.insert(lower.clone());
            out.push(AppRecord {
                app_key: format!("reg:{}", lower),
                name: display,
                target_path: path,
                shortcut_path: None,
                arguments: String::new(),
                working_dir: None,
                source: "App Paths".into(),
                icon_png,
                can_elevate,
            });
        }
    }
}

fn builtin_apps(
    seen_names: &HashSet<String>,
    seen_keys: &HashSet<String>,
    seen_targets: &HashSet<String>,
    out: &mut Vec<AppRecord>,
) {
    let system_root = std::env::var("SystemRoot").unwrap_or_else(|_| r"C:\Windows".into());
    let sys = PathBuf::from(&system_root).join("System32");
    let candidates: Vec<(&str, String, bool)> = vec![
        ("Notepad", sys.join("notepad.exe").to_string_lossy().to_string(), true),
        ("Calculator", sys.join("calc.exe").to_string_lossy().to_string(), true),
        ("File Explorer", PathBuf::from(&system_root).join("explorer.exe").to_string_lossy().to_string(), false),
        ("Command Prompt", sys.join("cmd.exe").to_string_lossy().to_string(), true),
        ("Windows PowerShell", sys.join(r"WindowsPowerShell\v1.0\powershell.exe").to_string_lossy().to_string(), true),
        ("Paint", sys.join("mspaint.exe").to_string_lossy().to_string(), true),
        ("Task Manager", sys.join("taskmgr.exe").to_string_lossy().to_string(), false),
        ("Control Panel", sys.join("control.exe").to_string_lossy().to_string(), false),
        ("Registry Editor", sys.join("regedit.exe").to_string_lossy().to_string(), true),
        ("Snipping Tool", sys.join("SnippingTool.exe").to_string_lossy().to_string(), false),
        ("Windows Terminal", sys.join(r"wt.exe").to_string_lossy().to_string(), false),
    ];
    for (name, target, can_elevate) in candidates {
        let lower_name = name.to_lowercase();
        let lower_target = target.to_lowercase();
        if seen_names.contains(&lower_name)
            || seen_keys.contains(&format!("{}|", lower_target))
            || seen_targets.contains(&lower_target)
        {
            continue;
        }
        if !Path::new(&target).is_file() {
            continue;
        }
        let icon_png = system::extract_icon_png(&target);
        out.push(AppRecord {
            app_key: format!("builtin:{}", lower_target),
            name: name.into(),
            target_path: target,
            shortcut_path: None,
            arguments: String::new(),
            working_dir: None,
            source: "Windows".into(),
            icon_png,
            can_elevate,
        });
    }
    // Protocol / packaged Windows apps that have no exe path.
    let protocol_apps: [(&str, &str, &str); 3] = [
        ("Settings", "ms-settings:", "Windows Settings"),
        ("Microsoft Store", "ms-windows-store:", "Microsoft Store"),
        ("Photos", "ms-photos:", "Photos"),
    ];
    for (name, protocol, icon_source) in protocol_apps {
        if seen_names.contains(&name.to_lowercase()) {
            continue;
        }
        // Extract a generic Windows icon from shell32 as fallback; real
        // packaged-app icons are not exposed through file shortcuts.
        let icon_png = system::extract_icon_png(icon_source)
            .or_else(|| system::extract_icon_png(&sys.join("shell32.dll").to_string_lossy()));
        out.push(AppRecord {
            app_key: format!("protocol:{}", protocol),
            name: name.into(),
            target_path: protocol.into(),
            shortcut_path: None,
            arguments: String::new(),
            working_dir: None,
            source: "Windows".into(),
            icon_png,
            can_elevate: false,
        });
    }
}

/// Refresh the persistent application catalog. Safe to call repeatedly.
pub fn refresh_apps(db: &Database) -> Result<usize, String> {
    let mut seen_keys = HashSet::new();
    let mut seen_names = HashSet::new();
    let mut seen_targets = HashSet::new();
    let mut apps = Vec::new();
    discover_start_menu(&mut seen_keys, &mut seen_names, &mut seen_targets, &mut apps);
    discover_app_paths(&mut seen_keys, &mut seen_names, &mut seen_targets, &mut apps);
    builtin_apps(&seen_names, &seen_keys, &seen_targets, &mut apps);
    apps.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
    let mut writer = db.writer();
    repository::sync_apps(&mut writer, &apps)?;
    drop(writer);
    Ok(apps.len())
}
