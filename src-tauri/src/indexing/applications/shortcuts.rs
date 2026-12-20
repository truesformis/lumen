//! Start Menu shortcut discovery (current user and all users).

use std::path::{Path, PathBuf};

use crate::system::{self, StartMenuDir};

use super::merge::{AppCandidate};
use super::{PRIORITY_START_MENU_ALL_USERS, PRIORITY_START_MENU_USER};

const SKIP_WORDS: &[&str] = &[
    "uninstall",
    "unins000",
    "disinstalla",
    "website",
    "help",
    "readme",
    "documentation",
    "license",
    "release notes",
    "what's new",
    "on the web",
    "homepage",
    "remove",
    "repair",
    "faqs",
    "frequently asked",
    "native message host",
    "crash reporter",
    "check for updates",
    "report a problem",
    "report a bug",
    "bug report",
    "documentation",
];

pub fn should_skip_name(name: &str) -> bool {
    let lower = name.to_lowercase();
    SKIP_WORDS.iter().any(|word| lower.contains(word))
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
        )
}

fn is_launchable_exe(target: &str) -> bool {
    let ext = Path::new(target)
        .extension()
        .map(|e| e.to_string_lossy().to_lowercase())
        .unwrap_or_default();
    matches!(ext.as_str(), "exe" | "com")
}

fn collect_lnk_files(dir: &Path, out: &mut Vec<PathBuf>, depth: usize) {
    if depth > 6 {
        return;
    }
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let Ok(file_type) = entry.file_type() else {
            continue;
        };
        if file_type.is_symlink() {
            continue;
        }
        if file_type.is_dir() {
            collect_lnk_files(&path, out, depth + 1);
        } else if path
            .extension()
            .map(|e| e.eq_ignore_ascii_case("lnk"))
            .unwrap_or(false)
        {
            out.push(path);
        }
    }
}

/// Discover shortcuts from explicit Start Menu directories. Exposed so tests
/// can use real temporary folders and real `.lnk` files.
pub fn discover_start_menu_from(dirs: &[StartMenuDir]) -> Vec<AppCandidate> {
    let mut out = Vec::new();
    for dir in dirs {
        let mut lnk_files = Vec::new();
        collect_lnk_files(&dir.path, &mut lnk_files, 0);
        lnk_files.sort_by(|a, b| a.to_string_lossy().to_lowercase().cmp(&b.to_string_lossy().to_lowercase()));
        for path in lnk_files {
            let Some(name) = path
                .file_stem()
                .map(|s| s.to_string_lossy().trim().to_string())
                .filter(|s| !s.is_empty())
            else {
                continue;
            };
            if should_skip_name(&name) {
                continue;
            }
            let shortcut_path = crate::database::repository::strip_verbatim(&path.to_string_lossy());
            // Missing, corrupt or non-shell shortcuts are skipped quietly.
            let Ok(info) = system::read_shortcut(&shortcut_path) else {
                continue;
            };
            let target = system::expand_env_vars(info.target.trim().trim_matches('"'));
            let target = crate::database::repository::strip_verbatim(target.trim());
            if target.is_empty()
                || !is_launchable_exe(&target)
                || is_blocked_target(&target)
                || target.to_lowercase().contains("\\windowsapps\\")
            {
                continue;
            }
            if !Path::new(&target).is_file() {
                continue;
            }
            let arguments = info.arguments.trim().to_string();
            let working_dir = info
                .working_dir
                .map(|dir| system::expand_env_vars(dir.trim()))
                .filter(|dir| !dir.is_empty());
            let install_location = Path::new(&target)
                .parent()
                .map(|p| p.to_string_lossy().to_string())
                .unwrap_or_default();
            let publisher = system::file_company_name(&target).unwrap_or_default();
            let base = Path::new(&target)
                .file_name()
                .map(|n| n.to_string_lossy().to_lowercase())
                .unwrap_or_default();
            let can_elevate = base != "explorer.exe" && base != "control.exe";
            out.push(AppCandidate {
                name,
                target_path: target.clone(),
                shortcut_path: Some(shortcut_path.clone()),
                arguments,
                working_dir,
                source: if dir.all_users {
                    "Start Menu (all users)".into()
                } else {
                    "Start Menu".into()
                },
                discovery_source: if dir.all_users {
                    "start_menu_all_users".into()
                } else {
                    "start_menu_user".into()
                },
                publisher,
                install_location,
                app_identifier: String::new(),
                launch_kind: "executable".into(),
                icon_source: shortcut_path,
                can_elevate,
                package_names: Vec::new(),
                app_id_hints: Vec::new(),
                hint_only: false,
                preferred_name: false,
                aliases: Vec::new(),
                priority: if dir.all_users {
                    PRIORITY_START_MENU_ALL_USERS
                } else {
                    PRIORITY_START_MENU_USER
                },
            });
        }
    }
    out
}

pub fn discover_start_menu() -> Vec<AppCandidate> {
    discover_start_menu_from(&system::start_menu_dirs())
}
