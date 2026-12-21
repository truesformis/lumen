//! Backend integration tests for the SQLite search engine and indexing logic.

use super::engine;
use crate::database::repository::{self, AppRecord, FileRecord};
use crate::database::Database;
use rusqlite::params;
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

static COUNTER: AtomicUsize = AtomicUsize::new(0);

fn temp_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "lumen-test-{}-{}-{}",
        name,
        std::process::id(),
        COUNTER.fetch_add(1, Ordering::SeqCst)
    ));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn temp_db(name: &str) -> (Database, PathBuf) {
    let dir = temp_dir(name);
    let db = Database::open(&dir.join("lumen.db")).unwrap();
    (db, dir)
}

fn file_record(root_id: i64, path: &str, size: i64, modified: i64) -> FileRecord {
    let p = Path::new(path);
    let name = p.file_name().unwrap().to_string_lossy().to_string();
    let dir = p.parent().unwrap().to_string_lossy().to_string();
    let ext = p
        .extension()
        .map(|e| e.to_string_lossy().to_lowercase())
        .unwrap_or_default();
    let category = crate::search::query_parser::file_category(&ext).to_string();
    FileRecord {
        root_id,
        path: path.to_string(),
        name,
        dir,
        ext,
        kind: "file".into(),
        category,
        modified,
        size,
        created: modified,
        hidden: false,
    }
}

fn app_record(name: &str, target: &str) -> AppRecord {
    AppRecord {
        app_key: format!("test:{}", target.to_lowercase()),
        name: name.into(),
        target_path: target.into(),
        shortcut_path: None,
        arguments: String::new(),
        working_dir: None,
        source: "Test".into(),
        discovery_source: "test".into(),
        publisher: String::new(),
        install_location: String::new(),
        app_identifier: String::new(),
        launch_kind: "executable".into(),
        aliases: Vec::new(),
        icon_source: target.into(),
        icon_png: None,
        can_elevate: true,
    }
}

fn titles(db: &Database, query: &str) -> Vec<String> {
    engine::search(db, query).into_iter().map(|r| r.title).collect()
}

fn seed_catalog(db: &Database) {
    let mut conn = db.writer();
    let apps = vec![
        app_record("Google Chrome", r"C:\Apps\chrome.exe"),
        app_record("Calculator", r"C:\Apps\calc.exe"),
        app_record("Visual Studio Code", r"C:\Apps\Code.exe"),
        app_record("Notepad", r"C:\Apps\notepad.exe"),
        app_record("Notes Alpha", r"C:\Apps\notes-alpha.exe"),
        app_record("Notes Beta", r"C:\Apps\notes-beta.exe"),
    ];
    repository::sync_apps(&mut conn, &apps).unwrap();

    conn.execute(
        "INSERT INTO roots(path, label, is_default, added_at) VALUES (?1, 'Downloads', 1, 0)",
        params![r"C:\Users\test\Downloads"],
    )
    .unwrap();
    let downloads_id = conn.last_insert_rowid();

    let files = vec![
        file_record(0, r"C:\Users\test\Documents\School\Biology Notes.pdf", 240_000, 1_700_000_500),
        file_record(0, r"C:\Users\test\Documents\School\Biology\Lab Photo.png", 90_000, 1_700_000_400),
        file_record(0, r"C:\Users\test\Pictures\Trips\Island Sunset.jpg", 420_000, 1_700_000_300),
        file_record(0, r"C:\Users\test\Documents\Holidays.md", 1_200, 1_700_000_200),
        file_record(0, r"C:\Users\test\Videos\Vacation.mp4", 900_000, 1_700_000_100),
        file_record(
            downloads_id,
            r"C:\Users\test\Downloads\Uni\University Report.docx",
            48_000,
            1_700_000_250,
        ),
        file_record(0, r"C:\Users\test\Documents\chrome-notes.txt", 800, 1_700_000_050),
    ];
    for rec in &files {
        repository::upsert_file(&conn, rec).unwrap();
    }
    drop(conn);
}

#[test]
fn app_search_exact_prefix_partial_and_fuzzy() {
    let (db, dir) = temp_db("apps");
    seed_catalog(&db);
    assert_eq!(titles(&db, "chrome").first().map(String::as_str), Some("Google Chrome"));
    assert_eq!(titles(&db, "calcul").first().map(String::as_str), Some("Calculator"));
    assert_eq!(titles(&db, "visual").first().map(String::as_str), Some("Visual Studio Code"));
    assert_eq!(titles(&db, "notpad").first().map(String::as_str), Some("Notepad"));
    // An app whose name matches beats a random document containing the word.
    let chrome = titles(&db, "chrome");
    assert_eq!(chrome.first().map(String::as_str), Some("Google Chrome"));
    assert!(chrome.contains(&"chrome-notes.txt".to_string()));
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn typo_search_does_not_fill_with_unrelated_subsequence_files() {
    let (db, dir) = temp_db("typo-noise");
    seed_catalog(&db);
    {
        let conn = db.writer();
        let rec = file_record(
            0,
            r"C:\Users\test\Documents\UnityInternalAPIEngineBridge.ObjectDispatcher.Runtime.dll",
            8_000,
            1_700_000_010,
        );
        repository::upsert_file(&conn, &rec).unwrap();
    }
    let results = titles(&db, "notpad");
    assert_eq!(results.first().map(String::as_str), Some("Notepad"));
    assert!(!results.iter().any(|t| t.contains("UnityInternal")));
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn file_type_and_advanced_filters() {
    let (db, dir) = temp_db("filters");
    seed_catalog(&db);

    let pdf = titles(&db, "pdf biology");
    assert_eq!(pdf.first().map(String::as_str), Some("Biology Notes.pdf"));
    assert!(pdf.iter().all(|t| t.ends_with(".pdf")));

    let image = titles(&db, "type:image island");
    assert_eq!(image.first().map(String::as_str), Some("Island Sunset.jpg"));

    let video = titles(&db, "mp4 vacation");
    assert_eq!(video.first().map(String::as_str), Some("Vacation.mp4"));
    assert_eq!(titles(&db, "type:video").first().map(String::as_str), Some("Vacation.mp4"));

    let docx = titles(&db, "ext:docx university");
    assert_eq!(docx.first().map(String::as_str), Some("University Report.docx"));
    assert_eq!(titles(&db, "docx university").first().map(String::as_str), Some("University Report.docx"));

    let downloads = titles(&db, "folder:downloads");
    assert!(downloads.contains(&"University Report.docx".to_string()));
    assert!(downloads.iter().all(|t| t == "University Report.docx"));

    let typed_pdf = titles(&db, "type:pdf");
    assert_eq!(typed_pdf, vec!["Biology Notes.pdf".to_string()]);

    // Folder entries are searchable as folders.
    let found = engine::search(&db, "biology");
    assert!(found.iter().any(|r| r.title == "Biology Notes.pdf"));
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn usage_ranking_and_recent_queries() {
    let (db, dir) = temp_db("usage");
    seed_catalog(&db);
    {
        let conn = db.writer();
        // Notes Beta is used often and recently: it should beat Notes Alpha.
        repository::record_usage(&conn, "app:test:c:\\apps\\notes-beta.exe", "application", "Notes Beta", r"C:\Apps\notes-beta.exe").unwrap();
        conn.execute(
            "UPDATE usage SET count = 8, last_used = 1_800_000_000 WHERE item_key = ?1",
            params!["app:test:c:\\apps\\notes-beta.exe"],
        )
        .unwrap();
        repository::record_usage(&conn, "app:test:c:\\apps\\notes-alpha.exe", "application", "Notes Alpha", r"C:\Apps\notes-alpha.exe").unwrap();
        conn.execute(
            "UPDATE usage SET count = 1, last_used = 1_700_000_000 WHERE item_key = ?1",
            params!["app:test:c:\\apps\\notes-alpha.exe"],
        )
        .unwrap();
        let key_beta = "app:test:c:\\apps\\notes-beta.exe";
        assert!(repository::usage_contains(&conn, key_beta));
    }
    let notes = titles(&db, "notes");
    let beta = notes.iter().position(|t| t == "Notes Beta").unwrap();
    let alpha = notes.iter().position(|t| t == "Notes Alpha").unwrap();
    assert!(beta < alpha, "usage should lift Notes Beta above Notes Alpha: {notes:?}");

    // Recently opened apps come from the usage table (kind "application").
    let recent_apps = titles(&db, "recent:apps");
    assert_eq!(recent_apps.first().map(String::as_str), Some("Notes Beta"));

    {
        let conn = db.writer();
        let old = r"C:\Users\test\Documents\Holidays.md";
        let recent = r"C:\Users\test\Documents\School\Biology Notes.pdf";
        conn.execute(
            "INSERT OR REPLACE INTO usage(item_key, kind, label, target, count, last_used) VALUES (?1,'file','Holidays.md',?2,1,100)",
            params![format!("file:{}", old.to_lowercase()), old],
        )
        .unwrap();
        conn.execute(
            "INSERT OR REPLACE INTO usage(item_key, kind, label, target, count, last_used) VALUES (?1,'file','Biology Notes.pdf',?2,1,500)",
            params![format!("file:{}", recent.to_lowercase()), recent],
        )
        .unwrap();
        // Opened folders use kind "folder" and count as recently opened items.
        let mut folder = file_record(0, r"C:\Users\test\Documents\School", 0, 1_700_000_450);
        folder.kind = "folder".into();
        folder.ext.clear();
        folder.category = "folder".into();
        repository::upsert_file(&conn, &folder).unwrap();
        conn.execute(
            "INSERT OR REPLACE INTO usage(item_key, kind, label, target, count, last_used) VALUES (?1,'folder','School',?2,1,300)",
            params![format!("file:{}", r"C:\Users\test\Documents\School".to_lowercase()), r"C:\Users\test\Documents\School"],
        )
        .unwrap();
    }
    let recent_files = titles(&db, "recent:files");
    assert_eq!(recent_files.first().map(String::as_str), Some("Biology Notes.pdf"));
    assert!(recent_files.contains(&"School".to_string()));
    let modified = titles(&db, "recent:modified");
    assert_eq!(modified.first().map(String::as_str), Some("Biology Notes.pdf"));

    {
        let conn = db.writer();
        repository::clear_usage(&conn).unwrap();
        assert_eq!(repository::usage_map(&conn).len(), 0);
    }
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn reconcile_detects_rename_and_delete_and_keeps_usage() {
    let (db, dir) = temp_db("reconcile");
    let root_id = {
        let conn = db.writer();
        conn.execute(
            "INSERT INTO roots(path, label, is_default, added_at) VALUES (?1, 'Test', 0, 0)",
            params![r"C:\Docs"],
        )
        .unwrap();
        let id = conn.last_insert_rowid();
        conn.execute("INSERT INTO root_state(root_id, status) VALUES (?1, 'pending')", params![id]).unwrap();
        repository::record_usage(
            &conn,
            &format!("file:{}", r"C:\Docs\Old Name.pdf".to_lowercase()),
            "file",
            "Old Name.pdf",
            r"C:\Docs\Old Name.pdf",
        )
        .unwrap();
        id
    };
    let old = file_record(root_id, r"C:\Docs\Old Name.pdf", 1000, 12_345);
    let new = file_record(root_id, r"C:\Docs\New Name.pdf", 1000, 12_345);
    {
        let mut conn = db.writer();
        let (changed, deleted, renamed, total) = repository::apply_root_diff(&mut conn, root_id, &[old]).unwrap();
        assert_eq!((changed, deleted, renamed, total), (1, 0, 0, 1));
        let (changed, deleted, renamed, total) = repository::apply_root_diff(&mut conn, root_id, &[new]).unwrap();
        assert_eq!((changed, deleted, renamed, total), (0, 0, 1, 1));
        // The renamed path keeps its usage entry.
        assert!(repository::usage_contains(
            &conn,
            &format!("file:{}", r"C:\Docs\New Name.pdf".to_lowercase())
        ));
        let count: i64 = conn.query_row("SELECT COUNT(*) FROM files", [], |r| r.get(0)).unwrap();
        assert_eq!(count, 1);
        // Next reconcile with an empty folder detects the deletion.
        let (changed, deleted, _renamed, total) = repository::apply_root_diff(&mut conn, root_id, &[]).unwrap();
        assert_eq!((changed, deleted, total), (0, 1, 0));
    }
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn scanner_skips_excluded_directories_and_respects_cancel() {
    let base = temp_dir("scanner");
    std::fs::create_dir_all(base.join("nested").join("deeper")).unwrap();
    std::fs::create_dir_all(base.join("node_modules").join("pkg")).unwrap();
    std::fs::write(base.join("notes.txt"), b"hello").unwrap();
    std::fs::write(base.join("nested").join("deeper").join("Biology Notes.pdf"), b"pdf").unwrap();
    std::fs::write(base.join("node_modules").join("pkg").join("index.js"), b"x").unwrap();

    let exclusions: HashSet<String> = ["node_modules".to_string()].into_iter().collect();
    let cancel = AtomicBool::new(false);
    let (records, cancelled) =
        crate::indexing::scanner::scan_root(&base, 1, &exclusions, &cancel);
    assert!(!cancelled);
    let names: Vec<String> = records.iter().map(|r| r.name.clone()).collect();
    assert!(names.contains(&"notes.txt".to_string()));
    assert!(names.contains(&"Biology Notes.pdf".to_string()));
    assert!(names.contains(&"deeper".to_string()));
    assert!(!names.contains(&"node_modules".to_string()));
    assert!(!names.contains(&"index.js".to_string()));

    cancel.store(true, Ordering::SeqCst);
    let (records, cancelled) =
        crate::indexing::scanner::scan_root(&base, 1, &exclusions, &cancel);
    assert!(cancelled);
    assert!(records.len() < 4);
    let _ = std::fs::remove_dir_all(base);
}


#[test]
fn natural_language_and_structured_filters_end_to_end() {
    use super::dates;
    let (db, dir) = temp_db("smart-search");
    seed_catalog(&db);
    let now = repository::now_secs();
    let (_, y_end) = dates::yesterday_bounds(now);
    let (lw_start, lw_end) = dates::last_week_bounds(now);
    let last_week_mid = (lw_start + lw_end) / 2;
    let mib = 1024 * 1024;
    let mut records = vec![
        file_record(0, r"C:\Users\test\Downloads\Recent Budget.pdf", 12 * mib, y_end - 60),
        file_record(0, r"C:\Users\test\Pictures\Huge Photo.jpg", 12 * mib, now - 3_600),
        file_record(0, r"C:\Users\test\Pictures\Small Photo.jpg", 1 * mib, now - 3_600),
        file_record(0, r"C:\Users\test\Downloads\Tax Sheet.xlsx", 2 * mib, now - 7_200),
        file_record(0, r"C:\Users\test\Videos\Old Clip.mp4", 3 * mib, dates::date_bounds(2025, 3, 1).0 + 3_600),
    ];
    records[3].created = last_week_mid;
    let mut hidden = file_record(0, r"C:\Users\test\Documents\Secret Notes.txt", 1_000, now - 3_600);
    hidden.hidden = true;
    records.push(hidden);
    let mut permit = file_record(0, r"C:\Users\test\Documents\New Permit.pdf", 400_000, dates::date_bounds(2026, 2, 1).0 + 3_600);
    permit.created = dates::date_bounds(2025, 6, 15).0 + 3_600;
    records.push(permit);
    let downloads_id: i64 = {
        let conn = db.writer();
        conn.query_row("SELECT id FROM roots WHERE label = 'Downloads'", [], |r| r.get(0)).unwrap()
    };
    {
        let conn = db.writer();
        for rec in &mut records {
            if rec.path.contains(r"\Downloads\") {
                rec.root_id = downloads_id;
            }
            repository::upsert_file(&conn, rec).unwrap();
        }
    }
    let titles_of = |q: &str| -> Vec<String> {
        engine::search(&db, q).into_iter().map(|r| r.title).collect()
    };
    let results_of = |q: &str| engine::search(&db, q);

    let nl_pdf = titles_of("PDFs modified yesterday");
    assert!(nl_pdf.contains(&"Recent Budget.pdf".to_string()), "{nl_pdf:?}");
    assert!(!nl_pdf.contains(&"New Permit.pdf".to_string()));
    assert!(nl_pdf.iter().all(|t| t.ends_with(".pdf")));

    let nl_img = titles_of("Immagini più grandi di 10 MB");
    assert!(nl_img.contains(&"Huge Photo.jpg".to_string()), "{nl_img:?}");
    assert!(!nl_img.contains(&"Small Photo.jpg".to_string()));

    let nl_excel = titles_of("Excel files in Downloads");
    assert!(nl_excel.contains(&"Tax Sheet.xlsx".to_string()), "{nl_excel:?}");
    assert!(!nl_excel.iter().any(|t| t.ends_with(".docx")));

    let nl_video = titles_of("Videos from 2025");
    assert!(nl_video.contains(&"Old Clip.mp4".to_string()), "{nl_video:?}");
    assert!(!nl_video.contains(&"Vacation.mp4".to_string()));

    let nl_created = titles_of("Documenti creati la settimana scorsa");
    assert!(nl_created.contains(&"Tax Sheet.xlsx".to_string()), "{nl_created:?}");
    assert!(!nl_created.contains(&"Recent Budget.pdf".to_string()));

    let nl_recent = titles_of("Files modified in the last 7 days");
    assert!(nl_recent.contains(&"Huge Photo.jpg".to_string()), "{nl_recent:?}");
    assert!(!nl_recent.contains(&"Old Clip.mp4".to_string()));

    let after = titles_of("PDF modified after 2026-01-01");
    assert!(after.contains(&"New Permit.pdf".to_string()), "{after:?}");
    assert!(!after.contains(&"Biology Notes.pdf".to_string()));

    let created_day = titles_of("created:2025-06-15");
    assert!(created_day.contains(&"New Permit.pdf".to_string()), "{created_day:?}");

    let between = titles_of("size:2mb..5mb");
    assert!(between.contains(&"Tax Sheet.xlsx".to_string()), "{between:?}");
    assert!(!between.contains(&"Huge Photo.jpg".to_string()));

    let hidden_only = titles_of("hidden:true");
    assert_eq!(hidden_only, vec!["Secret Notes.txt".to_string()]);

    let named = titles_of("name:budget");
    assert_eq!(named, vec!["Recent Budget.pdf".to_string()]);

    let sorted = results_of("size:>100kb sort:size");
    let sizes: Vec<i64> = sorted.iter().filter_map(|r| r.size).collect();
    assert!(sizes.windows(2).all(|w| w[0] >= w[1]), "{sizes:?}");

    let pdf_result = results_of("Recent Budget")
        .into_iter()
        .find(|r| r.title == "Recent Budget.pdf")
        .expect("exact pdf result");
    assert_eq!(pdf_result.match_reason.as_deref(), Some("exact"));
    assert_eq!(pdf_result.modified, Some(y_end - 60));
    assert!(pdf_result.size.is_some());

    let filter_result = results_of("PDF modified after 2026-01-01")
        .into_iter()
        .find(|r| r.title == "New Permit.pdf")
        .expect("filter match");
    assert_eq!(filter_result.match_reason.as_deref(), Some("filter"));
    let _ = std::fs::remove_dir_all(dir);
}
