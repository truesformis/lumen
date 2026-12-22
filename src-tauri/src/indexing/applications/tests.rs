//! Milestone 5 tests: identity/dedup, shortcuts, registry, packaged apps,
//! aliases/ranking, grouping, icon caching, migrations and launch validation.

use std::collections::HashSet;
use std::ffi::OsStr;
use std::fs;
use std::os::windows::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

use rusqlite::Connection;
use winreg::enums::HKEY_CURRENT_USER;
use winreg::RegKey;
use windows::core::{Interface, GUID, PCWSTR};
use windows::Win32::System::Com::{
    CoCreateInstance, IPersistFile, CLSCTX_INPROC_SERVER,
};
use windows::Win32::UI::Shell::IShellLinkW;

use super::builtin::builtin_candidates;
use super::merge::{merge_candidates, AppCandidate};
use super::packaged::packaged_candidate;
use super::{build_catalog, packaged, registry, shortcuts};
use crate::database::repository::{self, AppRecord};
use crate::database::schema::SCHEMA_VERSION;
use crate::database::Database;
use crate::indexing::{content, file_indexer};
use crate::search::query_parser::parse;
use crate::search::ranking::{self, AppScoreInput};
use crate::search::engine;
use crate::system;

static COUNTER: AtomicUsize = AtomicUsize::new(0);

const CLSID_SHELL_LINK: GUID = GUID::from_u128(0x00021401_0000_0000_c000_000000000046);

fn temp_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "lumen-app-test-{name}-{}-{}",
        std::process::id(),
        COUNTER.fetch_add(1, Ordering::SeqCst)
    ));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

fn temp_db(name: &str) -> (Database, PathBuf) {
    let dir = temp_dir(name);
    let db = Database::open(&dir.join("lumen.db")).unwrap();
    (db, dir)
}

fn wide(text: &str) -> Vec<u16> {
    OsStr::new(text).encode_wide().chain(std::iter::once(0)).collect()
}

fn write_lnk(path: &Path, target: &Path, arguments: &str, working_dir: &Path) {
    let _com = system::ComGuard::mta();
    unsafe {
        let link: IShellLinkW =
            CoCreateInstance(&CLSID_SHELL_LINK, None, CLSCTX_INPROC_SERVER).unwrap();
        let target_w = wide(&target.to_string_lossy());
        link.SetPath(PCWSTR(target_w.as_ptr())).unwrap();
        let args_w = wide(arguments);
        link.SetArguments(PCWSTR(args_w.as_ptr())).unwrap();
        let dir_w = wide(&working_dir.to_string_lossy());
        link.SetWorkingDirectory(PCWSTR(dir_w.as_ptr())).unwrap();
        let persist: IPersistFile = link.cast().unwrap();
        let path_w = wide(&path.to_string_lossy());
        persist.Save(PCWSTR(path_w.as_ptr()), true).unwrap();
    }
}

fn fake_exe(dir: &Path, name: &str) -> PathBuf {
    let path = dir.join(name);
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).unwrap();
    }
    fs::write(&path, b"MZ").unwrap();
    path
}

fn candidate(
    name: &str,
    target: &str,
    arguments: &str,
    launch_kind: &str,
    token: &str,
    priority: u32,
) -> AppCandidate {
    let shortcut_path = (launch_kind == "executable").then(|| target.to_string());
    AppCandidate {
        name: name.into(),
        target_path: target.into(),
        shortcut_path,
        arguments: arguments.into(),
        working_dir: None,
        source: "Test".into(),
        discovery_source: token.into(),
        publisher: String::new(),
        install_location: String::new(),
        app_identifier: if launch_kind == "packaged" {
            target.into()
        } else {
            String::new()
        },
        launch_kind: launch_kind.into(),
        icon_source: target.into(),
        can_elevate: launch_kind == "executable",
        package_names: Vec::new(),
        app_id_hints: Vec::new(),
        hint_only: false,
        preferred_name: false,
        aliases: Vec::new(),
        priority,
    }
}

fn app_record(
    app_key: &str,
    name: &str,
    target: &str,
    publisher: &str,
    source: &str,
    aliases: &[&str],
) -> AppRecord {
    AppRecord {
        app_key: app_key.into(),
        name: name.into(),
        target_path: target.into(),
        shortcut_path: Some(format!(r"C:\Apps\{name}.lnk")),
        arguments: String::new(),
        working_dir: None,
        source: source.into(),
        discovery_source: "test".into(),
        publisher: publisher.into(),
        install_location: String::new(),
        app_identifier: String::new(),
        launch_kind: "executable".into(),
        aliases: aliases.iter().map(|s| s.to_string()).collect(),
        icon_source: format!(r"C:\Apps\{name}.lnk"),
        icon_png: None,
        can_elevate: true,
    }
}

fn titles(db: &Database, query: &str) -> Vec<String> {
    engine::search(db, query).into_iter().map(|r| r.title).collect()
}

#[test]
fn application_identity_and_dedup_keeps_distinct_launch_options() {
    let chrome = r"C:\Program Files\Google\Chrome\chrome.exe";
    let merged = merge_candidates(vec![
        candidate(
            "Google Chrome",
            chrome,
            "--profile-directory=Default",
            "executable",
            "start_menu_user",
            100,
        ),
        candidate(
            "Chrome",
            chrome,
            "--profile-directory=Default",
            "executable",
            "start_menu_all_users",
            95,
        ),
        candidate(
            "Google Chrome (Work)",
            chrome,
            "--profile-directory=\"Work\"",
            "executable",
            "start_menu_user",
            100,
        ),
        candidate("Chrome", chrome, "", "executable", "registry_app_paths", 70),
    ]);
    assert_eq!(merged.len(), 2, "duplicate shortcuts must collapse: {merged:?}");
    let default_profile = merged
        .iter()
        .find(|app| app.arguments.contains("Default"))
        .expect("default profile launch option");
    assert_eq!(default_profile.name, "Google Chrome");
    assert_eq!(default_profile.launch_kind, "executable");
    assert!(default_profile.aliases.iter().any(|a| a == "Chrome"));
    for token in ["start_menu_user", "start_menu_all_users", "registry_app_paths"] {
        assert!(
            default_profile.discovery_source.split(',').any(|t| t == token),
            "missing source token {token}: {}",
            default_profile.discovery_source
        );
    }
    assert!(default_profile.app_key.contains("--profile-directory=default"));
    let work_profile = merged
        .iter()
        .find(|app| app.arguments.contains("Work"))
        .expect("second profile is a genuinely different launch option");
    assert_ne!(default_profile.app_key, work_profile.app_key);
    assert!(work_profile.app_key.contains("--profile-directory=\"work\""));
}

#[test]
fn duplicate_start_menu_shortcuts_are_deduplicated_and_invalid_ones_skipped() {
    let base = temp_dir("lnk-dedup");
    let exe = fake_exe(&base.join("Fake App"), "fake.exe");
    let work_dir = base.join("Fake App");
    let user = base.join("user-programs");
    let common = base.join("common-programs");
    fs::create_dir_all(user.join("Vendor")).unwrap();
    fs::create_dir_all(&common).unwrap();

    write_lnk(&user.join("Vendor").join("Fake App.lnk"), &exe, "--work", &work_dir);
    write_lnk(&common.join("Fake App Copy.lnk"), &exe, "--work", &work_dir);
    write_lnk(&user.join("Fake App Safe Mode.lnk"), &exe, "--safe", &work_dir);
    write_lnk(&user.join("Fake App Help.lnk"), &exe, "", &work_dir);
    fs::write(user.join("Broken.lnk"), b"this is not a shell link").unwrap();
    let missing = base.join("missing-target").join("Gone.exe");
    write_lnk(&user.join("Missing App.lnk"), &missing, "", &work_dir);

    let dirs = vec![
        system::StartMenuDir { path: user.clone(), all_users: false },
        system::StartMenuDir { path: common.clone(), all_users: true },
    ];
    let candidates = shortcuts::discover_start_menu_from(&dirs);
    assert_eq!(candidates.len(), 3, "help, broken and missing shortcuts must be skipped");
    assert!(candidates.iter().all(|c| c.name != "Fake App Help"));

    let mut merged = merge_candidates(candidates);
    merged.sort_by(|a, b| a.arguments.cmp(&b.arguments));
    assert_eq!(merged.len(), 2);
    let work = merged.iter().find(|a| a.arguments == "--work").unwrap();
    let safe = merged.iter().find(|a| a.arguments == "--safe").unwrap();
    assert_eq!(work.name, "Fake App");
    // Compare canonical paths: the shell resolves 8.3 short names (for example
    // RUNNER~1) to their long form, while temp_dir() keeps the short form.
    assert_eq!(
        fs::canonicalize(&work.target_path).unwrap(),
        fs::canonicalize(&exe).unwrap(),
        "resolved target must match the fake executable"
    );
    assert_eq!(
        work.working_dir
            .as_deref()
            .map(|dir| fs::canonicalize(dir).unwrap()),
        Some(fs::canonicalize(&work_dir).unwrap()),
        "resolved working directory must match the fake app folder"
    );
    assert!(work
        .discovery_source
        .split(',')
        .any(|token| token == "start_menu_all_users"));
    assert!(work.aliases.iter().any(|a| a == "Fake App Copy"));
    assert!(work.shortcut_path.as_deref().unwrap().ends_with("Fake App.lnk"));
    assert_eq!(safe.arguments, "--safe");
    assert_ne!(work.app_key, safe.app_key);

    assert!(system::read_shortcut(&user.join("Broken.lnk").to_string_lossy()).is_err());
    assert!(system::read_shortcut(&user.join("Missing App.lnk").to_string_lossy()).is_ok());
    let missing_target = base.join("does-not-exist.exe");
    assert!(system::read_shortcut(&missing_target.to_string_lossy()).is_err());
    let _ = fs::remove_dir_all(base);
}

#[test]
fn registry_discovery_collects_metadata_and_skips_updates_helpers_and_system_components() {
    let base = temp_dir("registry");
    let app_dir = base.join("Fake Suite");
    fs::create_dir_all(&app_dir).unwrap();
    let exe = fake_exe(&app_dir, "FakeApp.exe");
    let sys_exe = fake_exe(&base, "SystemPiece.exe");
    let update_exe = fake_exe(&base, "UpdatePiece.exe");
    let updater_exe = fake_exe(&base, "FakeUpdater.exe");
    let ico = base.join("FakeApp.ico");
    fs::write(&ico, b"ico").unwrap();

    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    let root = format!(
        r"Software\LumenTest-{}-{}",
        std::process::id(),
        COUNTER.fetch_add(1, Ordering::SeqCst)
    );
    let app_paths_sub = format!(r"{root}\App Paths");
    let uninstall_sub = format!(r"{root}\Uninstall");
    {
        let (app_paths, _) = hkcu
            .create_subkey(format!(r"{app_paths_sub}\FakeApp.exe"))
            .unwrap();
        app_paths.set_value("", &exe.to_string_lossy().to_string()).unwrap();

        let (valid, _) = hkcu.create_subkey(format!(r"{uninstall_sub}\FakeApp")).unwrap();
        valid.set_value("DisplayName", &"Fake App").unwrap();
        valid.set_value("Publisher", &"Fake Labs").unwrap();
        valid
            .set_value("DisplayIcon", &format!("\"{}\",0", exe.to_string_lossy()))
            .unwrap();
        valid
            .set_value("InstallLocation", &app_dir.to_string_lossy().to_string())
            .unwrap();

        let (system, _) = hkcu.create_subkey(format!(r"{uninstall_sub}\SystemPiece")).unwrap();
        system.set_value("DisplayName", &"System Piece").unwrap();
        system.set_value("SystemComponent", &1u32).unwrap();
        system
            .set_value("DisplayIcon", &format!("{},0", sys_exe.to_string_lossy()))
            .unwrap();

        let (update, _) = hkcu.create_subkey(format!(r"{uninstall_sub}\UpdatePiece")).unwrap();
        update.set_value("DisplayName", &"Update Piece").unwrap();
        update.set_value("ReleaseType", &"Security Update").unwrap();
        update
            .set_value("DisplayIcon", &format!("{},0", update_exe.to_string_lossy()))
            .unwrap();

        let (helper, _) = hkcu.create_subkey(format!(r"{uninstall_sub}\FakeUpdater")).unwrap();
        helper.set_value("DisplayName", &"Fake Helper").unwrap();
        helper
            .set_value("DisplayIcon", &format!("{},0", updater_exe.to_string_lossy()))
            .unwrap();

        let (icon_only, _) = hkcu.create_subkey(format!(r"{uninstall_sub}\IconOnly")).unwrap();
        icon_only.set_value("DisplayName", &"Icon Only").unwrap();
        icon_only
            .set_value("DisplayIcon", &ico.to_string_lossy().to_string())
            .unwrap();
    }
    let app_paths = registry::discover_app_paths_from(&hkcu, &app_paths_sub);
    let uninstall = registry::discover_uninstall_from(&hkcu, &uninstall_sub);
    let _ = hkcu.delete_subkey_all(&root);

    assert_eq!(app_paths.len(), 1);
    assert_eq!(app_paths[0].name, "Fake App");
    assert_eq!(app_paths[0].target_path, exe.to_string_lossy());
    assert_eq!(uninstall.len(), 1, "system/update/helper/icon-only entries must be skipped");
    assert_eq!(uninstall[0].name, "Fake App");
    assert_eq!(uninstall[0].publisher, "Fake Labs");
    assert_eq!(uninstall[0].install_location, app_dir.to_string_lossy());

    let merged = merge_candidates(vec![app_paths[0].clone(), uninstall[0].clone()]);
    assert_eq!(merged.len(), 1, "App Paths and Uninstall must dedupe by target");
    let app = &merged[0];
    assert_eq!(app.publisher, "Fake Labs");
    assert_eq!(app.install_location, app_dir.to_string_lossy());
    assert_eq!(app.target_path, exe.to_string_lossy());
    assert!(app.discovery_source.contains("registry_app_paths"));
    assert!(app.discovery_source.contains("registry_uninstall"));
    assert_eq!(app.launch_kind, "executable");

    assert!(registry::display_icon_executable(r"C:\Windows\System32\msiexec.exe,0").is_none());
    assert!(registry::display_icon_executable(&format!("{},0", updater_exe.to_string_lossy())).is_none());
    assert!(registry::display_icon_executable(&ico.to_string_lossy()).is_none());
    assert_eq!(
        registry::display_icon_executable(&format!("\"{}\",0", exe.to_string_lossy())),
        Some(exe.to_string_lossy().to_string())
    );
    let _ = fs::remove_dir_all(base);
}

#[test]
fn packaged_application_handling_merges_builtin_names_and_keeps_localized_aliases() {
    let notepad = packaged_candidate(
        "Blocco note",
        "Microsoft.WindowsNotepad_8wekyb3d8bbwe!App",
        "Microsoft.WindowsNotepad",
        "Microsoft Corporation",
        r"C:\Program Files\WindowsApps\Microsoft.WindowsNotepad",
        true,
    );
    assert_eq!(notepad.launch_kind, "packaged");
    assert!(!notepad.can_elevate);
    assert_eq!(notepad.discovery_source, "packaged_store");
    assert_eq!(
        notepad.icon_source,
        r"shell:AppsFolder\Microsoft.WindowsNotepad_8wekyb3d8bbwe!App"
    );

    let settings = packaged_candidate(
        "Impostazioni",
        "windows.immersivecontrolpanel_cw5n1h2txyewy!microsoft.windows.immersivecontrolpanel",
        "windows.immersivecontrolpanel",
        "Microsoft Corporation",
        r"C:\Windows\ImmersiveControlPanel",
        false,
    );
    assert_eq!(settings.discovery_source, "packaged");
    assert_eq!(settings.source, "Packaged app");

    let catalog = build_catalog(
        vec![],
        vec![],
        vec![notepad, settings],
        builtin_candidates(),
    );
    let note = catalog
        .iter()
        .find(|app| app.app_identifier == "Microsoft.WindowsNotepad_8wekyb3d8bbwe!App")
        .expect("packaged Notepad");
    assert_eq!(note.name, "Notepad");
    assert_eq!(note.launch_kind, "packaged");
    assert_eq!(note.source, "Packaged app".replace("Packaged app", "Microsoft Store"));
    assert_eq!(note.app_key, "aumid:microsoft.windowsnotepad_8wekyb3d8bbwe!app");
    assert!(note.aliases.iter().any(|a| a == "Blocco note"));
    assert!(note.discovery_source.split(',').any(|t| t == "builtin"));
    assert!(!note.can_elevate);
    assert_eq!(note.publisher, "Microsoft Corporation");
    assert_eq!(
        note.icon_source,
        r"shell:AppsFolder\Microsoft.WindowsNotepad_8wekyb3d8bbwe!App"
    );

    let set = catalog
        .iter()
        .find(|app| app.app_identifier.starts_with("windows.immersivecontrolpanel"))
        .expect("packaged Settings");
    assert_eq!(set.name, "Settings");
    assert_eq!(set.launch_kind, "packaged");
    assert!(set.aliases.iter().any(|a| a == "Impostazioni"));
    assert!(set.aliases.iter().any(|a| a == "Windows Settings"));
    assert!(
        !catalog
            .iter()
            .any(|app| app.launch_kind == "protocol" && app.target_path == "ms-settings:"),
        "Settings must not be duplicated as a protocol entry"
    );
}

#[test]
fn alias_matching_and_ranking_order() {
    let (db, dir) = temp_db("aliases");
    {
        let mut conn = db.writer();
        let apps = vec![
            app_record("exe:c:\\apps\\chrome.exe|", "Google Chrome", r"C:\Apps\chrome.exe", "Google LLC", "Start Menu", &[]),
            app_record("exe:c:\\apps\\msedge.exe|", "Microsoft Edge", r"C:\Apps\msedge.exe", "Microsoft Corporation", "Start Menu", &[]),
            app_record("exe:c:\\apps\\code.exe|", "Visual Studio Code", r"C:\Apps\Code.exe", "Microsoft Corporation", "Start Menu", &[]),
            app_record("exe:c:\\apps\\unityhub.exe|", "Unity Hub", r"C:\Apps\UnityHub.exe", "Unity Technologies", "Start Menu", &[]),
            app_record("exe:c:\\apps\\discord.exe|", "Discord", r"C:\Apps\Discord.exe", "Discord Inc", "Start Menu", &[]),
            app_record("exe:c:\\apps\\discordcanary.exe|", "Discord Canary", r"C:\Apps\DiscordCanary.exe", "Discord Inc", "Start Menu", &[]),
            app_record("exe:c:\\apps\\fieldnotes.exe|", "Field Notes", r"C:\Apps\FieldNotes.exe", "Contoso Labs", "Installed app", &[]),
            app_record("exe:c:\\apps\\notepad.exe|", "Notepad", r"C:\Apps\notepad.exe", "Microsoft Corporation", "Microsoft Store", &["Blocco note"]),
        ];
        repository::sync_apps(&mut conn, &apps).unwrap();
    }
    assert_eq!(titles(&db, "discord").first().map(String::as_str), Some("Discord"));
    assert_eq!(titles(&db, "vs code").first().map(String::as_str), Some("Visual Studio Code"));
    assert_eq!(titles(&db, "vscode").first().map(String::as_str), Some("Visual Studio Code"));
    assert_eq!(titles(&db, "chrome").first().map(String::as_str), Some("Google Chrome"));
    assert_eq!(titles(&db, "edge").first().map(String::as_str), Some("Microsoft Edge"));
    assert_eq!(titles(&db, "unity").first().map(String::as_str), Some("Unity Hub"));
    assert_eq!(titles(&db, "blocco note").first().map(String::as_str), Some("Notepad"));
    assert_eq!(titles(&db, "contoso").first().map(String::as_str), Some("Field Notes"));
    let apps_only = engine::search(&db, "type:app discord");
    assert!(apps_only.len() >= 1);
    assert!(apps_only.iter().all(|r| r.kind == "application"));
    assert_eq!(apps_only[0].title, "Discord");

    let now = 1_800_000_000;
    let score = |name: &str, aliases: &[String], publisher: &str, query: &str| {
        let parsed = parse(query);
        ranking::score_app(
            &AppScoreInput { name, aliases, publisher, usage_count: 0, last_used: 0 },
            &parsed,
            now,
        )
    };
    let exact = score("Discord", &[], "Discord Inc", "discord").unwrap();
    let prefix = score("Discord Canary", &[], "Discord Inc", "discord").unwrap();
    let word = score("Visual Studio Code", &[], "Microsoft Corporation", "code").unwrap();
    let partial = score("Discord", &[], "Discord Inc", "cord").unwrap();
    let alias = score("Visual Studio Code", &[], "Microsoft Corporation", "vscode").unwrap();
    let publisher = score("Field Notes", &[], "Contoso Labs", "contoso").unwrap();
    assert!(exact > prefix, "{exact} > {prefix}");
    assert!(prefix > partial, "{prefix} > {partial}");
    assert!(word > partial, "{word} > {partial}");
    assert!(partial > alias, "{partial} > {alias}");
    assert!(alias > publisher, "{alias} > {publisher}");
    assert!(score("Notepad", &[], "Microsoft", "notpad").is_some(), "typo fuzzy match");
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn application_file_and_content_grouping() {
    let base = temp_dir("grouping");
    let docs = base.join("docs");
    fs::create_dir_all(&docs).unwrap();
    fs::write(docs.join("Discord notes.txt"), b"ordinary meeting notes").unwrap();
    fs::write(
        docs.join("meeting.txt"),
        b"We joined the Discord call at noon and talked about the release plan.",
    )
    .unwrap();
    let db = Database::open(&base.join("lumen.db")).unwrap();
    let root_id = {
        let conn = db.writer();
        repository::add_root(&conn, &docs.to_string_lossy(), Some("Docs")).unwrap()
    };
    file_indexer::reconcile_root(
        &db,
        root_id,
        &docs,
        &HashSet::new(),
        &AtomicBool::new(false),
    )
    .unwrap();
    let indexed = content::scan_pending(&db, &AtomicBool::new(false), usize::MAX);
    assert_eq!(indexed, 2);
    {
        let mut conn = db.writer();
        let mut discord = app_record(
            "exe:c:\\apps\\discord.exe|",
            "Discord",
            r"C:\Apps\Discord.exe",
            "Discord Inc",
            "Start Menu",
            &[],
        );
        discord.shortcut_path = Some(
            r"C:\Users\me\AppData\Roaming\Microsoft\Windows\Start Menu\Programs\Discord.lnk".into(),
        );
        discord.icon_png = Some(vec![0x89, 0x50, 0x4e, 0x47]);
        repository::sync_apps(&mut conn, &[discord]).unwrap();
    }

    let results = engine::search(&db, "discord");
    let app_index = results
        .iter()
        .position(|r| r.kind == "application")
        .expect("application result");
    let filename_index = results
        .iter()
        .position(|r| r.title == "Discord notes.txt" && r.kind == "file" && r.match_source.is_none())
        .expect("filename result");
    let content_index = results
        .iter()
        .position(|r| r.title == "meeting.txt" && r.match_source.as_deref() == Some("content"))
        .expect("content result");
    assert!(app_index < filename_index, "application must come before files");
    assert!(filename_index < content_index, "filename must come before content");

    let app = &results[app_index];
    assert_eq!(app.title, "Discord");
    assert_eq!(app.meta, "App");
    assert_eq!(app.subtitle, "Discord Inc · Start Menu");
    assert!(app.app_icon.as_deref().unwrap().starts_with("data:image/png;base64,"));
    assert!(app.path.as_deref().unwrap().ends_with("Discord.lnk"));
    let content_hit = &results[content_index];
    assert!(content_hit
        .excerpt
        .as_deref()
        .unwrap_or("")
        .to_lowercase()
        .contains("discord"));

    let apps_only = engine::search(&db, "discord type:app");
    assert_eq!(apps_only.len(), 1);
    assert_eq!(apps_only[0].kind, "application");
    let _ = fs::remove_dir_all(base);
}

#[test]
fn discovery_updates_removals_preserve_ids_and_cache_icons() {
    let (db, dir) = temp_db("updates");
    let a = app_record("exe:c:\\apps\\a.exe|", "Alpha", r"C:\Apps\a.exe", "Vendor A", "Start Menu", &[]);
    let b = app_record("exe:c:\\apps\\b.exe|", "Beta", r"C:\Apps\b.exe", "Vendor B", "Start Menu", &[]);
    let first_id;
    {
        let mut conn = db.writer();
        let report = repository::sync_apps(&mut conn, &[a.clone(), b.clone()]).unwrap();
        assert_eq!((report.inserted, report.updated, report.removed), (2, 0, 0));
        assert_eq!(report.icons_pending, 2);
        let rows = repository::load_apps(&conn);
        first_id = rows.iter().find(|r| r.name == "Alpha").unwrap().id;
        assert!(repository::pending_icon_apps(&conn).iter().any(|r| r.id == first_id));
        repository::save_app_icons(&mut conn, &[(first_id, Some(vec![1, 2, 3]))], 500).unwrap();
        let cached = repository::app_by_id(&conn, first_id).unwrap();
        assert_eq!(cached.icon_png.as_deref(), Some(&[1u8, 2, 3][..]));
        assert_eq!(cached.icon_checked_at, 500);
        conn.execute("UPDATE apps SET last_discovered_at = 1", []).unwrap();
    }
    {
        let mut conn = db.writer();
        // Unchanged catalog: no metadata update, only discovery timestamp.
        let report = repository::sync_apps(&mut conn, &[a.clone(), b.clone()]).unwrap();
        assert_eq!((report.inserted, report.updated, report.removed), (0, 0, 0));
        assert_eq!(report.icons_pending, 1, "only Beta still waits for its icon");
        let cached = repository::app_by_id(&conn, first_id).unwrap();
        assert_eq!(cached.icon_png.as_deref(), Some(&[1u8, 2, 3][..]));
        assert!(cached.last_discovered_at > 1);
    }

    let mut a_changed = a.clone();
    a_changed.name = "Alpha Pro".into();
    a_changed.publisher = "Vendor A2".into();
    let c = app_record("exe:c:\\apps\\c.exe|", "Gamma", r"C:\Apps\c.exe", "Vendor C", "Start Menu", &[]);
    {
        let mut conn = db.writer();
        let report = repository::sync_apps(&mut conn, &[a_changed.clone()]).unwrap();
        assert_eq!((report.inserted, report.updated, report.removed), (0, 1, 1));
        let rows = repository::load_apps(&conn);
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].id, first_id, "id must be stable across updates");
        assert_eq!(rows[0].name, "Alpha Pro");
        assert_eq!(rows[0].publisher, "Vendor A2");
        assert_eq!(rows[0].icon_png.as_deref(), Some(&[1u8, 2, 3][..]), "icon cache preserved");
        assert!(!rows.iter().any(|r| r.name == "Beta"), "removed app must be deleted");
    }

    // Icon source change invalidates the cached icon; new app is inserted.
    let mut a_new_icon = a_changed.clone();
    a_new_icon.icon_source = r"C:\NewLocation\Alpha.exe".into();
    {
        let mut conn = db.writer();
        let report = repository::sync_apps(&mut conn, &[a_new_icon, c.clone()]).unwrap();
        assert_eq!((report.inserted, report.removed), (1, 0));
        assert_eq!(report.icons_pending, 2);
        let rows = repository::load_apps(&conn);
        let alpha = rows.iter().find(|r| r.id == first_id).unwrap();
        assert!(alpha.icon_png.is_none());
        assert_eq!(alpha.icon_checked_at, 0);
        assert_eq!(alpha.icon_source, r"C:\NewLocation\Alpha.exe");
        assert!(rows.iter().any(|r| r.name == "Gamma"));
    }
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn migration_from_version_three_adds_app_metadata_and_preserves_rows() {
    let dir = temp_dir("migrate-v3");
    let path = dir.join("lumen.db");
    {
        let conn = Connection::open(&path).unwrap();
        conn.execute_batch(
            "CREATE TABLE meta (key TEXT PRIMARY KEY, value TEXT NOT NULL);
             CREATE TABLE apps (
                 id INTEGER PRIMARY KEY AUTOINCREMENT,
                 app_key TEXT NOT NULL UNIQUE,
                 name TEXT NOT NULL,
                 name_lower TEXT NOT NULL,
                 target_path TEXT NOT NULL,
                 shortcut_path TEXT,
                 arguments TEXT NOT NULL DEFAULT '',
                 working_dir TEXT,
                 source TEXT NOT NULL,
                 icon_png BLOB,
                 can_elevate INTEGER NOT NULL DEFAULT 0,
                 updated_at INTEGER NOT NULL
             );
             INSERT INTO meta(key, value) VALUES ('schema_version', '3');
             INSERT INTO apps(app_key, name, name_lower, target_path, shortcut_path, arguments,
                              working_dir, source, icon_png, can_elevate, updated_at)
             VALUES ('exe:c:\\apps\\old.exe|', 'Old App', 'old app', 'C:\\Apps\\old.exe',
                     'C:\\ProgramData\\Microsoft\\Windows\\Start Menu\\Programs\\Old App.lnk',
                     '', NULL, 'Start Menu', X'89504E47', 1, 1234);",
        )
        .unwrap();
    }
    let db = Database::open(&path).unwrap();
    let old_id;
    {
        let conn = db.reader();
        let version: String = conn
            .query_row("SELECT value FROM meta WHERE key = 'schema_version'", [], |r| r.get(0))
            .unwrap();
        assert_eq!(version, SCHEMA_VERSION.to_string());
        let rows = repository::load_apps(&conn);
        let old = rows.iter().find(|r| r.name == "Old App").expect("existing app kept");
        old_id = old.id;
        assert_eq!(old.discovery_source, "start_menu");
        assert_eq!(old.launch_kind, "shortcut");
        assert_eq!(old.app_identifier, "exe:c:\\apps\\old.exe|");
        assert_eq!(
            old.icon_source,
            r"C:\ProgramData\Microsoft\Windows\Start Menu\Programs\Old App.lnk"
        );
        assert_eq!(old.icon_checked_at, 1234);
        assert_eq!(old.last_discovered_at, 1234);
        assert_eq!(old.icon_png.as_deref(), Some(&[0x89u8, 0x50, 0x4e, 0x47][..]));
        assert!(old.can_elevate);
        assert!(old.aliases.is_empty());
    }
    // A refreshed catalog with the same identity updates the old row in place.
    let refreshed = AppRecord {
        app_key: "exe:c:\\apps\\old.exe|".into(),
        name: "Old App Updated".into(),
        target_path: r"C:\Apps\old.exe".into(),
        shortcut_path: Some(
            r"C:\ProgramData\Microsoft\Windows\Start Menu\Programs\Old App.lnk".into(),
        ),
        arguments: String::new(),
        working_dir: None,
        source: "Start Menu".into(),
        discovery_source: "start_menu_all_users".into(),
        publisher: "Vendor".into(),
        install_location: r"C:\Apps".into(),
        app_identifier: String::new(),
        launch_kind: "executable".into(),
        aliases: vec!["Legacy Name".into()],
        icon_source: r"C:\ProgramData\Microsoft\Windows\Start Menu\Programs\Old App.lnk".into(),
        icon_png: None,
        can_elevate: true,
    };
    {
        let mut conn = db.writer();
        let report = repository::sync_apps(&mut conn, &[refreshed]).unwrap();
        assert_eq!(report.inserted, 0);
        let row = repository::app_by_id(&conn, old_id).unwrap();
        assert_eq!(row.name, "Old App Updated");
        assert_eq!(row.launch_kind, "executable");
        assert_eq!(row.publisher, "Vendor");
        assert_eq!(row.aliases, vec!["Legacy Name".to_string()]);
        assert_eq!(row.icon_png.as_deref(), Some(&[0x89u8, 0x50, 0x4e, 0x47][..]));
    }
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn launch_argument_handling_and_validation() {
    let base = temp_dir("launch");
    let exe = fake_exe(&base.join("My App"), "My App.exe");
    let exe_text = exe.to_string_lossy().to_string();
    let cmd = system::build_executable_command_line(
        &exe_text,
        r#"--profile "Ada Lovelace" --safe"#,
    )
    .unwrap();
    assert_eq!(cmd, format!("\"{exe_text}\" --profile \"Ada Lovelace\" --safe"));
    assert_eq!(
        system::build_executable_command_line(&exe_text, "  ").unwrap(),
        format!("\"{exe_text}\"")
    );
    assert!(system::build_executable_command_line("C:\\bad\"path\\app.exe", "").is_err());
    assert!(system::build_executable_command_line(&exe_text, "a\0b").is_err());

    assert!(system::validate_executable_target(&exe_text).is_ok());
    let script = base.join("run.bat");
    fs::write(&script, b"@echo off").unwrap();
    let bat_error = system::validate_executable_target(&script.to_string_lossy()).unwrap_err();
    assert!(bat_error.contains("executable"), "{bat_error}");
    let missing = base.join("missing.exe");
    let missing_error = system::validate_executable_target(&missing.to_string_lossy()).unwrap_err();
    assert!(missing_error.contains("could not be found"), "{missing_error}");
    assert!(system::validate_executable_target(&base.to_string_lossy()).is_err());

    assert!(system::validate_packaged_target("Microsoft.WindowsCalculator_8wekyb3d8bbwe!App").is_ok());
    assert!(system::validate_packaged_target("Microsoft.WindowsCalculator").is_err());
    assert!(system::validate_packaged_target("foo!").is_err());
    assert!(system::validate_packaged_target("!App").is_err());
    assert!(system::validate_packaged_target("foo bar!App").is_err());
    assert!(system::validate_packaged_target("").is_err());

    assert!(system::validate_protocol_target("ms-settings:").is_ok());
    assert!(system::validate_protocol_target("ms-windows-store:").is_ok());
    for bad in [
        "http://example.com",
        "file:///C:/Windows/System32/calc.exe",
        "cmd:/c calc",
        "ms-settings: foo",
        "ms-settings:/path",
        "",
    ] {
        assert!(system::validate_protocol_target(bad).is_err(), "must reject {bad:?}");
    }

    let launcher_error = system::launch_application(
        "executable",
        &missing.to_string_lossy(),
        "",
        None,
        false,
    )
    .unwrap_err();
    assert!(launcher_error.contains("could not be found"), "{launcher_error}");
    assert!(system::launch_application("script", &exe_text, "", None, false).is_err());
    assert!(
        system::launch_application("packaged", "Microsoft.WindowsCalculator_8wekyb3d8bbwe!App", "", None, true)
            .unwrap_err()
            .contains("elevated")
    );
    assert!(system::launch_application("protocol", "ms-settings:", "", None, true).is_err());

    let expanded = system::expand_env_vars(r"%SystemRoot%\System32");
    assert!(!expanded.contains('%'), "environment reference should expand: {expanded}");
    assert_eq!(
        system::expand_env_vars(r"%LUMEN_UNKNOWN_VARIABLE_XYZ%\x"),
        r"%LUMEN_UNKNOWN_VARIABLE_XYZ%\x"
    );
    let _ = fs::remove_dir_all(base);
}

#[test]
fn shipped_packaged_discovery_enumerates_current_user_apps() {
    // Sanity check for the real Windows package API (no fixed app count; the
    // machine always has a few system UWP apps when the API is available).
    let apps = packaged::discover_packaged();
    for app in &apps {
        assert_eq!(app.launch_kind, "packaged");
        assert!(app.app_identifier.contains('!'));
        assert_eq!(app.icon_source, format!("shell:AppsFolder\\{}", app.target_path));
        assert!(!app.can_elevate);
    }
}
