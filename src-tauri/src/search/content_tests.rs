//! Integration tests for full-text content indexing and unified search.
//!
//! Each test uses a real temporary folder, the real scanner, the real SQLite
//! database (with FTS5 triggers) and the real search engine.

use std::collections::HashSet;
use std::fs::{self, File};
use std::io::{Cursor, Write};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::time::Duration;

use base64::Engine as _;
use rusqlite::params;

use super::engine;
use super::SearchResultItem;
use crate::database::repository;
use crate::database::Database;
use crate::indexing::content::{self, ContentStatus, MAX_CONTENT_CHARS, MAX_PDF_BYTES, MAX_TEXT_BYTES};
use crate::indexing::file_indexer;

static COUNTER: AtomicUsize = AtomicUsize::new(0);

// Password-protected one-page PDF ("Secret glacier report") generated with
// pypdf. Used to prove encrypted documents are skipped gracefully.
const ENCRYPTED_PDF_B64: &str = concat!(
    "JVBERi0xLjQKJeLjz9MKMSAwIG9iago8PAovUHJvZHVjZXIgPDA4MjM1YTk3NTg+Cj4+CmVuZG9iagoyIDAgb2JqCjw8Ci9U",
    "eXBlIC9QYWdlcwovQ291bnQgMQovS2lkcyBbIDQgMCBSIF0KPj4KZW5kb2JqCjMgMCBvYmoKPDwKL1R5cGUgL0NhdGFsb2cK",
    "L1BhZ2VzIDIgMCBSCj4+CmVuZG9iago0IDAgb2JqCjw8Ci9UeXBlIC9QYWdlCi9NZWRpYUJveCBbIDAgMCA2MTIgNzkyIF0K",
    "L1Jlc291cmNlcyA8PAovRm9udCA8PAovRjEgNSAwIFIKPj4KPj4KL0NvbnRlbnRzIDYgMCBSCi9QYXJlbnQgMiAwIFIKPj4K",
    "ZW5kb2JqCjUgMCBvYmoKPDwKL1R5cGUgL0ZvbnQKL1N1YnR5cGUgL1R5cGUxCi9CYXNlRm9udCAvSGVsdmV0aWNhCj4+CmVu",
    "ZG9iago2IDAgb2JqCjw8Ci9MZW5ndGggMTEwCj4+CnN0cmVhbQq8kASKsj+OK3ydACfBp13+D1ZAwpvlawBEZw7/JCAWPmyV",
    "P0qi5iIunztnfe3oJL/HEjmP9Lu5njKqdXDNAp1WPUP0LHGsQsuiepkIRZyCIxQwsp1+3l2aylz5fC9o08YFbV4L58tHT+AP",
    "qTQKUwplbmRzdHJlYW0KZW5kb2JqCjcgMCBvYmoKPDwKL1YgMgovUiAzCi9MZW5ndGggMTI4Ci9QIDQyOTQ5NjcyOTIKL0Zp",
    "bHRlciAvU3RhbmRhcmQKL08gPGUwYWNkYzA2MTdkNzNhNGI1MmYzZTQwMmY4YjU4N2RhYTliZGYwNjRjZjkxYTI2OTRhMzEx",
    "ZjczNDQ5ZjdjYTc+Ci9VIDxkMDRjYWY0YzlhOTA2MWYzYmEyNThhZWFlZDhhNDczZTI4YmY0ZTVlNGU3NThhNDE2NDAwNGU1",
    "NmZmZmEwMTA4Pgo+PgplbmRvYmoKeHJlZgowIDgKMDAwMDAwMDAwMCA2NTUzNSBmIAowMDAwMDAwMDE1IDAwMDAwIG4gCjAw",
    "MDAwMDAwNTkgMDAwMDAgbiAKMDAwMDAwMDExOCAwMDAwMCBuIAowMDAwMDAwMTY3IDAwMDAwIG4gCjAwMDAwMDAyOTUgMDAw",
    "MDAgbiAKMDAwMDAwMDM2NSAwMDAwMCBuIAowMDAwMDAwNTI2IDAwMDAwIG4gCnRyYWlsZXIKPDwKL1NpemUgOAovUm9vdCAz",
    "IDAgUgovSW5mbyAxIDAgUgovSUQgWyA8OWY3M2EwM2M0ODFhODMwMzQxMmRlM2JiMjExMzRjZmY+IDw5ZjczYTAzYzQ4MWE4",
    "MzAzNDEyZGUzYmIyMTEzNGNmZj4gXQovRW5jcnlwdCA3IDAgUgo+PgpzdGFydHhyZWYKNzQxCiUlRU9GCg=="
);

struct Fixture {
    base: PathBuf,
    root: PathBuf,
    db: Option<Database>,
    cancel: AtomicBool,
}

impl Fixture {
    fn new(name: &str) -> Self {
        let base = std::env::temp_dir().join(format!(
            "lumen-content-test-{name}-{}-{}",
            std::process::id(),
            COUNTER.fetch_add(1, Ordering::SeqCst)
        ));
        let _ = fs::remove_dir_all(&base);
        let root = base.join("docs");
        fs::create_dir_all(&root).unwrap();
        let db = Database::open(&base.join("lumen.db")).unwrap();
        {
            let conn = db.writer();
            conn.execute(
                "INSERT INTO roots(path, label, is_default, added_at) VALUES (?1, 'Docs', 0, 0)",
                params![root.to_string_lossy().to_string()],
            )
            .unwrap();
            let id: i64 = conn
                .query_row("SELECT id FROM roots LIMIT 1", [], |r| r.get(0))
                .unwrap();
            conn.execute(
                "INSERT OR IGNORE INTO root_state(root_id, status) VALUES (?1, 'ready')",
                params![id],
            )
            .unwrap();
        }
        Self {
            base,
            root,
            db: Some(db),
            cancel: AtomicBool::new(false),
        }
    }

    fn db(&self) -> &Database {
        self.db.as_ref().expect("database is open")
    }

    fn root_id(&self) -> i64 {
        let conn = self.db().reader();
        conn.query_row("SELECT id FROM roots LIMIT 1", [], |r| r.get(0))
            .unwrap()
    }

    fn path(&self, name: &str) -> PathBuf {
        self.root.join(name)
    }

    fn write(&self, name: &str, bytes: &[u8]) -> PathBuf {
        let path = self.root.join(name);
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).unwrap();
        }
        fs::write(&path, bytes).unwrap();
        path
    }

    fn exclusions() -> HashSet<String> {
        ["node_modules", ".git", "target"]
            .iter()
            .map(|name| name.to_string())
            .collect()
    }

    /// Scan the root and apply the diff, without running content extraction.
    fn index_files_only(&self) {
        file_indexer::reconcile_root(
            self.db(),
            self.root_id(),
            &self.root,
            &Self::exclusions(),
            &self.cancel,
        )
        .unwrap();
    }

    /// Run the same scan + diff + content pass the background workers run.
    fn index(&self) -> usize {
        self.index_files_only();
        content::scan_pending(self.db(), &self.cancel, usize::MAX)
    }

    fn search(&self, query: &str) -> Vec<SearchResultItem> {
        engine::search(self.db(), query)
    }

    fn file_id(&self, name: &str) -> i64 {
        let path = self.path(name).to_string_lossy().to_string();
        let conn = self.db().reader();
        conn.query_row("SELECT id FROM files WHERE path = ?1", params![path], |r| r.get(0))
            .unwrap()
    }

    fn content_status(&self, name: &str) -> Option<String> {
        let id = self.file_id(name);
        let conn = self.db().reader();
        conn.query_row(
            "SELECT status FROM file_content WHERE file_id = ?1",
            params![id],
            |r| r.get(0),
        )
        .ok()
    }

    /// (status, body, char_count, updated_at)
    fn content_row(&self, name: &str) -> Option<(String, String, i64, i64)> {
        let id = self.file_id(name);
        let conn = self.db().reader();
        conn.query_row(
            "SELECT status, body, char_count, updated_at FROM file_content WHERE file_id = ?1",
            params![id],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
        )
        .ok()
    }

    fn reopen(&mut self) {
        let path = self.db().path.clone();
        self.db = Some(Database::open(&path).unwrap());
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        // Close SQLite handles before deleting the folder (Windows locks them).
        self.db = None;
        let _ = fs::remove_dir_all(&self.base);
    }
}

fn assert_fts_integrity(db: &Database) {
    let conn = db.writer();
    conn.execute("INSERT INTO files_fts(files_fts) VALUES ('integrity-check')", [])
        .unwrap();
    conn.execute("INSERT INTO content_fts(content_fts) VALUES ('integrity-check')", [])
        .unwrap();
}

fn find<'a>(results: &'a [SearchResultItem], title: &str) -> Option<&'a SearchResultItem> {
    results.iter().find(|r| r.title == title)
}

/// Owned lookup for one-off searches.
fn find_owned(results: Vec<SearchResultItem>, title: &str) -> Option<SearchResultItem> {
    results.into_iter().find(|r| r.title == title)
}

/// Minimal valid one-page PDF with Helvetica text. Offsets are exact so the
/// xref table is valid for hayro.
fn minimal_pdf(lines: &[&str]) -> Vec<u8> {
    fn escape(text: &str) -> String {
        text.replace('\\', "\\\\")
            .replace('(', "\\(")
            .replace(')', "\\)")
    }
    let mut content = String::from("BT\n/F1 18 Tf\n");
    for (index, line) in lines.iter().enumerate() {
        let y = 760 - index as i32 * 28;
        content.push_str(&format!("1 0 0 1 72 {y} Tm ({}) Tj\n", escape(line)));
    }
    content.push_str("ET\n");
    let objects = vec![
        "<< /Type /Catalog /Pages 2 0 R >>".to_string(),
        "<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_string(),
        "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Resources << /Font << /F1 4 0 R >> >> /Contents 5 0 R >>".to_string(),
        "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>".to_string(),
        format!("<< /Length {} >>\nstream\n{}endstream", content.len(), content),
    ];
    let mut pdf = String::from("%PDF-1.4\n");
    let mut offsets = Vec::new();
    for (index, body) in objects.iter().enumerate() {
        offsets.push(pdf.len());
        pdf.push_str(&format!("{} 0 obj\n{}\nendobj\n", index + 1, body));
    }
    let xref_at = pdf.len();
    pdf.push_str(&format!("xref\n0 {}\n", objects.len() + 1));
    pdf.push_str("0000000000 65535 f \n");
    for offset in &offsets {
        pdf.push_str(&format!("{offset:010} 00000 n \n"));
    }
    pdf.push_str(&format!(
        "trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{xref_at}\n%%EOF\n",
        objects.len() + 1
    ));
    pdf.into_bytes()
}

/// Minimal DOCX container with only `word/document.xml`.
fn minimal_docx(paragraphs: &[&str]) -> Vec<u8> {
    fn escape(text: &str) -> String {
        text.replace('&', "&amp;")
            .replace('<', "&lt;")
            .replace('>', "&gt;")
    }
    let body: String = paragraphs
        .iter()
        .map(|text| format!("<w:p><w:r><w:t>{}</w:t></w:r></w:p>", escape(text)))
        .collect();
    let document = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\
         <w:document xmlns:w=\"http://schemas.openxmlformats.org/wordprocessingml/2006/main\">\
         <w:body>{body}</w:body></w:document>"
    );
    let mut cursor = Cursor::new(Vec::new());
    {
        let mut writer = zip::ZipWriter::new(&mut cursor);
        let options = zip::write::SimpleFileOptions::default();
        writer.start_file("word/document.xml", options).unwrap();
        writer.write_all(document.as_bytes()).unwrap();
        writer.finish().unwrap();
    }
    cursor.into_inner()
}

#[test]
fn txt_content_indexing_and_search() {
    let fx = Fixture::new("txt");
    fx.write(
        "field-notes.txt",
        b"Glaciers retreat quickly as the climate changes across Iceland.",
    );
    fx.write("shopping.txt", b"Milk, bread and coffee.");
    assert_eq!(fx.index(), 2);
    // A second pass does not extract unchanged documents again.
    assert_eq!(fx.index(), 0);
    assert_fts_integrity(fx.db());

    let results = fx.search("climate change");
    assert_eq!(results.len(), 1, "results: {results:?}");
    let hit = &results[0];
    assert_eq!(hit.title, "field-notes.txt");
    assert_eq!(hit.kind, "file");
    assert_eq!(hit.match_source.as_deref(), Some("content"));
    let excerpt = hit.excerpt.as_deref().unwrap();
    assert!(excerpt.contains("Glaciers retreat"), "excerpt: {excerpt}");
    assert!(!excerpt.contains('\n'));

    // Prefix matching supports incomplete words while typing.
    assert!(find_owned(fx.search("glaci"), "field-notes.txt").is_some());
    assert!(fx.search("zebra").is_empty());
}

#[test]
fn markdown_and_other_text_formats_are_indexed() {
    let fx = Fixture::new("formats");
    fx.write("guide.md", b"# Volcanoes\n\nEyjafjallajokull erupted in twenty ten.");
    fx.write("data.json", b"{\"volcano\": \"Katla\", \"region\": \"Merdalsfjall\"}");
    fx.write("table.csv", b"name,note\nalpha,heklatoken\n");
    fx.write("feed.xml", b"<feed><title>Vestmannaeyjar eruption</title></feed>");
    fx.write("config.yaml", b"site: grimsvotn\nactive: true\n");
    fx.write("app.log", b"2026-01-02 INFO ashcloud detected\n");
    fx.index();
    assert_fts_integrity(fx.db());

    for (token, file) in [
        ("eyjafjallajokull", "guide.md"),
        ("merdalsfjall", "data.json"),
        ("heklatoken", "table.csv"),
        ("vestmannaeyjar", "feed.xml"),
        ("grimsvotn", "config.yaml"),
        ("ashcloud", "app.log"),
    ] {
        let results = fx.search(token);
        let hit = find(&results, file)
            .unwrap_or_else(|| panic!("{file} not found for {token}: {results:?}"));
        assert_eq!(hit.match_source.as_deref(), Some("content"), "token {token}");
        assert!(hit.excerpt.as_deref().map_or(false, |text| !text.is_empty()));
    }
    for file in [
        "guide.md",
        "data.json",
        "table.csv",
        "feed.xml",
        "config.yaml",
        "app.log",
    ] {
        assert_eq!(
            fx.content_status(file).as_deref(),
            Some("indexed"),
            "{file}"
        );
    }
}

#[test]
fn docx_extraction_and_search() {
    let fx = Fixture::new("docx");
    let bytes = minimal_docx(&[
        "Annual climate report",
        "Glaciers in Iceland are losing mass faster than expected.",
    ]);
    let path = fx.write("report.docx", &bytes);
    let extracted = content::extract_document(&path, "docx", &|| false).unwrap();
    assert_eq!(extracted.status, ContentStatus::Indexed);
    assert!(extracted
        .body
        .contains("Glaciers in Iceland are losing mass"));

    fx.index();
    assert_fts_integrity(fx.db());
    let results = fx.search("\"losing mass\"");
    let hit = find(&results, "report.docx").expect("docx content match");
    assert_eq!(hit.match_source.as_deref(), Some("content"));
    let excerpt = hit.excerpt.as_deref().unwrap();
    assert!(excerpt.contains("Glaciers in Iceland"), "excerpt: {excerpt}");
}

#[test]
fn pdf_extraction_and_search() {
    let fx = Fixture::new("pdf");
    let bytes = minimal_pdf(&[
        "Climate change in Iceland",
        "Glacier retreat is accelerating every decade.",
    ]);
    let path = fx.write("paper.pdf", &bytes);
    let extracted = content::extract_document(&path, "pdf", &|| false).unwrap();
    assert_eq!(
        extracted.status,
        ContentStatus::Indexed,
        "body: {:?}",
        extracted.body
    );
    assert!(
        extracted.body.contains("Climate change in Iceland"),
        "body: {:?}",
        extracted.body
    );
    assert!(
        extracted.body.contains("Glacier retreat"),
        "body: {:?}",
        extracted.body
    );

    fx.index();
    assert_fts_integrity(fx.db());
    let results = fx.search("glacier retreat");
    let hit = find(&results, "paper.pdf").expect("pdf content match");
    assert_eq!(hit.match_source.as_deref(), Some("content"));
    assert!(hit.excerpt.as_deref().unwrap().contains("Glacier"));

    // Filename search still works and is not marked as a content match.
    let by_name = fx.search("paper");
    let name_hit = find(&by_name, "paper.pdf").unwrap();
    assert_eq!(name_hit.match_source, None);
    assert_eq!(name_hit.excerpt, None);
}

#[test]
fn multiple_terms_and_exact_phrase_matching() {
    let fx = Fixture::new("phrase");
    fx.write(
        "adjacent.txt",
        b"climate change iceland glaciers are retreating",
    );
    fx.write(
        "separate.txt",
        b"climate policy changed after the iceland summit",
    );
    fx.write("partial.txt", b"climate change only");
    fx.index();

    // Every term must match somewhere in the body.
    let all = fx.search("climate change iceland");
    let adjacent_pos = all
        .iter()
        .position(|r| r.title == "adjacent.txt")
        .expect("adjacent missing");
    let separate_pos = all
        .iter()
        .position(|r| r.title == "separate.txt")
        .expect("separate missing");
    assert_eq!(all[adjacent_pos].match_source.as_deref(), Some("content"));
    assert_eq!(all[separate_pos].match_source.as_deref(), Some("content"));
    assert!(find(&all, "partial.txt").is_none());
    // The document with the adjacent phrase ranks above the scattered one.
    assert!(adjacent_pos < separate_pos, "results: {all:?}");

    // Quoted phrase requires the words next to each other, in order.
    let phrase = fx.search("\"climate change\" iceland");
    assert!(find(&phrase, "adjacent.txt").is_some());
    assert!(find(&phrase, "separate.txt").is_none());
    assert!(find(&phrase, "partial.txt").is_none());

    let phrase_only = fx.search("\"climate change\"");
    assert!(find(&phrase_only, "adjacent.txt").is_some());
    assert!(find(&phrase_only, "partial.txt").is_some());
    assert!(find(&phrase_only, "separate.txt").is_none());

    // A term no document contains removes all content matches.
    assert!(fx.search("climate change disappearing").is_empty());
}

#[test]
fn modifying_a_file_refreshes_its_content() {
    let fx = Fixture::new("modify");
    fx.write("change.txt", b"original alpha topic");
    fx.index();
    assert!(find_owned(fx.search("alpha"), "change.txt").is_some());
    assert!(fx.search("beta").is_empty());

    // Different size: picked up on the next scan without waiting.
    fx.write("change.txt", b"updated beta topic with extra words");
    fx.index();
    assert!(fx.search("alpha").is_empty());
    let beta = find_owned(fx.search("beta"), "change.txt").expect("beta not found");
    assert_eq!(beta.match_source.as_deref(), Some("content"));

    // Same size, newer modification time: also refreshed.
    std::thread::sleep(Duration::from_millis(1100));
    fx.write("change.txt", b"updated zeta topic with extra words");
    fx.index();
    assert!(fx.search("beta").is_empty());
    assert!(find_owned(fx.search("zeta"), "change.txt").is_some());
    assert_fts_integrity(fx.db());
}

#[test]
fn deleting_a_file_removes_its_content() {
    let fx = Fixture::new("delete");
    let path = fx.write("doomed.txt", b"unique vanishword content");
    fx.index();
    assert!(find_owned(fx.search("vanishword"), "doomed.txt").is_some());
    let id = fx.file_id("doomed.txt");

    fs::remove_file(&path).unwrap();
    fx.index();
    assert!(fx.search("vanishword").is_empty());
    {
        let conn = fx.db().reader();
        let content_count: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM file_content WHERE file_id = ?1",
                params![id],
                |r| r.get(0),
            )
            .unwrap();
        let fts_count: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM content_fts WHERE content_fts MATCH 'vanishword'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(content_count, 0);
        assert_eq!(fts_count, 0);
    }
    assert_fts_integrity(fx.db());
}

#[test]
fn renaming_a_file_keeps_its_content_without_reextracting() {
    let fx = Fixture::new("rename");
    let old_path = fx.write("old-name.md", b"glacier monitoring notes");
    fx.index();
    let id = fx.file_id("old-name.md");
    let updated_at = fx.content_row("old-name.md").unwrap().3;

    std::thread::sleep(Duration::from_millis(1100));
    let new_path = fx.path("new-name.md");
    fs::rename(&old_path, &new_path).unwrap();
    fx.index();
    assert_eq!(fx.file_id("new-name.md"), id);
    let updated_after = fx.content_row("new-name.md").unwrap().3;
    assert_eq!(
        updated_at, updated_after,
        "renamed unchanged file must not be extracted again"
    );
    let hit = find_owned(fx.search("glacier monitoring"), "new-name.md")
        .expect("renamed content match");
    assert_eq!(hit.match_source.as_deref(), Some("content"));

    // The explicit rename path used by the rename command keeps content too.
    let renamed_again = fx.path("final-name.md");
    fs::rename(&new_path, &renamed_again).unwrap();
    {
        let conn = fx.db().writer();
        repository::rename_file_path(
            &conn,
            &new_path.to_string_lossy(),
            &renamed_again.to_string_lossy(),
        )
        .unwrap();
    }
    let hit = find_owned(fx.search("glacier monitoring"), "final-name.md")
        .expect("content after path rename");
    assert_eq!(hit.match_source.as_deref(), Some("content"));
    assert_fts_integrity(fx.db());
}

#[test]
fn unsupported_files_keep_filename_search_only() {
    let fx = Fixture::new("unsupported");
    fx.write("archive.zip", b"climate change inside a zip payload");
    fx.write("setup.exe", b"climate change inside a binary payload");
    fx.index();
    assert!(
        fx.search("climate").is_empty(),
        "unsupported content must not be indexed"
    );
    assert_eq!(fx.content_status("archive.zip"), None);
    assert_eq!(fx.content_status("setup.exe"), None);
    let by_name = fx.search("archive");
    let hit = find(&by_name, "archive.zip").expect("filename search still works");
    assert_eq!(hit.match_source, None);
    assert_eq!(hit.excerpt, None);
}

#[test]
fn corrupt_encrypted_empty_and_large_documents_are_handled() {
    let fx = Fixture::new("bad");
    fx.write("damaged.pdf", b"%PDF-1.4 this is not really a pdf file");
    let locked = base64::engine::general_purpose::STANDARD
        .decode(ENCRYPTED_PDF_B64)
        .unwrap();
    fx.write("locked.pdf", &locked);
    fx.write("empty.txt", b"");
    fx.write("whitespace.md", b"  \n\t \n ");
    // Oversized documents (sparse files: only the length matters, they are
    // never read).
    File::create(fx.path("huge.txt"))
        .unwrap()
        .set_len(MAX_TEXT_BYTES + 1)
        .unwrap();
    File::create(fx.path("huge.pdf"))
        .unwrap()
        .set_len(MAX_PDF_BYTES + 1)
        .unwrap();
    // Large but allowed document: indexed up to the character cap.
    let mut big = String::from("startmarker ");
    for index in 0..80_000 {
        big.push_str(&format!("lorem{index} "));
    }
    big.push_str("tailmarker");
    fx.write("big.txt", big.as_bytes());

    let processed = fx.index();
    assert!(processed >= 7, "processed: {processed}");
    assert_eq!(fx.content_status("damaged.pdf").as_deref(), Some("corrupt"));
    assert_eq!(fx.content_status("locked.pdf").as_deref(), Some("encrypted"));
    assert_eq!(fx.content_status("empty.txt").as_deref(), Some("empty"));
    assert_eq!(fx.content_status("whitespace.md").as_deref(), Some("empty"));
    assert_eq!(fx.content_status("huge.txt").as_deref(), Some("too_large"));
    assert_eq!(fx.content_status("huge.pdf").as_deref(), Some("too_large"));
    assert_eq!(fx.content_status("big.txt").as_deref(), Some("indexed"));

    // Nothing searchable leaked from damaged or encrypted documents.
    assert!(fx
        .search("secret glacier")
        .iter()
        .all(|r| r.match_source.is_none()));
    assert!(fx
        .search("pdf file")
        .iter()
        .all(|r| r.match_source.is_none()));

    // Large documents are truncated at the cap: the beginning is searchable,
    // the end is not, and the excerpt stays short.
    let row = fx.content_row("big.txt").unwrap();
    assert_eq!(row.0, "indexed");
    assert!(row.2 <= MAX_CONTENT_CHARS as i64, "char_count {}", row.2);
    let hit = find_owned(fx.search("startmarker"), "big.txt").expect("start of large doc");
    let excerpt = hit.excerpt.as_deref().unwrap();
    assert!(excerpt.chars().count() <= 300, "excerpt too long");
    assert!(
        fx.search("tailmarker").is_empty(),
        "content beyond the cap must not match"
    );
    assert_fts_integrity(fx.db());
}

#[test]
fn filename_matches_rank_above_content_and_limits_apply() {
    let fx = Fixture::new("priority");
    fx.write("climate-change-summary.txt", b"unrelated office memo");
    for index in 1..=6 {
        fx.write(&format!("doc{index}.txt"), b"climate change report about energy");
    }
    fx.index();
    let results = fx.search("climate change");
    let top = &results[0];
    assert_eq!(top.title, "climate-change-summary.txt");
    assert_eq!(top.match_source, None);
    assert_eq!(top.excerpt, None);

    let content_hits: Vec<&SearchResultItem> = results
        .iter()
        .filter(|r| r.match_source.as_deref() == Some("content"))
        .collect();
    assert_eq!(content_hits.len(), 4, "content results must be capped");
    let first_content = results
        .iter()
        .position(|r| r.match_source.as_deref() == Some("content"))
        .unwrap();
    assert_eq!(first_content, 1, "filename match comes first");
    for hit in results.iter().skip(first_content) {
        assert_eq!(hit.match_source.as_deref(), Some("content"));
        assert!(hit.excerpt.as_deref().map_or(false, |text| !text.is_empty()));
    }
    assert_fts_integrity(fx.db());
}

#[test]
fn filename_filters_apply_to_content_matches() {
    let fx = Fixture::new("filters");
    fx.write("report.pdf", &minimal_pdf(&["Geothermal energy in Iceland"]));
    fx.write("notes.txt", b"Geothermal energy in Iceland");
    fx.index();

    let pdf_only = fx.search("pdf geothermal");
    assert!(find(&pdf_only, "report.pdf").is_some());
    assert!(
        pdf_only.iter().all(|r| r.title != "notes.txt"),
        "extension filter leaked: {pdf_only:?}"
    );
    let both = fx.search("geothermal energy");
    assert!(find(&both, "report.pdf").is_some());
    assert!(find(&both, "notes.txt").is_some());
    // Apps-only queries skip document contents.
    assert!(fx.search("type:app geothermal").is_empty());
}

#[test]
fn cancelled_content_pass_can_resume_later() {
    let fx = Fixture::new("cancel");
    fx.write("doc.txt", b"cancel me later");
    fx.index_files_only();
    fx.cancel.store(true, Ordering::SeqCst);
    assert_eq!(content::scan_pending(fx.db(), &fx.cancel, usize::MAX), 0);
    assert_eq!(fx.content_status("doc.txt"), None);
    fx.cancel.store(false, Ordering::SeqCst);
    assert_eq!(content::scan_pending(fx.db(), &fx.cancel, usize::MAX), 1);
    assert_eq!(fx.content_status("doc.txt").as_deref(), Some("indexed"));
}

#[test]
fn migration_from_version_two_keeps_index_and_schedules_backfill() {
    let mut fx = Fixture::new("migrate");
    fx.write("legacy.txt", b"legacy migration content");
    fx.index_files_only();
    let id = fx.file_id("legacy.txt");
    {
        let conn = fx.db().writer();
        repository::record_usage(
            &conn,
            "file:legacy",
            "file",
            "legacy.txt",
            &fx.path("legacy.txt").to_string_lossy(),
        )
        .unwrap();
        // Simulate a version 2 database: no content tables, old version row.
        conn.execute_batch(
            "DROP TRIGGER IF EXISTS files_content_ad;
             DROP TRIGGER IF EXISTS content_fts_ai;
             DROP TRIGGER IF EXISTS content_fts_ad;
             DROP TRIGGER IF EXISTS content_fts_au;
             DROP TABLE IF EXISTS content_fts;
             DROP TABLE IF EXISTS file_content;
             UPDATE meta SET value = '2' WHERE key = 'schema_version';",
        )
        .unwrap();
    }
    fx.reopen();

    // Existing rows, usage history and filename search survive the migration.
    assert_eq!(fx.file_id("legacy.txt"), id);
    let by_name = fx.search("legacy");
    assert!(find(&by_name, "legacy.txt").is_some());
    {
        let conn = fx.db().reader();
        let version: String = conn
            .query_row("SELECT value FROM meta WHERE key = 'schema_version'", [], |r| {
                r.get(0)
            })
            .unwrap();
        assert_eq!(version,         crate::database::schema::SCHEMA_VERSION.to_string());
        let content_rows: i64 = conn
            .query_row("SELECT COUNT(*) FROM file_content", [], |r| r.get(0))
            .unwrap();
        assert_eq!(content_rows, 0);
        let usage_rows: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM usage WHERE item_key = 'file:legacy'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(usage_rows, 1);
        let pending = repository::pending_content_file_ids(&conn, 10);
        assert_eq!(pending, vec![id]);
    }
    assert_eq!(fx.index(), 1);
    let hit = find_owned(fx.search("migration"), "legacy.txt").expect("backfilled content match");
    assert_eq!(hit.match_source.as_deref(), Some("content"));
    assert_fts_integrity(fx.db());
}


#[test]
fn natural_language_content_filter_and_metadata() {
    let fx = Fixture::new("nl-content");
    fx.write(
        "biodiversity-notes.txt",
        "Le foreste proteggono la biodiversità e regolano il clima locale.".as_bytes(),
    );
    fx.write("unrelated.txt", b"An unrelated file about mountains.");
    fx.index();
    let results = fx.search("Documenti che contengono la parola biodiversità");
    assert_eq!(results.len(), 1, "results: {results:?}");
    let hit = &results[0];
    assert_eq!(hit.title, "biodiversity-notes.txt");
    assert_eq!(hit.match_source.as_deref(), Some("content"));
    assert_eq!(hit.match_reason.as_deref(), Some("content"));
    assert!(hit.excerpt.as_deref().unwrap().contains("biodiversità"));
    assert!(fx.search("zebra").is_empty());
    // Explicit content filter with a name term keeps the content-only rule.
    let mixed = fx.search("content:biodiversity unrelated");
    assert!(mixed.is_empty(), "unexpected: {mixed:?}");
    // NL folder/filter applies to content results too.
    let none = fx.search("Documenti che contengono la parola biodiversità size:>10gb");
    assert!(none.is_empty());
    assert_fts_integrity(fx.db());
}
