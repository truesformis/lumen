//! Milestone 6 tests: path validation, root protection, rename collisions,
//! Unicode, clipboard copy/cut/paste, deletion confirmations, directory
//! operations, shortcuts, ZIP archives, application availability and index
//! synchronization.

use std::fs;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

use super::*;
use crate::commands::applications::{action_info_for_id, AppActionInfo};
use crate::database::repository::{self, AppRecord, FileRecord};
use crate::database::Database;
use crate::indexing::file_indexer;
use crate::system;

static COUNTER: AtomicUsize = AtomicUsize::new(0);

fn temp_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "lumen-fileops-{name}-{}-{}",
        std::process::id(),
        COUNTER.fetch_add(1, Ordering::SeqCst)
    ));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

fn write_file(path: &Path, content: &str) {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).unwrap();
    }
    fs::write(path, content).unwrap();
}

fn root_path(db: &Database) -> PathBuf {
    let conn = db.reader();
    PathBuf::from(repository::list_roots(&conn)[0].path.clone())
}

fn root_id(db: &Database) -> i64 {
    let conn = db.reader();
    repository::list_roots(&conn)[0].id
}

fn reindex(db: &Database, root: &Path) {
    let exclusions = file_indexer::load_exclusions(db);
    let cancel = AtomicBool::new(false);
    let id = root_id(db);
    file_indexer::reconcile_root(db, id, root, &exclusions, &cancel).unwrap();
}

fn setup(name: &str) -> (Database, PathBuf, PathBuf) {
    let base = temp_dir(name);
    let root = base.join("root");
    fs::create_dir_all(&root).unwrap();
    let db = Database::open(&base.join("lumen.db")).unwrap();
    {
        let conn = db.writer();
        repository::add_root(&conn, &root.to_string_lossy(), Some("Test")).unwrap();
    }
    let stored_root = root_path(&db);
    reindex(&db, &stored_root);
    (db, base, stored_root)
}

fn index_path(db: &Database, path: &Path) {
    let stored_root = root_path(db);
    reindex(db, &stored_root);
    let _ = path;
}

fn db_has_path(db: &Database, path: &Path) -> bool {
    let text = strip_verbatim(&path.to_string_lossy());
    let conn = db.reader();
    conn.query_row(
        "SELECT COUNT(*) FROM files WHERE path = ?1",
        [text],
        |row| row.get::<_, i64>(0),
    )
    .unwrap_or(0)
        > 0
}

fn db_count_under(db: &Database, path: &Path) -> i64 {
    let text = strip_verbatim(&path.to_string_lossy());
    let conn = db.reader();
    conn.query_row(
        "SELECT COUNT(*) FROM files WHERE path = ?1 OR path LIKE ?2",
        rusqlite::params![text, format!("{text}\\%")],
        |row| row.get(0),
    )
    .unwrap_or(0)
}

fn path_text(path: &Path) -> String {
    strip_verbatim(&path.to_string_lossy())
}

#[test]
fn invalid_paths_traversal_and_indexed_root_protection() {
    let (db, base, root) = setup("validation");
    let note = root.join("note.txt");
    write_file(&note, "hello");
    index_path(&db, &note);
    let note_text = path_text(&note);

    assert!(validate_raw_path_shape("").is_err());
    assert!(validate_raw_path_shape("note.txt").is_err());
    assert!(validate_raw_path_shape("C:\\folder\\..\\escape.txt").is_err());
    assert!(validate_raw_path_shape("C:\\bad\0name.txt").is_err());
    assert!(resolve_indexed_item(&db, &format!("{note_text}\\..\\outside.txt")).is_err());

    // A path outside the roots is rejected even if a row is planted.
    let outside = base.join("outside.txt");
    write_file(&outside, "outside");
    let outside_meta = fs::metadata(&outside).unwrap();
    let mut outside_rec =
        repository::record_from_path(root_id(&db), &outside, &outside_meta).unwrap();
    outside_rec.path = path_text(&outside);
    {
        let conn = db.writer();
        repository::upsert_file(&conn, &outside_rec).unwrap();
    }
    let error = resolve_indexed_item(&db, &path_text(&outside)).unwrap_err();
    assert!(error.contains("indexed folders"), "{error}");

    // A missing index entry is rejected.
    let unindexed = root.join("unindexed.txt");
    write_file(&unindexed, "later");
    assert!(resolve_indexed_item(&db, &path_text(&unindexed)).is_err());

    // The root folder itself is protected from rename, delete and cut.
    let root_text = path_text(&root);
    let root_meta = fs::metadata(&root).unwrap();
    {
        let conn = db.writer();
        let rec = FileRecord {
            root_id: root_id(&db),
            path: root_text.clone(),
            name: "Test Root".into(),
            dir: path_text(&base),
            ext: String::new(),
            kind: "folder".into(),
            category: "folder".into(),
            modified: repository::now_secs(),
            size: 0,
            created: repository::now_secs(),
            hidden: false,
        };
        repository::upsert_file(&conn, &rec).unwrap();
    }
    let item = resolve_indexed_item(&db, &root_text).unwrap();
    assert!(item.is_root);
    assert!(rename_indexed(&db, None, &root_text, "RenamedRoot").is_err());
    assert!(delete_indexed(&db, None, &root_text, false, true).is_err());
    assert!(delete_indexed(&db, None, &root_text, true, true).is_err());
    assert!(copy_clipboard(&db, &root_text, true).is_err());
    assert!(root.is_dir(), "root folder must still exist");
    assert!(note.is_file());

    let _ = fs::remove_dir_all(base);
}

#[test]
fn unicode_rename_collisions_validation_and_case_only_rename() {
    let (db, base, root) = setup("rename");
    let original = root.join("café.txt");
    write_file(&original, "accent");
    let other = root.join("other.txt");
    write_file(&other, "other");
    index_path(&db, &original);

    let renamed = rename_indexed(&db, None, &path_text(&original), "résumé 日本.txt").unwrap();
    let renamed_path = root.join("résumé 日本.txt");
    assert_eq!(renamed.new_path.as_deref(), Some(path_text(&renamed_path).as_str()));
    assert!(!original.exists());
    assert_eq!(fs::read_to_string(&renamed_path).unwrap(), "accent");
    assert!(resolve_indexed_item(&db, &path_text(&renamed_path)).is_ok());
    assert!(!db_has_path(&db, &original));

    // Name collision: fail, keep both files untouched.
    let error = rename_indexed(&db, None, &path_text(&renamed_path), "other.txt").unwrap_err();
    assert!(error.contains("already exists"), "{error}");
    assert_eq!(fs::read_to_string(&renamed_path).unwrap(), "accent");
    assert_eq!(fs::read_to_string(&other).unwrap(), "other");

    // Invalid Windows names are rejected before any filesystem change.
    for bad in ["", "   ", "CON", "nul.txt", "bad:name.txt", "trail.", "trail ", "a/b"] {
        assert!(
            rename_indexed(&db, None, &path_text(&renamed_path), bad).is_err(),
            "name should be rejected: {bad:?}"
        );
    }
    assert!(renamed_path.is_file());

    // Case-only rename succeeds and updates the stored casing.
    rename_indexed(&db, None, &path_text(&other), "OTHER.txt").unwrap();
    let upper = root.join("OTHER.txt");
    assert!(upper.is_file());
    assert!(db_has_path(&db, &upper));
    assert!(resolve_indexed_item(&db, &path_text(&upper)).is_ok());

    // A folder rename updates descendants in SQLite.
    let folder = root.join("DirIniziale");
    write_file(&folder.join("nested").join("deep.txt"), "deep");
    index_path(&db, &folder);
    assert_eq!(db_count_under(&db, &folder), 3);
    rename_indexed(&db, None, &path_text(&folder), "Cartella").unwrap();
    let new_folder = root.join("Cartella");
    assert_eq!(
        fs::read_to_string(new_folder.join("nested").join("deep.txt")).unwrap(),
        "deep"
    );
    assert_eq!(db_count_under(&db, &folder), 0);
    assert!(db_has_path(&db, &new_folder.join("nested").join("deep.txt")));

    let _ = fs::remove_dir_all(base);
}

#[test]
fn clipboard_copy_cut_paste_and_collision_handling() {
    let (db, base, root) = setup("paste");
    let alpha = root.join("alpha.txt");
    write_file(&alpha, "alpha-content");
    // Not "Target": that name is a default exclusion (Rust build folder).
    let target = root.join("Dest");
    fs::create_dir_all(&target).unwrap();
    let folder_a = root.join("FolderA");
    write_file(&folder_a.join("nested.txt"), "nested-content");
    let movable = root.join("move.txt");
    write_file(&movable, "move-me");
    let collision = target.join("move.txt");
    write_file(&collision, "existing-target");
    index_path(&db, &alpha);
    let target_text = path_text(&target);
    let alpha_text = path_text(&alpha);

    // Copy reference + preferred drop effect round trip through Windows.
    let outcome = copy_clipboard(&db, &alpha_text, false).unwrap();
    assert!(outcome.info.contains("Copied"));
    let clip = system::read_clipboard_files().unwrap();
    assert_eq!(clip.paths.len(), 1);
    assert_eq!(path_text(&clip.paths[0]), alpha_text);
    assert!(!clip.cut);
    assert!(clipboard_has_files());

    // Copy paste keeps the original and adds an indexed copy.
    let pasted = paste_items(&db, None, &target_text).unwrap();
    assert_eq!(pasted.paths.len(), 1);
    let copied = target.join("alpha.txt");
    assert_eq!(fs::read_to_string(&copied).unwrap(), "alpha-content");
    assert!(alpha.is_file());
    assert!(db_has_path(&db, &copied));

    // Pasting again never overwrites: it creates " - Copy".
    paste_items(&db, None, &target_text).unwrap();
    let second_copy = target.join("alpha - Copy.txt");
    assert_eq!(fs::read_to_string(&second_copy).unwrap(), "alpha-content");
    assert!(db_has_path(&db, &second_copy));

    // Cut updates the clipboard effect, moves the folder, and reindexes both
    // the removed source tree and the new destination tree.
    copy_clipboard(&db, &path_text(&folder_a), true).unwrap();
    assert!(system::read_clipboard_files().unwrap().cut);
    paste_items(&db, None, &target_text).unwrap();
    let moved_folder = target.join("FolderA");
    assert!(!folder_a.exists());
    assert_eq!(
        fs::read_to_string(moved_folder.join("nested.txt")).unwrap(),
        "nested-content"
    );
    assert_eq!(db_count_under(&db, &folder_a), 0);
    assert!(db_has_path(&db, &moved_folder.join("nested.txt")));

    // A move onto an existing name fails without overwriting.
    copy_clipboard(&db, &path_text(&movable), true).unwrap();
    let error = paste_items(&db, None, &target_text).unwrap_err();
    assert!(error.contains("already exists"), "{error}");
    assert_eq!(fs::read_to_string(&movable).unwrap(), "move-me");
    assert_eq!(fs::read_to_string(&collision).unwrap(), "existing-target");

    // A folder cannot be pasted inside itself.
    // Copy a folder and try to paste it into one of its own subfolders.
    let inner = target.join("Inner");
    fs::create_dir_all(&inner).unwrap();
    index_path(&db, &inner);
    copy_clipboard(&db, &target_text, false).unwrap();
    let error = paste_items(&db, None, &path_text(&inner)).unwrap_err();
    assert!(error.contains("inside itself"), "{error}");

    // Paste into the containing folder of a selected file.
    let selected_file = target.join("alpha.txt");
    copy_clipboard(&db, &path_text(&alpha), false).unwrap();
    let pasted_again = paste_items(&db, None, &path_text(&selected_file)).unwrap();
    assert_eq!(pasted_again.paths.len(), 1);
    assert!(target.join("alpha - Copy (2).txt").is_file());

    // Do not leave temporary file references on the real clipboard.
    let _ = system::copy_text_to_clipboard(" ");
    let _ = fs::remove_dir_all(base);
}

#[test]
fn delete_confirmations_recycle_bin_and_permanent_directory_delete() {
    let (db, base, root) = setup("delete");
    let recycle_file = root.join("recycle-me.txt");
    write_file(&recycle_file, "recycle");
    let permanent_file = root.join("permanent.txt");
    write_file(&permanent_file, "permanent");
    let folder = root.join("DeleteFolder");
    write_file(&folder.join("one.txt"), "one");
    write_file(&folder.join("sub").join("two.txt"), "two");
    index_path(&db, &recycle_file);

    // Confirmation is always required before any filesystem change.
    let error = delete_indexed(&db, None, &path_text(&recycle_file), false, false).unwrap_err();
    assert!(error.contains("confirmation"), "{error}");
    assert!(recycle_file.is_file());
    let error = delete_indexed(&db, None, &path_text(&permanent_file), true, false).unwrap_err();
    assert!(error.contains("confirmation"), "{error}");
    assert!(permanent_file.is_file());
    let error = delete_indexed(&db, None, &path_text(&folder), true, false).unwrap_err();
    assert!(error.contains("confirmation"), "{error}");
    assert!(folder.is_dir());
    assert!(db_count_under(&db, &folder) >= 3);

    // Default delete goes through the Windows Recycle Bin.
    let outcome = delete_indexed(&db, None, &path_text(&recycle_file), false, true).unwrap();
    assert!(outcome.info.contains("Recycle Bin"));
    assert!(!recycle_file.exists());
    assert!(!db_has_path(&db, &recycle_file));

    // Permanent file delete.
    let outcome = delete_indexed(&db, None, &path_text(&permanent_file), true, true).unwrap();
    assert!(outcome.info.contains("permanently"));
    assert!(!permanent_file.exists());
    assert!(!db_has_path(&db, &permanent_file));

    // Permanent recursive directory delete removes descendants and index rows.
    let outcome = delete_indexed(&db, None, &path_text(&folder), true, true).unwrap();
    assert!(outcome.info.contains("permanently"));
    assert!(!folder.exists());
    assert_eq!(db_count_under(&db, &folder), 0);

    // Recycle Bin also accepts a folder when confirmed.
    let recycle_folder = root.join("RecycleFolder");
    write_file(&recycle_folder.join("deep").join("item.txt"), "item");
    index_path(&db, &recycle_folder);
    delete_indexed(&db, None, &path_text(&recycle_folder), false, true).unwrap();
    assert!(!recycle_folder.exists());
    assert_eq!(db_count_under(&db, &recycle_folder), 0);

    let _ = fs::remove_dir_all(base);
}

#[test]
fn directory_duplicate_shortcut_zip_compress_and_extract() {
    let (db, base, root) = setup("directory");
    let project = root.join("Progetto");
    write_file(&project.join("readme.md"), "readme");
    write_file(&project.join("sotto").join("dati.txt"), "dati");
    index_path(&db, &project);
    let project_text = path_text(&project);

    // Duplicate a whole folder tree, then verify collision naming.
    let duplicate = duplicate_item(&db, None, &project_text).unwrap();
    let copy_one = root.join("Progetto - Copy");
    assert_eq!(duplicate.new_path.as_deref(), Some(path_text(&copy_one).as_str()));
    assert_eq!(
        fs::read_to_string(copy_one.join("sotto").join("dati.txt")).unwrap(),
        "dati"
    );
    assert!(db_has_path(&db, &copy_one.join("sotto").join("dati.txt")));
    duplicate_item(&db, None, &project_text).unwrap();
    assert!(root.join("Progetto - Copy (2)").is_dir());

    // Create a Windows shortcut with the native shell-link COM object.
    let shortcut = create_shortcut_item(&db, None, &project_text).unwrap();
    let shortcut_path = root.join("Progetto - Shortcut.lnk");
    assert_eq!(shortcut.new_path.as_deref(), Some(path_text(&shortcut_path).as_str()));
    assert!(shortcut_path.is_file());
    assert!(db_has_path(&db, &shortcut_path));
    let info = system::read_shortcut(&path_text(&shortcut_path)).unwrap();
    assert!(
        normalize(Path::new(&info.target)) == normalize(&project),
        "shortcut target {} does not match {}",
        info.target,
        project.display()
    );

    // Compress a folder and verify the archive structure and index entry.
    let archive = compress_to_zip(&db, None, &project_text).unwrap();
    let zip_path = root.join("Progetto.zip");
    assert_eq!(archive.new_path.as_deref(), Some(path_text(&zip_path).as_str()));
    assert!(zip_path.is_file());
    assert!(db_has_path(&db, &zip_path));
    let file = fs::File::open(&zip_path).unwrap();
    let mut zip = zip::ZipArchive::new(file).unwrap();
    assert!(zip.by_name("Progetto/readme.md").is_ok());
    assert!(zip.by_name("Progetto/sotto/dati.txt").is_ok());
    let mut content = String::new();
    zip.by_name("Progetto/sotto/dati.txt")
        .unwrap()
        .read_to_string(&mut content)
        .unwrap();
    assert_eq!(content, "dati");

    // A second compression creates a new name instead of overwriting.
    compress_to_zip(&db, None, &project_text).unwrap();
    assert!(root.join("Progetto (2).zip").is_file());

    // Extract a clean archive into a new folder when a name collision exists.
    let bundle_zip = root.join("Bundle.zip");
    {
        let file = fs::File::create(&bundle_zip).unwrap();
        let mut writer = zip::ZipWriter::new(file);
        let options = zip::write::SimpleFileOptions::default();
        writer.add_directory("Interna/", options).unwrap();
        writer.start_file("Interna/file.txt", options).unwrap();
        writer.write_all(b"bundle").unwrap();
        writer.finish().unwrap();
    }
    let existing_bundle = root.join("Bundle");
    write_file(&existing_bundle.join("keep.txt"), "keep");
    index_path(&db, &bundle_zip);
    let extracted = extract_zip_file(&db, None, &path_text(&bundle_zip)).unwrap();
    let dest = root.join("Bundle (2)");
    assert_eq!(extracted.new_path.as_deref(), Some(path_text(&dest).as_str()));
    assert_eq!(
        fs::read_to_string(dest.join("Interna").join("file.txt")).unwrap(),
        "bundle"
    );
    assert_eq!(
        fs::read_to_string(existing_bundle.join("keep.txt")).unwrap(),
        "keep",
        "existing folder must not be overwritten"
    );
    assert!(db_has_path(&db, &dest.join("Interna").join("file.txt")));

    // Traversal entries are rejected and nothing escapes the destination.
    assert!(safe_zip_relative(Path::new("../escape.txt")).is_err());
    assert!(safe_zip_relative(Path::new("C:\\escape.txt")).is_err());
    let evil_zip = root.join("Evil.zip");
    {
        let file = fs::File::create(&evil_zip).unwrap();
        let mut writer = zip::ZipWriter::new(file);
        let options = zip::write::SimpleFileOptions::default();
        writer.start_file("../escape.txt", options).unwrap();
        writer.write_all(b"evil").unwrap();
        writer.finish().unwrap();
    }
    index_path(&db, &evil_zip);
    assert!(extract_zip_file(&db, None, &path_text(&evil_zip)).is_err());
    assert!(!root.join("Evil").exists());
    assert!(!base.join("root").join("escape.txt").exists());
    assert!(!base.join("escape.txt").exists());

    // Only ZIP files can be extracted.
    assert!(extract_zip_file(&db, None, &path_text(&project.join("readme.md"))).is_err());

    let _ = fs::remove_dir_all(base);
}

#[test]
fn application_specific_actions_hide_unavailable_filesystem_targets() {
    let base = temp_dir("app-actions");
    let db = Database::open(&base.join("lumen.db")).unwrap();
    let exe = base.join("Fake App.exe");
    write_file(&exe, "MZ");
    let packaged_dir = base.join("PackagedInstall");
    fs::create_dir_all(&packaged_dir).unwrap();
    let executable = AppRecord {
        app_key: "exe:fake".into(),
        name: "Fake App".into(),
        target_path: path_text(&exe),
        shortcut_path: None,
        arguments: String::new(),
        working_dir: None,
        source: "Start Menu".into(),
        discovery_source: "test".into(),
        publisher: "Test".into(),
        install_location: String::new(),
        app_identifier: "fake.exe".into(),
        launch_kind: "executable".into(),
        aliases: vec![],
        icon_source: path_text(&exe),
        icon_png: None,
        can_elevate: true,
    };
    let packaged = AppRecord {
        app_key: "aumid:test.package!app".into(),
        name: "Packaged App".into(),
        target_path: "Test.Package_abc!App".into(),
        shortcut_path: None,
        arguments: String::new(),
        working_dir: None,
        source: "Microsoft Store".into(),
        discovery_source: "packaged_store".into(),
        publisher: "Test".into(),
        install_location: path_text(&packaged_dir),
        app_identifier: "Test.Package_abc!App".into(),
        launch_kind: "packaged".into(),
        aliases: vec![],
        icon_source: "shell:AppsFolder\\Test.Package_abc!App".into(),
        icon_png: None,
        can_elevate: false,
    };
    let missing = AppRecord {
        app_key: "exe:missing".into(),
        name: "Missing App".into(),
        target_path: path_text(&base.join("gone.exe")),
        shortcut_path: None,
        launch_kind: "executable".into(),
        app_identifier: "gone.exe".into(),
        icon_source: String::new(),
        ..executable.clone()
    };
    {
        let mut conn = db.writer();
        repository::sync_apps(&mut conn, &[executable.clone(), packaged, missing]).unwrap();
    }
    let conn = db.reader();
    let apps = repository::load_apps(&conn);
    let id_for = |name: &str| apps.iter().find(|app| app.name == name).unwrap().id;

    let exe_info: AppActionInfo = action_info_for_id(&conn, id_for("Fake App")).unwrap();
    assert!(exe_info.can_launch);
    assert!(exe_info.can_reveal);
    assert!(exe_info.can_copy_executable_path);
    assert!(exe_info.can_show_properties);

    let packaged_info = action_info_for_id(&conn, id_for("Packaged App")).unwrap();
    assert!(packaged_info.can_launch);
    assert!(!packaged_info.can_reveal, "packaged apps have no file location action");
    assert!(!packaged_info.can_copy_executable_path);
    assert!(!packaged_info.can_show_properties);

    let missing_info = action_info_for_id(&conn, id_for("Missing App")).unwrap();
    assert!(missing_info.can_launch);
    assert!(!missing_info.can_reveal);
    assert!(!missing_info.can_copy_executable_path);
    assert!(!missing_info.can_show_properties);

    assert!(action_info_for_id(&conn, 999_999).is_none());
    let _ = fs::remove_dir_all(base);
}

#[test]
fn index_synchronization_handles_external_creation_and_removal() {
    let (db, base, root) = setup("sync");
    let file = root.join("created-outside.txt");
    write_file(&file, "watcher sync");
    // Operations call sync_paths directly; verify it indexes a new path, then
    // removes it after the file disappears (the same path the watcher uses).
    sync_paths(&db, None, &[file.clone()]);
    assert!(db_has_path(&db, &file));
    fs::remove_file(&file).unwrap();
    sync_paths(&db, None, &[file.clone()]);
    assert!(!db_has_path(&db, &file));

    // Directory deletion clears every descendant row.
    let folder = root.join("Outer");
    write_file(&folder.join("Inner").join("leaf.txt"), "leaf");
    sync_paths(&db, None, &[folder.clone()]);
    assert_eq!(db_count_under(&db, &folder), 3);
    fs::remove_dir_all(&folder).unwrap();
    sync_paths(&db, None, &[folder.clone()]);
    assert_eq!(db_count_under(&db, &folder), 0);

    let _ = fs::remove_dir_all(base);
}
