//! Video previews. Container headers are parsed directly for duration and
//! resolution; the first frame comes from the Windows shell thumbnail provider
//! when a codec is available. Parsing failures leave fields empty instead of
//! failing the whole preview.

use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::Path;

use super::{cancelled, map_io_error, PreviewData, QuickLookError};

#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub(crate) struct VideoMeta {
    pub width: Option<u32>,
    pub height: Option<u32>,
    pub duration_ms: Option<u64>,
}

fn be_u32(buf: &[u8], offset: usize) -> Option<u32> {
    let slice = buf.get(offset..offset + 4)?;
    Some(u32::from_be_bytes(slice.try_into().ok()?))
}

fn be_u64(buf: &[u8], offset: usize) -> Option<u64> {
    let slice = buf.get(offset..offset + 8)?;
    Some(u64::from_be_bytes(slice.try_into().ok()?))
}

fn le_u32(buf: &[u8], offset: usize) -> Option<u32> {
    let slice = buf.get(offset..offset + 4)?;
    Some(u32::from_le_bytes(slice.try_into().ok()?))
}

fn le_i32(buf: &[u8], offset: usize) -> Option<i32> {
    le_u32(buf, offset).map(|value| value as i32)
}

fn read_be_uint(slice: &[u8]) -> Option<u64> {
    if slice.is_empty() || slice.len() > 8 {
        return None;
    }
    let mut value = 0u64;
    for &byte in slice {
        value = (value << 8) | byte as u64;
    }
    Some(value)
}

// ---------------------------------------------------------------------------
// ISO BMFF (MP4 / MOV)
// ---------------------------------------------------------------------------

fn for_each_box<'a>(buf: &'a [u8], mut visit: impl FnMut(&[u8; 4], &'a [u8])) {
    let mut pos = 0usize;
    while pos + 8 <= buf.len() {
        let Some(size32) = be_u32(buf, pos) else { break };
        let Ok(typ) = <[u8; 4]>::try_from(&buf[pos + 4..pos + 8]) else {
            break;
        };
        let (declared, header_len) = if size32 == 1 {
            let Some(size64) = be_u64(buf, pos + 8) else {
                break;
            };
            (size64, 16usize)
        } else if size32 == 0 {
            ((buf.len() - pos) as u64, 8usize)
        } else {
            (size32 as u64, 8usize)
        };
        if declared < header_len as u64 {
            break;
        }
        let Some(size) = usize::try_from(declared).ok() else {
            break;
        };
        let Some(end) = pos.checked_add(size).filter(|&end| end <= buf.len()) else {
            break;
        };
        visit(&typ, &buf[pos + header_len..end]);
        pos = end;
    }
}

fn find_box<'a>(buf: &'a [u8], name: &[u8; 4]) -> Option<&'a [u8]> {
    let mut found = None;
    for_each_box(buf, |typ, payload| {
        if found.is_none() && typ == name {
            found = Some(payload);
        }
    });
    found
}

/// mvhd / mdhd share the same timescale and duration layout.
fn parse_time_header(payload: &[u8]) -> Option<(u64, u64)> {
    let version = *payload.first()?;
    if version == 1 {
        if payload.len() < 32 {
            return None;
        }
        Some((be_u32(payload, 20)? as u64, be_u64(payload, 24)?))
    } else {
        if payload.len() < 20 {
            return None;
        }
        Some((be_u32(payload, 12)? as u64, be_u32(payload, 16)? as u64))
    }
}

fn parse_tkhd_dims(payload: &[u8]) -> Option<(u32, u32)> {
    if payload.len() < 8 {
        return None;
    }
    let width = be_u32(payload, payload.len() - 8)? >> 16;
    let height = be_u32(payload, payload.len() - 4)? >> 16;
    Some((width, height))
}

fn parse_moov(moov: &[u8]) -> VideoMeta {
    let mut meta = VideoMeta::default();
    if let Some(mvhd) = find_box(moov, b"mvhd") {
        if let Some((timescale, duration)) = parse_time_header(mvhd) {
            if timescale > 0 && duration > 0 {
                meta.duration_ms = Some(((duration as u128 * 1000) / timescale as u128) as u64);
            }
        }
    }

    let mut video_dims: Option<(u32, u32)> = None;
    let mut track_duration: Option<u64> = None;
    for_each_box(moov, |typ, payload| {
        if typ != b"trak" || video_dims.is_some() {
            return;
        }
        let dims = find_box(payload, b"tkhd").and_then(parse_tkhd_dims);
        let mut is_video = false;
        let mut track_time = None;
        if let Some(mdia) = find_box(payload, b"mdia") {
            if let Some(hdlr) = find_box(mdia, b"hdlr") {
                if hdlr.get(8..12) == Some(b"vide".as_slice()) {
                    is_video = true;
                }
            }
            if let Some(mdhd) = find_box(mdia, b"mdhd") {
                track_time = parse_time_header(mdhd);
            }
        }
        if is_video {
            if let Some((width, height)) = dims {
                if width > 0 && height > 0 {
                    video_dims = Some((width, height));
                }
            }
            if meta.duration_ms.is_none() {
                if let Some((timescale, duration)) = track_time {
                    if timescale > 0 && duration > 0 {
                        track_duration =
                            Some(((duration as u128 * 1000) / timescale as u128) as u64);
                    }
                }
            }
        }
    });

    if let Some((width, height)) = video_dims {
        meta.width = Some(width);
        meta.height = Some(height);
    }
    if meta.duration_ms.is_none() {
        meta.duration_ms = track_duration;
    }
    meta
}

pub(crate) fn parse_mp4<R: Read + Seek>(reader: &mut R) -> Option<VideoMeta> {
    let file_len = reader.seek(SeekFrom::End(0)).ok()?;
    let mut pos = 0u64;
    while pos + 8 <= file_len {
        reader.seek(SeekFrom::Start(pos)).ok()?;
        let mut header = [0u8; 16];
        reader.read_exact(&mut header[..8]).ok()?;
        let size32 = u32::from_be_bytes(header[0..4].try_into().ok()?);
        let typ: [u8; 4] = header[4..8].try_into().ok()?;
        let (size, header_len) = if size32 == 1 {
            reader.read_exact(&mut header[8..16]).ok()?;
            (u64::from_be_bytes(header[8..16].try_into().ok()?), 16u64)
        } else if size32 == 0 {
            (file_len - pos, 8u64)
        } else {
            (size32 as u64, 8u64)
        };
        if size < header_len {
            break;
        }
        if &typ == b"moov" {
            let payload_len = (size - header_len).min(64 * 1024 * 1024) as usize;
            let mut payload = vec![0u8; payload_len];
            reader.read_exact(&mut payload).ok()?;
            return Some(parse_moov(&payload));
        }
        pos = pos.checked_add(size)?;
    }
    None
}

// ---------------------------------------------------------------------------
// Matroska / WebM (EBML)
// ---------------------------------------------------------------------------

#[derive(Default)]
struct MkvState {
    timestamp_scale: u64,
    duration: Option<f64>,
    width: Option<u32>,
    height: Option<u32>,
}

fn read_vint_id(data: &[u8]) -> Option<(u64, usize)> {
    let first = *data.first()?;
    if first == 0 {
        return None;
    }
    let len = first.leading_zeros() as usize + 1;
    if len > 4 || data.len() < len {
        return None;
    }
    let mut value = 0u64;
    for &byte in &data[..len] {
        value = (value << 8) | byte as u64;
    }
    Some((value, len))
}

/// Returns `(size, length)`; `size == None` means "unknown size".
fn read_vint_size(data: &[u8]) -> Option<(Option<u64>, usize)> {
    let first = *data.first()?;
    if first == 0 {
        return None;
    }
    let len = first.leading_zeros() as usize + 1;
    if len > 8 || data.len() < len {
        return None;
    }
    let mut value: u64 = if len == 8 {
        0
    } else {
        (first & (0xFFu8 >> len)) as u64
    };
    for &byte in &data[1..len] {
        value = (value << 8) | byte as u64;
    }
    let all_ones = if len == 8 {
        value == 0x00FF_FFFF_FFFF_FFFF
    } else {
        value == (1u64 << (7 * len)) - 1
    };
    Some((if all_ones { None } else { Some(value) }, len))
}

fn scan_ebml(data: &[u8], mut pos: usize, end: usize, depth: usize, state: &mut MkvState) {
    if depth > 6 {
        return;
    }
    while pos < end {
        let Some((id, id_len)) = read_vint_id(&data[pos..end]) else {
            break;
        };
        pos += id_len;
        let Some((size, size_len)) = read_vint_size(&data[pos..end]) else {
            break;
        };
        pos += size_len;
        let payload_start = pos;
        let payload_end = match size {
            Some(size) => {
                let Some(end_pos) = usize::try_from(size)
                    .ok()
                    .and_then(|size| payload_start.checked_add(size))
                    .map(|end_pos| end_pos.min(end))
                else {
                    break;
                };
                if end_pos < payload_start {
                    break;
                }
                end_pos
            }
            None => end,
        };
        match id {
            // Segment, Info, Tracks, TrackEntry, Video
            0x1853_8067 | 0x1549_A966 | 0x1654_AE6B | 0xAE | 0xE0 => {
                scan_ebml(data, payload_start, payload_end, depth + 1, state);
            }
            0x2AD7_B1 => {
                if let Some(value) = read_be_uint(&data[payload_start..payload_end]) {
                    if value > 0 {
                        state.timestamp_scale = value;
                    }
                }
            }
            0x4489 => {
                let slice = &data[payload_start..payload_end];
                if slice.len() == 4 {
                    let bytes: [u8; 4] = slice.try_into().unwrap_or([0; 4]);
                    state.duration = Some(f32::from_be_bytes(bytes) as f64);
                } else if slice.len() == 8 {
                    let mut bytes = [0u8; 8];
                    bytes.copy_from_slice(slice);
                    state.duration = Some(f64::from_be_bytes(bytes));
                }
            }
            0xB0 => {
                if let Some(value) = read_be_uint(&data[payload_start..payload_end]) {
                    state.width = Some(value.min(u32::MAX as u64) as u32);
                }
            }
            0xBA => {
                if let Some(value) = read_be_uint(&data[payload_start..payload_end]) {
                    state.height = Some(value.min(u32::MAX as u64) as u32);
                }
            }
            // Cluster: metadata sits before the clusters; stop before reading media data.
            0x1F43_B675 => return,
            _ => {}
        }
        if size.is_none() {
            break;
        }
        pos = payload_end;
    }
}

pub(crate) fn parse_mkv<R: Read + Seek>(reader: &mut R) -> Option<VideoMeta> {
    let file_len = reader.seek(SeekFrom::End(0)).ok()?;
    let cap = file_len.min(8 * 1024 * 1024) as usize;
    reader.seek(SeekFrom::Start(0)).ok()?;
    let mut data = vec![0u8; cap];
    reader.read_exact(&mut data).ok()?;
    let mut state = MkvState::default();
    scan_ebml(&data, 0, data.len(), 0, &mut state);
    let scale = if state.timestamp_scale == 0 {
        1_000_000
    } else {
        state.timestamp_scale
    };
    let duration_ms = state
        .duration
        .filter(|value| value.is_finite() && *value > 0.0)
        .map(|value| (value * scale as f64 / 1_000_000.0).round() as u64);
    Some(VideoMeta {
        width: state.width,
        height: state.height,
        duration_ms,
    })
}

// ---------------------------------------------------------------------------
// AVI (RIFF)
// ---------------------------------------------------------------------------

#[derive(Default)]
struct AviState {
    micro_sec_per_frame: u32,
    total_frames: u32,
    width: Option<u32>,
    height: Option<u32>,
    scale: u32,
    rate: u32,
    length: u32,
    video_strl: bool,
}

fn walk_avi(data: &[u8], start: usize, end: usize, depth: usize, state: &mut AviState) {
    if depth > 5 {
        return;
    }
    let mut pos = start;
    while pos + 8 <= end {
        let fourcc = &data[pos..pos + 4];
        let Some(size) = le_u32(data, pos + 4) else {
            break;
        };
        let payload_start = pos + 8;
        let Some(payload_end) = payload_start
            .checked_add(size as usize)
            .map(|value| value.min(end))
        else {
            break;
        };
        if fourcc == b"LIST" && payload_end >= payload_start + 4 {
            let list_type = &data[payload_start..payload_start + 4];
            if list_type == b"hdrl" {
                walk_avi(data, payload_start + 4, payload_end, depth + 1, state);
            } else if list_type == b"strl" {
                let previous = state.video_strl;
                state.video_strl = false;
                walk_avi(data, payload_start + 4, payload_end, depth + 1, state);
                state.video_strl = previous;
            }
        } else if fourcc == b"avih" {
            state.micro_sec_per_frame = le_u32(data, payload_start).unwrap_or(0);
            state.total_frames = le_u32(data, payload_start + 16).unwrap_or(0);
            let width = le_u32(data, payload_start + 32).unwrap_or(0);
            let height = le_u32(data, payload_start + 36).unwrap_or(0);
            if width > 0 && height > 0 {
                state.width = Some(width);
                state.height = Some(height);
            }
        } else if fourcc == b"strh" {
            if data.get(payload_start..payload_start + 4) == Some(b"vids".as_slice()) {
                state.video_strl = true;
                state.scale = le_u32(data, payload_start + 20).unwrap_or(0);
                state.rate = le_u32(data, payload_start + 24).unwrap_or(0);
                state.length = le_u32(data, payload_start + 32).unwrap_or(0);
            }
        } else if fourcc == b"strf" && state.video_strl {
            if let (Some(width), Some(height)) = (
                le_i32(data, payload_start + 4),
                le_i32(data, payload_start + 8),
            ) {
                if width > 0 && height != 0 {
                    state.width = Some(width as u32);
                    state.height = Some(height.unsigned_abs());
                }
            }
        }
        let advance = size as usize + (size as usize & 1);
        let Some(next) = payload_start.checked_add(advance) else {
            break;
        };
        if next <= pos || next > end {
            break;
        }
        pos = next;
    }
}

pub(crate) fn parse_avi<R: Read + Seek>(reader: &mut R) -> Option<VideoMeta> {
    let file_len = reader.seek(SeekFrom::End(0)).ok()?;
    let cap = file_len.min(4 * 1024 * 1024) as usize;
    reader.seek(SeekFrom::Start(0)).ok()?;
    let mut data = vec![0u8; cap];
    reader.read_exact(&mut data).ok()?;
    if data.len() < 12 || &data[0..4] != b"RIFF" || &data[8..12] != b"AVI " {
        return None;
    }
    let mut state = AviState::default();
    walk_avi(&data, 12, data.len(), 0, &mut state);
    let duration_ms = if state.total_frames > 0 && state.micro_sec_per_frame > 0 {
        Some((state.total_frames as u64 * state.micro_sec_per_frame as u64) / 1000)
    } else if state.scale > 0 && state.rate > 0 && state.length > 0 {
        Some((state.length as u64 * state.scale as u64 * 1000) / state.rate as u64)
    } else {
        None
    };
    Some(VideoMeta {
        width: state.width,
        height: state.height,
        duration_ms,
    })
}

// ---------------------------------------------------------------------------
// Entry point
// ---------------------------------------------------------------------------

pub fn build(
    path: &Path,
    ext: &str,
    name: &str,
    cancel: &dyn Fn() -> bool,
) -> Result<PreviewData, QuickLookError> {
    let mut file = File::open(path).map_err(|error| map_io_error(&error, name))?;
    let meta = match ext {
        "mp4" | "mov" | "m4v" => parse_mp4(&mut file),
        "mkv" | "webm" => parse_mkv(&mut file),
        "avi" => parse_avi(&mut file),
        _ => None,
    }
    .unwrap_or_default();
    if cancel() {
        return Err(cancelled());
    }

    let thumbnail_data_url = super::windows_thumb::thumbnail(path).and_then(|(width, height, rgba)| {
        let image = image::RgbaImage::from_raw(width, height, rgba)?;
        let image = image::DynamicImage::ImageRgba8(image);
        let (mime, bytes) = super::image::encode_preview_image(&image, 960).ok()?;
        Some(super::image::data_url(mime, &bytes))
    });
    if cancel() {
        return Err(cancelled());
    }

    Ok(PreviewData::Video {
        width: meta.width,
        height: meta.height,
        duration_ms: meta.duration_ms,
        thumbnail_data_url,
    })
}
