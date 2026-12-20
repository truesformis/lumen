//! Small built-in Windows application hints. They fill metadata and canonical
//! English names for packaged Windows apps (localized package names stay as
//! aliases) and provide fallbacks for classic tools found in System32.

use std::path::Path;

use crate::system;

use super::merge::AppCandidate;
use super::PRIORITY_BUILTIN;

struct BuiltinSpec {
    name: &'static str,
    exe_fallback: Option<&'static str>,
    protocol_fallback: Option<&'static str>,
    /// (package name, accepted app-id suffixes; empty = any app id)
    package_hints: &'static [(&'static str, &'static [&'static str])],
    can_elevate: bool,
    aliases: &'static [&'static str],
}

const SPECS: &[BuiltinSpec] = &[
    BuiltinSpec {
        name: "Notepad",
        exe_fallback: Some(r"%SystemRoot%\System32\notepad.exe"),
        protocol_fallback: None,
        package_hints: &[("microsoft.windowsnotepad", &["App"])],
        can_elevate: true,
        aliases: &[],
    },
    BuiltinSpec {
        name: "Calculator",
        exe_fallback: Some(r"%SystemRoot%\System32\calc.exe"),
        protocol_fallback: None,
        package_hints: &[("microsoft.windowscalculator", &["App"])],
        can_elevate: false,
        aliases: &[],
    },
    BuiltinSpec {
        name: "Windows Terminal",
        exe_fallback: Some(r"%LOCALAPPDATA%\Microsoft\WindowsApps\wt.exe"),
        protocol_fallback: None,
        package_hints: &[("microsoft.windowsterminal", &["App"])],
        can_elevate: false,
        aliases: &[],
    },
    BuiltinSpec {
        name: "Settings",
        exe_fallback: None,
        protocol_fallback: Some("ms-settings:"),
        package_hints: &[(
            "windows.immersivecontrolpanel",
            &["microsoft.windows.immersivecontrolpanel"],
        )],
        can_elevate: false,
        aliases: &["Windows Settings"],
    },
    BuiltinSpec {
        name: "Microsoft Store",
        exe_fallback: None,
        protocol_fallback: Some("ms-windows-store:"),
        package_hints: &[("microsoft.windowsstore", &["App"])],
        can_elevate: false,
        aliases: &["Store"],
    },
    BuiltinSpec {
        name: "Photos",
        exe_fallback: None,
        protocol_fallback: Some("ms-photos:"),
        package_hints: &[
            ("microsoft.onedrive.photos", &["OneDrive.App"]),
            ("microsoft.windows.photos", &["App"]),
        ],
        can_elevate: false,
        aliases: &["Photo Viewer"],
    },
    BuiltinSpec {
        name: "Paint",
        exe_fallback: Some(r"%SystemRoot%\System32\mspaint.exe"),
        protocol_fallback: None,
        package_hints: &[("microsoft.paint", &["App"])],
        can_elevate: true,
        aliases: &["MS Paint"],
    },
    BuiltinSpec {
        name: "Snipping Tool",
        exe_fallback: Some(r"%SystemRoot%\System32\SnippingTool.exe"),
        protocol_fallback: None,
        package_hints: &[("microsoft.screensketch", &["App"])],
        can_elevate: false,
        aliases: &["Screen Sketch"],
    },
    BuiltinSpec {
        name: "File Explorer",
        exe_fallback: Some(r"%SystemRoot%\explorer.exe"),
        protocol_fallback: None,
        package_hints: &[],
        can_elevate: false,
        aliases: &["Explorer"],
    },
    BuiltinSpec {
        name: "Command Prompt",
        exe_fallback: Some(r"%SystemRoot%\System32\cmd.exe"),
        protocol_fallback: None,
        package_hints: &[],
        can_elevate: true,
        aliases: &["CMD"],
    },
    BuiltinSpec {
        name: "Windows PowerShell",
        exe_fallback: Some(r"%SystemRoot%\System32\WindowsPowerShell\v1.0\powershell.exe"),
        protocol_fallback: None,
        package_hints: &[],
        can_elevate: true,
        aliases: &["PowerShell"],
    },
    BuiltinSpec {
        name: "Task Manager",
        exe_fallback: Some(r"%SystemRoot%\System32\taskmgr.exe"),
        protocol_fallback: None,
        package_hints: &[],
        can_elevate: false,
        aliases: &["Taskmgr"],
    },
    BuiltinSpec {
        name: "Control Panel",
        exe_fallback: Some(r"%SystemRoot%\System32\control.exe"),
        protocol_fallback: None,
        package_hints: &[],
        can_elevate: false,
        aliases: &[],
    },
    BuiltinSpec {
        name: "Registry Editor",
        exe_fallback: Some(r"%SystemRoot%\System32\regedit.exe"),
        protocol_fallback: None,
        package_hints: &[],
        can_elevate: true,
        aliases: &["Regedit"],
    },
];

pub fn builtin_candidates() -> Vec<AppCandidate> {
    let system_root = std::env::var("SystemRoot").unwrap_or_else(|_| r"C:\Windows".into());
    let shell32 = Path::new(&system_root)
        .join("System32")
        .join("shell32.dll")
        .to_string_lossy()
        .to_string();
    let mut out = Vec::new();
    for spec in SPECS {
        let exe_path = spec
            .exe_fallback
            .map(system::expand_env_vars)
            .filter(|p| Path::new(p).is_file());
        let protocol = spec.protocol_fallback.map(str::to_string);
        let (launch_kind, target, icon_source, can_elevate, hint_only) = if let Some(exe) = exe_path {
            let can_elevate = spec.can_elevate && !exe.to_lowercase().ends_with("\\explorer.exe");
            (
                "executable".to_string(),
                exe.clone(),
                exe,
                can_elevate,
                false,
            )
        } else if let Some(protocol) = protocol {
            (
                "protocol".to_string(),
                protocol,
                shell32.clone(),
                false,
                false,
            )
        } else {
            (
                "executable".to_string(),
                String::new(),
                String::new(),
                false,
                true,
            )
        };
        let package_names: Vec<String> = spec
            .package_hints
            .iter()
            .map(|(pkg, _)| pkg.to_lowercase())
            .collect();
        let app_id_hints: Vec<String> = spec
            .package_hints
            .iter()
            .flat_map(|(_, ids)| ids.iter().map(|id| id.to_lowercase()))
            .collect();
        let install_location = if launch_kind == "executable" && !target.is_empty() {
            Path::new(&target)
                .parent()
                .map(|p| p.to_string_lossy().to_string())
                .unwrap_or_default()
        } else {
            String::new()
        };
        let publisher = if launch_kind == "executable" && !target.is_empty() {
            system::file_company_name(&target)
                .filter(|p| !p.trim().is_empty())
                .unwrap_or_else(|| "Microsoft Corporation".into())
        } else {
            "Microsoft Corporation".into()
        };
        out.push(AppCandidate {
            name: spec.name.into(),
            target_path: target.clone(),
            shortcut_path: None,
            arguments: String::new(),
            working_dir: None,
            source: "Windows".into(),
            discovery_source: "builtin".into(),
            publisher,
            install_location,
            app_identifier: if launch_kind == "protocol" {
                target
            } else {
                String::new()
            },
            launch_kind,
            icon_source,
            can_elevate,
            package_names,
            app_id_hints,
            hint_only,
            preferred_name: true,
            aliases: spec.aliases.iter().map(|s| s.to_string()).collect(),
            priority: PRIORITY_BUILTIN,
        });
    }
    out
}

