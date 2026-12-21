//! Packaged (Store/MSIX) application enumeration through Windows package and
//! application-list APIs.

use windows::core::HSTRING;
use windows::ApplicationModel::PackageSignatureKind;
use windows::Management::Deployment::PackageManager;

use super::merge::AppCandidate;
use super::{PRIORITY_PACKAGED};

pub fn discover_packaged() -> Vec<AppCandidate> {
    let mut out = Vec::new();
    // WinRT activation and blocking `.join()` need an initialized MTA.
    let _com = crate::system::ComGuard::mta();
    let manager = match PackageManager::new() {
        Ok(manager) => manager,
        Err(error) => {
            crate::elog!("lumen: packaged app manager unavailable: {error}");
            return out;
        }
    };
    // `FindPackages()` requires administrator rights; an empty user SID asks
    // for packages installed for the current user and works for normal apps.
    let packages = match manager.FindPackagesByUserSecurityId(&HSTRING::new()) {
        Ok(packages) => packages,
        Err(error) => {
            crate::elog!("lumen: packaged app enumeration failed: {error}");
            return out;
        }
    };
    for package in packages {
        if package.IsFramework().unwrap_or(false) || package.IsResourcePackage().unwrap_or(false) {
            continue;
        }
        let package_id = match package.Id() {
            Ok(id) => id,
            Err(_) => continue,
        };
        let package_name = package_id.Name().map(|h| h.to_string()).unwrap_or_default();
        if package_name.trim().is_empty() {
            continue;
        }
        let package_family = package_id
            .FamilyName()
            .map(|h| h.to_string())
            .unwrap_or_default();
        let signature_kind = package.SignatureKind().unwrap_or(PackageSignatureKind::None);
        let is_store = signature_kind == PackageSignatureKind::Store;
        let publisher = package
            .PublisherDisplayName()
            .map(|h| h.to_string())
            .unwrap_or_default();
        let install_location = package
            .InstalledLocation()
            .ok()
            .and_then(|folder| folder.Path().ok())
            .map(|path| path.to_string())
            .unwrap_or_default();
        let package_display = package
            .DisplayName()
            .map(|h| h.to_string())
            .unwrap_or_default();
        let entries = match package.GetAppListEntriesAsync().and_then(|op| op.join()) {
            Ok(entries) => entries,
            Err(_) => continue,
        };
        for entry in entries {
            let Ok(aumid) = entry.AppUserModelId() else {
                continue;
            };
            let aumid = aumid.to_string();
            if aumid.trim().is_empty() {
                continue;
            }
            // The package family name in the AUMID must be present; malformed
            // entries are skipped.
            if !aumid.contains('!') {
                continue;
            }
            let entry_display = entry
                .DisplayInfo()
                .ok()
                .and_then(|info| info.DisplayName().ok())
                .map(|name| name.to_string())
                .unwrap_or_default();
            let display_name = [entry_display, package_display.clone()]
                .into_iter()
                .map(|s| s.trim().to_string())
                .find(|s| !s.is_empty() && !s.starts_with("@{"));
            let Some(display_name) = display_name else {
                continue;
            };
            let _ = &package_family;
            out.push(AppCandidate {
                name: display_name,
                target_path: aumid.clone(),
                shortcut_path: None,
                arguments: String::new(),
                working_dir: None,
                source: if is_store {
                    "Microsoft Store".into()
                } else {
                    "Packaged app".into()
                },
                discovery_source: if is_store {
                    "packaged_store".into()
                } else {
                    "packaged".into()
                },
                publisher: publisher.trim().to_string(),
                install_location: install_location.clone(),
                app_identifier: aumid.clone(),
                launch_kind: "packaged".into(),
                icon_source: format!("shell:AppsFolder\\{aumid}"),
                can_elevate: false,
                package_names: vec![package_name.trim().to_lowercase()],
                app_id_hints: Vec::new(),
                hint_only: false,
                preferred_name: false,
                aliases: Vec::new(),
                priority: PRIORITY_PACKAGED,
            });
        }
    }
    out
}

/// Build a packaged-app candidate from explicit metadata. Exposed for tests
/// and mirrors the values collected from the WinRT APIs above.
#[cfg(test)]
#[allow(clippy::too_many_arguments)]
pub fn packaged_candidate(
    display_name: &str,
    aumid: &str,
    package_name: &str,
    publisher: &str,
    install_location: &str,
    is_store: bool,
) -> AppCandidate {
    AppCandidate {
        name: display_name.trim().to_string(),
        target_path: aumid.trim().to_string(),
        shortcut_path: None,
        arguments: String::new(),
        working_dir: None,
        source: if is_store {
            "Microsoft Store".into()
        } else {
            "Packaged app".into()
        },
        discovery_source: if is_store {
            "packaged_store".into()
        } else {
            "packaged".into()
        },
        publisher: publisher.trim().to_string(),
        install_location: install_location.trim().to_string(),
        app_identifier: aumid.trim().to_string(),
        launch_kind: "packaged".into(),
        icon_source: format!("shell:AppsFolder\\{}", aumid.trim()),
        can_elevate: false,
        package_names: vec![package_name.trim().to_lowercase()],
        app_id_hints: Vec::new(),
        hint_only: false,
        preferred_name: false,
        aliases: Vec::new(),
        priority: PRIORITY_PACKAGED,
    }
}

