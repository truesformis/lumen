//! Text document previews with a strict read cap so huge files never stall the
//! interface or exhaust memory.

use std::fs::File;
use std::io::Read;
use std::path::Path;

use super::{map_io_error, PreviewData, QuickLookError};

const MAX_TEXT_BYTES: usize = 96 * 1024;
const MAX_TEXT_LINES: usize = 400;
const MAX_TEXT_CHARS: usize = 60_000;

pub fn language_for(ext: &str) -> &'static str {
    match ext {
        "json" => "json",
        "xml" => "xml",
        "yaml" | "yml" => "yaml",
        "md" => "markdown",
        "csv" => "csv",
        "log" => "log",
        _ => "text",
    }
}

pub(crate) fn decode_text(raw: &[u8]) -> String {
    if raw.len() >= 2 && raw[0] == 0xFF && raw[1] == 0xFE {
        let body = &raw[2..raw.len() - (raw.len() - 2) % 2];
        let units: Vec<u16> = body
            .chunks_exact(2)
            .map(|pair| u16::from_le_bytes([pair[0], pair[1]]))
            .collect();
        return String::from_utf16_lossy(&units);
    }
    if raw.len() >= 2 && raw[0] == 0xFE && raw[1] == 0xFF {
        let body = &raw[2..raw.len() - (raw.len() - 2) % 2];
        let units: Vec<u16> = body
            .chunks_exact(2)
            .map(|pair| u16::from_be_bytes([pair[0], pair[1]]))
            .collect();
        return String::from_utf16_lossy(&units);
    }
    let body = raw.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(raw);
    match std::str::from_utf8(body) {
        Ok(text) => text.to_string(),
        Err(error) => {
            // When the prefix cuts a multi-byte character, drop the incomplete
            // tail instead of showing a replacement glyph.
            let valid = &body[..error.valid_up_to()];
            match std::str::from_utf8(valid) {
                Ok(text) => text.to_string(),
                Err(_) => String::from_utf8_lossy(valid).into_owned(),
            }
        }
    }
}

pub fn build(
    path: &Path,
    ext: &str,
    name: &str,
    cancel: &dyn Fn() -> bool,
) -> Result<PreviewData, QuickLookError> {
    let mut file = File::open(path).map_err(|error| map_io_error(&error, name))?;
    let mut buffer = Vec::with_capacity(MAX_TEXT_BYTES + 1);
    file.by_ref()
        .take((MAX_TEXT_BYTES + 1) as u64)
        .read_to_end(&mut buffer)
        .map_err(|error| map_io_error(&error, name))?;
    if cancel() {
        return Err(super::cancelled());
    }

    let truncated_bytes = buffer.len() > MAX_TEXT_BYTES;
    if truncated_bytes {
        buffer.truncate(MAX_TEXT_BYTES);
    }

    let text = decode_text(&buffer).replace("\r\n", "\n").replace('\r', "\n");
    let mut lines: Vec<&str> = Vec::new();
    let mut chars = 0usize;
    let mut truncated = truncated_bytes;
    for line in text.split('\n') {
        if lines.len() >= MAX_TEXT_LINES || chars + line.len() + 1 > MAX_TEXT_CHARS {
            truncated = true;
            break;
        }
        chars += line.len() + 1;
        lines.push(line);
    }
    let lines_shown = lines.len();
    let content = lines.join("\n");

    Ok(PreviewData::Text {
        language: language_for(ext).to_string(),
        content,
        lines_shown,
        truncated,
    })
}
