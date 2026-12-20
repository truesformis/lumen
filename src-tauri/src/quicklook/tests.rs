//! Focused regression tests for Quick Look parsing, caching and path safety.

use std::fs;
use std::io::Cursor;
use std::path::{Path, PathBuf};

use super::cache::PreviewCache;
use super::video::{parse_avi, parse_mkv, parse_mp4};
use super::*;
use crate::database::Database;

fn temp_dir(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("lumen-ql-test-{tag}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

fn setup_db(root: &Path) -> Database {
    let db = Database::open(&root.join("test.db")).unwrap();
    {
        let conn = db.writer();
        conn.execute(
            "INSERT INTO roots(path, label, is_default, added_at) VALUES (?1, 'Test', 0, 0)",
            [root.to_string_lossy().to_string()],
        )
        .unwrap();
        let root_id: i64 = conn
            .query_row("SELECT id FROM roots LIMIT 1", [], |row| row.get(0))
            .unwrap();
        conn.execute(
            "INSERT OR IGNORE INTO root_state(root_id, status) VALUES (?1, 'ready')",
            [root_id],
        )
        .unwrap();
    }
    db
}

fn insert_file(db: &Database, path: &Path, kind: &str, ext: &str, size: i64) {
    let conn = db.writer();
    let root_id: i64 = conn
        .query_row("SELECT id FROM roots LIMIT 1", [], |row| row.get(0))
        .unwrap();
    let name = path.file_name().unwrap().to_string_lossy().to_string();
    let dir = path.parent().unwrap().to_string_lossy().to_string();
    let category = if kind == "folder" {
        "folder"
    } else {
        crate::search::query_parser::file_category(ext)
    };
    conn.execute(
        "INSERT INTO files(root_id, path, name, name_lower, dir, dir_lower, ext, kind, category,
                           modified, size, indexed_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, 0, ?10, 0)",
        rusqlite::params![
            root_id,
            path.to_string_lossy().to_string(),
            name,
            name.to_lowercase(),
            dir,
            dir.to_lowercase(),
            ext,
            kind,
            category,
            size
        ],
    )
    .unwrap();
}

fn dummy_preview(name: &str) -> QuickLookPreview {
    QuickLookPreview {
        path: format!(r"C:\demo\{name}"),
        name: name.to_string(),
        extension: "bin".into(),
        size: 10,
        modified: 0,
        kind: "unsupported".into(),
        data: PreviewData::Unsupported,
    }
}

#[test]
fn cache_hits_invalidates_and_evicts() {
    let mut cache = PreviewCache::with_limits(2, 1024 * 1024);
    cache.insert("a".into(), "1".into(), dummy_preview("a"));
    cache.insert("b".into(), "1".into(), dummy_preview("b"));
    assert!(cache.get("a", "1").is_some());
    // Changed fingerprint invalidates the entry.
    assert!(cache.get("a", "2").is_none());
    assert_eq!(cache.len(), 1);
    cache.insert("c".into(), "1".into(), dummy_preview("c"));
    cache.insert("d".into(), "1".into(), dummy_preview("d"));
    assert_eq!(cache.len(), 2);
    assert!(cache.get("b", "1").is_none());
}

#[test]
fn text_preview_reads_and_truncates() {
    let root = temp_dir("text");
    let db = setup_db(&root);
    let file = root.join("note.txt");
    fs::write(&file, "hello quick look\nsecond line").unwrap();
    insert_file(&db, &file, "file", "txt", 27);

    let service = QuickLookService::new();
    let token = service.begin_request();
    let preview = preview_for_path(&db, &service, &file.to_string_lossy(), token).unwrap();
    assert_eq!(preview.kind, "text");
    match &preview.data {
        PreviewData::Text {
            content,
            language,
            truncated,
            ..
        } => {
            assert_eq!(language, "text");
            assert!(content.contains("hello quick look"));
            assert!(!truncated);
        }
        other => panic!("unexpected preview: {other:?}"),
    }

    // A changed file must not serve the cached preview.
    std::thread::sleep(std::time::Duration::from_millis(30));
    fs::write(&file, "changed content").unwrap();
    let token = service.begin_request();
    let updated = preview_for_path(&db, &service, &file.to_string_lossy(), token).unwrap();
    match updated.data {
        PreviewData::Text { content, .. } => assert!(content.contains("changed")),
        other => panic!("unexpected preview: {other:?}"),
    }

    // Huge files are capped.
    let big = root.join("big.log");
    fs::write(&big, "x".repeat(300 * 1024)).unwrap();
    insert_file(&db, &big, "file", "log", 300 * 1024);
    let token = service.begin_request();
    let preview = preview_for_path(&db, &service, &big.to_string_lossy(), token).unwrap();
    match preview.data {
        PreviewData::Text {
            content, truncated, ..
        } => {
            assert!(truncated);
            assert!(content.len() <= 96 * 1024);
        }
        other => panic!("unexpected preview: {other:?}"),
    }

    drop(db);
    drop(service);
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn text_preview_decodes_utf16() {
    let root = temp_dir("utf16");
    let file = root.join("wide.txt");
    let mut bytes = vec![0xFF, 0xFE];
    for unit in "Hello wide".encode_utf16() {
        bytes.extend_from_slice(&unit.to_le_bytes());
    }
    fs::write(&file, bytes).unwrap();
    let preview = text::build(&file, "txt", "wide.txt", &|| false).unwrap();
    match preview {
        PreviewData::Text { content, .. } => assert_eq!(content, "Hello wide"),
        other => panic!("unexpected preview: {other:?}"),
    }
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn missing_outside_and_unsupported_paths() {
    let root = temp_dir("paths");
    let outside = temp_dir("outside");
    let db = setup_db(&root);

    // Missing file: indexed, then removed from disk.
    let gone = root.join("gone.txt");
    fs::write(&gone, "bye").unwrap();
    insert_file(&db, &gone, "file", "txt", 3);
    fs::remove_file(&gone).unwrap();
    let service = QuickLookService::new();
    let token = service.begin_request();
    let error = preview_for_path(&db, &service, &gone.to_string_lossy(), token).unwrap_err();
    assert_eq!(error.code, "not_found");

    // File outside the indexed roots is rejected even if a row points at it.
    let outside_file = outside.join("secret.txt");
    fs::write(&outside_file, "secret").unwrap();
    insert_file(&db, &outside_file, "file", "txt", 6);
    let token = service.begin_request();
    let error = preview_for_path(&db, &service, &outside_file.to_string_lossy(), token).unwrap_err();
    assert_eq!(error.code, "forbidden");

    // Unsupported format returns the fallback payload.
    let bin = root.join("archive.bin");
    fs::write(&bin, [1u8, 2, 3, 4]).unwrap();
    insert_file(&db, &bin, "file", "bin", 4);
    let token = service.begin_request();
    let preview = preview_for_path(&db, &service, &bin.to_string_lossy(), token).unwrap();
    assert_eq!(preview.kind, "unsupported");
    assert!(matches!(preview.data, PreviewData::Unsupported));

    // Unindexed paths are rejected.
    let token = service.begin_request();
    let error = preview_for_path(&db, &service, r"C:\Windows\win.ini", token).unwrap_err();
    assert_eq!(error.code, "not_found");

    // A newer request cancels older work.
    let old = service.begin_request();
    let _new = service.begin_request();
    let error = preview_for_path(&db, &service, &bin.to_string_lossy(), old).unwrap_err();
    assert_eq!(error.code, "cancelled");

    drop(db);
    drop(service);
    let _ = fs::remove_dir_all(&root);
    let _ = fs::remove_dir_all(&outside);
}

#[test]
fn folder_preview_uses_index_counts() {
    let root = temp_dir("folder");
    let db = setup_db(&root);
    let folder = root.join("project");
    let nested = folder.join("nested");
    fs::create_dir_all(&nested).unwrap();
    let a = folder.join("a.txt");
    let b = folder.join("b.txt");
    let c = nested.join("c.txt");
    fs::write(&a, "aaaa").unwrap();
    fs::write(&b, "bbbbbb").unwrap();
    fs::write(&c, "cc").unwrap();
    insert_file(&db, &folder, "folder", "", 0);
    insert_file(&db, &nested, "folder", "", 0);
    insert_file(&db, &a, "file", "txt", 4);
    insert_file(&db, &b, "file", "txt", 6);
    insert_file(&db, &c, "file", "txt", 2);

    let service = QuickLookService::new();
    let token = service.begin_request();
    let preview = preview_for_path(&db, &service, &folder.to_string_lossy(), token).unwrap();
    assert_eq!(preview.kind, "folder");
    match preview.data {
        PreviewData::Folder {
            file_count,
            folder_count,
            total_files,
            total_folders,
            total_size,
            items,
            ..
        } => {
            assert_eq!(file_count, 2);
            assert_eq!(folder_count, 1);
            assert_eq!(total_files, 3);
            assert_eq!(total_folders, 1);
            assert_eq!(total_size, 12);
            assert_eq!(items.len(), 3);
            assert_eq!(items[0].name, "nested");
            assert_eq!(items[0].kind, "folder");
        }
        other => panic!("unexpected preview: {other:?}"),
    }

    drop(db);
    drop(service);
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn docx_paragraph_extraction() {
    let xml = r#"<w:document><w:body>
        <w:p><w:r><w:t>Hello &amp; welcome</w:t></w:r></w:p>
        <w:p><w:r><w:t xml:space="preserve">Second</w:t><w:tab/><w:t>tabbed</w:t></w:r></w:p>
        <w:p><w:r><w:t>Line&#32;break</w:t><w:br/><w:t>next</w:t></w:r></w:p>
    </w:body></w:document>"#;
    let (paragraphs, truncated) = docx::extract_paragraphs(xml, &|| false).unwrap();
    assert!(!truncated);
    assert_eq!(
        paragraphs,
        vec!["Hello & welcome", "Second\ttabbed", "Line break\nnext"]
    );
}

#[test]
fn image_encoding_keeps_transparency_and_compresses_photos() {
    let transparent = ::image::DynamicImage::ImageRgba8(::image::RgbaImage::from_pixel(
        8,
        8,
        ::image::Rgba([255, 0, 0, 0]),
    ));
    let (mime, bytes) = image::encode_preview_image(&transparent, 1400).unwrap();
    assert_eq!(mime, "image/png");
    let decoded = ::image::load_from_memory(&bytes).unwrap();
    assert!(decoded.color().has_alpha());

    let opaque = ::image::DynamicImage::ImageRgb8(::image::RgbImage::from_pixel(
        8,
        8,
        ::image::Rgb([10, 120, 220]),
    ));
    let (mime, bytes) = image::encode_preview_image(&opaque, 1400).unwrap();
    assert_eq!(mime, "image/jpeg");
    let decoded = ::image::load_from_memory(&bytes).unwrap();
    assert_eq!(decoded.width(), 8);

    let url = image::data_url_from_encoded_bytes(&bytes, 64).unwrap();
    assert!(url.starts_with("data:image/jpeg;base64,"));
}

// ---------------------------------------------------------------------------
// Container metadata parsers
// ---------------------------------------------------------------------------

fn mp4_box(typ: &[u8; 4], payload: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    out.extend_from_slice(&((payload.len() + 8) as u32).to_be_bytes());
    out.extend_from_slice(typ);
    out.extend_from_slice(payload);
    out
}

#[test]
fn mp4_metadata_parser_reads_moov_after_mdat() {
    let mut mvhd = vec![0u8; 20];
    mvhd[12..16].copy_from_slice(&1000u32.to_be_bytes());
    mvhd[16..20].copy_from_slice(&5000u32.to_be_bytes());

    let mut tkhd = vec![0u8; 84];
    tkhd[76..80].copy_from_slice(&(1920u32 << 16).to_be_bytes());
    tkhd[80..84].copy_from_slice(&(1080u32 << 16).to_be_bytes());

    let mut hdlr = vec![0u8; 24];
    hdlr[8..12].copy_from_slice(b"vide");

    let mut mdhd = vec![0u8; 20];
    mdhd[12..16].copy_from_slice(&1000u32.to_be_bytes());
    mdhd[16..20].copy_from_slice(&5000u32.to_be_bytes());

    let mdia = [mp4_box(b"mdhd", &mdhd), mp4_box(b"hdlr", &hdlr)].concat();
    let trak = [mp4_box(b"tkhd", &tkhd), mp4_box(b"mdia", &mdia)].concat();
    let moov = [mp4_box(b"mvhd", &mvhd), mp4_box(b"trak", &trak)].concat();
    let ftyp = mp4_box(b"ftyp", b"isom\0\0\0\0isom");
    let mdat = mp4_box(b"mdat", &[0u8; 32]);
    let file = [ftyp, mdat, mp4_box(b"moov", &moov)].concat();

    let meta = parse_mp4(&mut Cursor::new(file)).unwrap();
    assert_eq!(meta.width, Some(1920));
    assert_eq!(meta.height, Some(1080));
    assert_eq!(meta.duration_ms, Some(5000));
}

fn ebml_id(id: u32) -> Vec<u8> {
    if id <= 0xFF {
        vec![id as u8]
    } else if id <= 0xFFFF {
        vec![(id >> 8) as u8, id as u8]
    } else if id <= 0xFF_FFFF {
        vec![(id >> 16) as u8, (id >> 8) as u8, id as u8]
    } else {
        vec![
            (id >> 24) as u8,
            (id >> 16) as u8,
            (id >> 8) as u8,
            id as u8,
        ]
    }
}

fn ebml_size(size: usize) -> Vec<u8> {
    if size < 0x7F {
        vec![0x80 | size as u8]
    } else {
        vec![
            0x10 | ((size >> 24) & 0x0F) as u8,
            (size >> 16) as u8,
            (size >> 8) as u8,
            size as u8,
        ]
    }
}

fn ebml(id: u32, payload: &[u8]) -> Vec<u8> {
    let mut out = ebml_id(id);
    out.extend(ebml_size(payload.len()));
    out.extend_from_slice(payload);
    out
}

#[test]
fn mkv_metadata_parser_reads_info_and_video_track() {
    let info = [
        ebml(0x2AD7B1, &[0x0F, 0x42, 0x40]), // TimestampScale = 1_000_000
        ebml(0x4489, &4000.0f64.to_be_bytes()),
    ]
    .concat();
    let video = [
        ebml(0xB0, &[0x05, 0x00]), // 1280
        ebml(0xBA, &[0x02, 0xD0]), // 720
    ]
    .concat();
    let track = ebml(0xAE, &ebml(0xE0, &video));
    let segment = ebml(
        0x1853_8067,
        &[ebml(0x1549_A966, &info), ebml(0x1654_AE6B, &track)].concat(),
    );
    let meta = parse_mkv(&mut Cursor::new(segment)).unwrap();
    assert_eq!(meta.width, Some(1280));
    assert_eq!(meta.height, Some(720));
    assert_eq!(meta.duration_ms, Some(4000));
}

fn avi_chunk(fourcc: &[u8; 4], payload: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    out.extend_from_slice(fourcc);
    out.extend_from_slice(&(payload.len() as u32).to_le_bytes());
    out.extend_from_slice(payload);
    if payload.len() % 2 == 1 {
        out.push(0);
    }
    out
}

#[test]
fn avi_metadata_parser_reads_main_header() {
    let mut avih = vec![0u8; 56];
    avih[0..4].copy_from_slice(&40_000u32.to_le_bytes());
    avih[16..20].copy_from_slice(&250u32.to_le_bytes());
    avih[32..36].copy_from_slice(&640u32.to_le_bytes());
    avih[36..40].copy_from_slice(&480u32.to_le_bytes());

    let mut strh = vec![0u8; 56];
    strh[0..4].copy_from_slice(b"vids");
    let mut strf = vec![0u8; 40];
    strf[4..8].copy_from_slice(&640i32.to_le_bytes());
    strf[8..12].copy_from_slice(&480i32.to_le_bytes());

    let strl_payload = [b"strl".as_slice(), &avi_chunk(b"strh", &strh), &avi_chunk(b"strf", &strf)].concat();
    let hdrl_payload = [b"hdrl".as_slice(), &avi_chunk(b"avih", &avih), &avi_chunk(b"LIST", &strl_payload)].concat();
    let body = [b"AVI ".as_slice(), &avi_chunk(b"LIST", &hdrl_payload)].concat();
    let mut riff = Vec::new();
    riff.extend_from_slice(b"RIFF");
    riff.extend_from_slice(&(body.len() as u32).to_le_bytes());
    riff.extend_from_slice(&body);

    let meta = parse_avi(&mut Cursor::new(riff)).unwrap();
    assert_eq!(meta.width, Some(640));
    assert_eq!(meta.height, Some(480));
    assert_eq!(meta.duration_ms, Some(10_000));
}

#[test]
fn preview_data_serializes_camel_case_fields() {
    let image = serde_json::to_value(PreviewData::Image {
        width: 10,
        height: 20,
        mime: "image/png".into(),
        data_url: "data:image/png;base64,AA==".into(),
    })
    .unwrap();
    assert_eq!(image["type"], "image");
    assert_eq!(image["dataUrl"], "data:image/png;base64,AA==");
    assert!(image.get("data_url").is_none());

    let pdf = serde_json::to_value(PreviewData::Pdf {
        page_count: 3,
        page_width: 595.0,
        page_height: 842.0,
        data_url: "data:image/png;base64,AA==".into(),
    })
    .unwrap();
    assert_eq!(pdf["pageCount"], 3);
    assert_eq!(pdf["pageWidth"], 595.0);
    assert!(pdf.get("page_count").is_none());

    let audio = serde_json::to_value(PreviewData::Audio {
        title: None,
        artist: None,
        album: None,
        duration_ms: Some(1000),
        bitrate_kbps: Some(128),
        sample_rate_hz: Some(44100),
        channels: Some(2),
        cover_data_url: None,
    })
    .unwrap();
    assert_eq!(audio["durationMs"], 1000);
    assert_eq!(audio["bitrateKbps"], 128);
    assert_eq!(audio["sampleRateHz"], 44100);
    assert_eq!(audio["coverDataUrl"], serde_json::Value::Null);
}
