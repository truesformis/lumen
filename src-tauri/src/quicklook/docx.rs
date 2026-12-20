//! DOCX previews: read the opening paragraphs from `word/document.xml` inside
//! the ZIP container. Complex layout and styling are intentionally ignored.

use std::fs::File;
use std::io::{BufReader, Read};
use std::path::Path;

use zip::ZipArchive;

use super::{cancelled, map_io_error, PreviewData, QuickLookError};

const MAX_XML_BYTES: usize = 8 * 1024 * 1024;
const MAX_PARAGRAPHS: usize = 240;
const MAX_CHARS: usize = 36_000;

fn corrupt(name: &str) -> QuickLookError {
    QuickLookError::new(
        "corrupt",
        format!("“{name}” could not be opened. It may be damaged or not a Word document."),
    )
}

pub fn build(
    path: &Path,
    name: &str,
    cancel: &dyn Fn() -> bool,
) -> Result<PreviewData, QuickLookError> {
    let file = File::open(path).map_err(|error| map_io_error(&error, name))?;
    let mut archive = ZipArchive::new(BufReader::new(file)).map_err(|_| corrupt(name))?;
    let mut document = archive
        .by_name("word/document.xml")
        .map_err(|_| corrupt(name))?;

    let mut bytes = Vec::new();
    document
        .by_ref()
        .take((MAX_XML_BYTES + 1) as u64)
        .read_to_end(&mut bytes)
        .map_err(|_| corrupt(name))?;
    let xml_truncated = bytes.len() > MAX_XML_BYTES;
    if xml_truncated {
        bytes.truncate(MAX_XML_BYTES);
    }
    if cancel() {
        return Err(cancelled());
    }

    let xml = String::from_utf8_lossy(&bytes);
    let (paragraphs, text_truncated) = extract_paragraphs(&xml, cancel)?;
    Ok(PreviewData::Docx {
        paragraphs,
        truncated: xml_truncated || text_truncated,
    })
}

fn append_decoded(out: &mut String, raw: &str) {
    let mut rest = raw;
    while let Some(amp) = rest.find('&') {
        out.push_str(&rest[..amp]);
        let after = &rest[amp..];
        let entity = after
            .find(';')
            .filter(|&semi| semi <= 12)
            .map(|semi| (&after[1..semi], semi + 1));
        let decoded = entity.and_then(|(name, consumed)| {
            let ch = match name {
                "amp" => Some('&'),
                "lt" => Some('<'),
                "gt" => Some('>'),
                "quot" => Some('"'),
                "apos" => Some('\''),
                _ if name.starts_with("#x") || name.starts_with("#X") => {
                    u32::from_str_radix(&name[2..], 16).ok().and_then(char::from_u32)
                }
                _ if name.starts_with('#') => {
                    name[1..].parse::<u32>().ok().and_then(char::from_u32)
                }
                _ => None,
            };
            ch.map(|ch| (ch, consumed))
        });
        if let Some((ch, consumed)) = decoded {
            out.push(ch);
            rest = &after[consumed..];
        } else {
            out.push('&');
            rest = &after[1..];
        }
    }
    out.push_str(rest);
}

pub(crate) fn extract_paragraphs(
    xml: &str,
    cancel: &dyn Fn() -> bool,
) -> Result<(Vec<String>, bool), QuickLookError> {
    extract_paragraphs_limited(xml, MAX_PARAGRAPHS, MAX_CHARS, cancel)
}

/// Paragraph extraction with caller-provided caps, shared by Quick Look (small
/// preview window) and the full-text index (larger document budget).
pub(crate) fn extract_paragraphs_limited(
    xml: &str,
    max_paragraphs: usize,
    max_chars: usize,
    cancel: &dyn Fn() -> bool,
) -> Result<(Vec<String>, bool), QuickLookError> {
    let mut paragraphs: Vec<String> = Vec::new();
    let mut current = String::new();
    let mut in_text = false;
    let mut total_chars = 0usize;
    let mut truncated = false;
    let mut i = 0usize;

    while i < xml.len() {
        if !xml.is_char_boundary(i) {
            i += 1;
            continue;
        }
        if xml.as_bytes()[i] == b'<' {
            let rest = &xml[i..];
            if rest.starts_with("<!--") {
                match rest[4..].find("-->") {
                    Some(end) => {
                        i += 4 + end + 3;
                        continue;
                    }
                    None => break,
                }
            }
            if rest.starts_with("<![CDATA[") {
                match rest[9..].find("]]>") {
                    Some(end) => {
                        if in_text {
                            current.push_str(&rest[9..9 + end]);
                        }
                        i += 9 + end + 3;
                        continue;
                    }
                    None => break,
                }
            }
            let Some(rel_end) = rest[1..].find('>') else {
                break;
            };
            let end = i + 1 + rel_end;
            let content = &xml[i + 1..end];
            let closing = content.starts_with('/');
            let self_closing = content.trim_end().ends_with('/');
            let tag_name = content
                .trim_start_matches('/')
                .trim_end()
                .trim_end_matches('/')
                .split_whitespace()
                .next()
                .unwrap_or("");
            let local = tag_name.rsplit(':').next().unwrap_or(tag_name);

            match local {
                "t" => in_text = !closing && !self_closing,
                "tab" if !closing => current.push('\t'),
                "br" | "cr" if !closing => current.push('\n'),
                "p" if closing => {
                    let paragraph = current.trim_end().to_string();
                    current.clear();
                    in_text = false;
                    if !paragraph.is_empty() {
                        if paragraphs.len() >= max_paragraphs
                            || total_chars + paragraph.len() > max_chars
                        {
                            truncated = true;
                            return finish(paragraphs, truncated);
                        }
                        total_chars += paragraph.len() + 1;
                        paragraphs.push(paragraph);
                        if paragraphs.len() % 20 == 0 && cancel() {
                            return Err(cancelled());
                        }
                    }
                }
                _ => {}
            }
            i = end + 1;
        } else {
            let next = xml[i..].find('<').map(|n| i + n).unwrap_or(xml.len());
            if in_text {
                append_decoded(&mut current, &xml[i..next]);
            }
            i = next;
        }
    }

    let tail = current.trim_end().to_string();
    if !tail.is_empty() {
        if paragraphs.len() >= max_paragraphs || total_chars + tail.len() > max_chars {
            truncated = true;
        } else {
            paragraphs.push(tail);
        }
    }
    finish(paragraphs, truncated)
}

fn finish(
    paragraphs: Vec<String>,
    truncated: bool,
) -> Result<(Vec<String>, bool), QuickLookError> {
    Ok((paragraphs, truncated))
}
