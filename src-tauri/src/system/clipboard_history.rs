//! Clipboard capture and write-back for Clipboard History.
//!
//! This module only reads the clipboard and writes entries back on request.
//! It never emulates Ctrl+C or sends input, so the Milestone 6 file clipboard
//! (`CF_HDROP` + Preferred DropEffect) keeps working unchanged.

use std::path::Path;

use windows_sys::Win32::Foundation::{CloseHandle, GetLastError, GlobalFree, HANDLE};
use windows_sys::Win32::System::DataExchange::{
    CloseClipboard, EmptyClipboard, GetClipboardData, GetClipboardOwner, GetClipboardSequenceNumber,
    IsClipboardFormatAvailable, OpenClipboard, RegisterClipboardFormatW, SetClipboardData,
};
use windows_sys::Win32::System::Memory::{GlobalAlloc, GlobalLock, GlobalSize, GlobalUnlock, GMEM_MOVEABLE};
use windows_sys::Win32::System::Threading::{
    OpenProcess, QueryFullProcessImageNameW, PROCESS_QUERY_LIMITED_INFORMATION,
};
use windows_sys::Win32::UI::WindowsAndMessaging::GetWindowThreadProcessId;

const CF_UNICODETEXT: u32 = 13;
const CF_HDROP: u32 = 15;
const CF_DIB: u32 = 8;
const CF_DIBV5: u32 = 17;

const MAX_TEXT_BYTES: usize = 1024 * 1024;
const MAX_IMAGE_DIMENSION: i32 = 16384;
const MAX_IMAGE_PIXELS: i64 = 40_000_000;
const MAX_STORED_DIMENSION: u32 = 1280;
const MAX_DIB_BYTES: usize = 160 * 1024 * 1024;

/// One captured clipboard payload.
#[derive(Debug, Clone)]
pub enum CapturedContent {
    Text(String),
    Image {
        png: Vec<u8>,
        width: u32,
        height: u32,
    },
    Files(Vec<String>),
}

#[derive(Debug, Clone)]
pub struct ClipboardSnapshot {
    /// `None` when the clipboard has no supported content or the entry is
    /// marked sensitive by the application that copied it.
    pub content: Option<CapturedContent>,
    /// Lower-case executable name of the clipboard owner (for example
    /// `keepass.exe`), when Windows can identify it.
    pub source_app: String,
    /// True when password managers or Windows mark the entry as private.
    pub sensitive: bool,
}

fn wide_null(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(std::iter::once(0)).collect()
}

fn read_u32(bytes: &[u8], offset: usize) -> u32 {
    u32::from_le_bytes([
        bytes[offset],
        bytes[offset + 1],
        bytes[offset + 2],
        bytes[offset + 3],
    ])
}

fn read_i32(bytes: &[u8], offset: usize) -> i32 {
    i32::from_le_bytes([
        bytes[offset],
        bytes[offset + 1],
        bytes[offset + 2],
        bytes[offset + 3],
    ])
}

fn read_u16(bytes: &[u8], offset: usize) -> u16 {
    u16::from_le_bytes([bytes[offset], bytes[offset + 1]])
}

/// Current clipboard change counter. Polling this is cheap and does not open
/// the clipboard.
pub fn clipboard_sequence() -> u32 {
    unsafe { GetClipboardSequenceNumber() }
}

unsafe fn open_clipboard_retry() -> Result<(), String> {
    for _ in 0..25 {
        if OpenClipboard(std::ptr::null_mut()) != 0 {
            return Ok(());
        }
        std::thread::sleep(std::time::Duration::from_millis(30));
    }
    Err(format!(
        "The clipboard is busy (error {}).",
        GetLastError()
    ))
}

unsafe fn registered_format(name: &str) -> Option<u32> {
    let wide = wide_null(name);
    let id = RegisterClipboardFormatW(wide.as_ptr());
    if id == 0 {
        None
    } else {
        Some(id)
    }
}

unsafe fn format_present(format: u32) -> bool {
    IsClipboardFormatAvailable(format) != 0
}

/// Read a DWORD clipboard format (used by Windows' clipboard opt-out flags).
unsafe fn read_format_dword(format: u32) -> Option<u32> {
    if !format_present(format) {
        return None;
    }
    let handle = GetClipboardData(format);
    if handle.is_null() {
        return None;
    }
    let ptr = GlobalLock(handle) as *const u8;
    if ptr.is_null() {
        return None;
    }
    let size = GlobalSize(handle);
    let value = if size >= 4 {
        Some(std::slice::from_raw_parts(ptr, 4))
            .map(|slice| read_u32(slice, 0))
    } else {
        None
    };
    GlobalUnlock(handle);
    value
}

/// Password managers and Windows use these formats to tell clipboard
/// monitors not to keep the content. When any is present the entry is skipped.
unsafe fn clipboard_is_sensitive() -> bool {
    for name in [
        "ExcludeClipboardContentFromMonitorProcessing",
        "Clipboard Viewer Ignore",
    ] {
        if let Some(format) = registered_format(name) {
            if format_present(format) {
                return true;
            }
        }
    }
    if let Some(format) = registered_format("CanIncludeInClipboardHistory") {
        if let Some(flag) = read_format_dword(format) {
            if flag == 0 {
                return true;
            }
        }
    }
    false
}

unsafe fn read_hglobal_bytes(handle: HANDLE, max_bytes: usize) -> Option<Vec<u8>> {
    if handle.is_null() {
        return None;
    }
    let ptr = GlobalLock(handle) as *const u8;
    if ptr.is_null() {
        return None;
    }
    let size = GlobalSize(handle);
    let bytes = if size == 0 || size > max_bytes {
        None
    } else {
        Some(std::slice::from_raw_parts(ptr, size).to_vec())
    };
    GlobalUnlock(handle);
    bytes
}

unsafe fn read_clipboard_text() -> Option<String> {
    if !format_present(CF_UNICODETEXT) {
        return None;
    }
    let handle = GetClipboardData(CF_UNICODETEXT);
    let bytes = read_hglobal_bytes(handle, MAX_TEXT_BYTES + 2)?;
    let mut units: Vec<u16> = Vec::with_capacity(bytes.len() / 2);
    for chunk in bytes.chunks_exact(2) {
        let unit = u16::from_le_bytes([chunk[0], chunk[1]]);
        if unit == 0 {
            break;
        }
        units.push(unit);
    }
    if units.is_empty() {
        return None;
    }
    let text = String::from_utf16_lossy(&units);
    if text.trim().is_empty() {
        return None;
    }
    Some(text)
}

unsafe fn read_clipboard_files() -> Option<Vec<String>> {
    if !format_present(CF_HDROP) {
        return None;
    }
    let handle = GetClipboardData(CF_HDROP);
    let bytes = read_hglobal_bytes(handle, 4 * 1024 * 1024)?;
    if bytes.len() < 20 {
        return None;
    }
    let p_files = read_u32(&bytes, 0) as usize;
    let f_wide = read_u32(&bytes, 16) as i32;
    if f_wide == 0 || p_files < 20 || p_files >= bytes.len() {
        return None;
    }
    let mut paths: Vec<String> = Vec::new();
    let mut current: Vec<u16> = Vec::new();
    for chunk in bytes[p_files..].chunks_exact(2) {
        let unit = u16::from_le_bytes([chunk[0], chunk[1]]);
        if unit == 0 {
            if current.is_empty() {
                break;
            }
            let path = String::from_utf16_lossy(&current);
            if !path.is_empty() && paths.len() < 200 {
                paths.push(path);
            }
            current.clear();
        } else {
            current.push(unit);
        }
    }
    if paths.is_empty() {
        None
    } else {
        Some(paths)
    }
}

fn extract_channel(pixel: u32, mask: u32) -> u8 {
    if mask == 0 {
        return 0;
    }
    let shift = mask.trailing_zeros();
    let max = (mask >> shift) as u64;
    if max == 0 {
        return 0;
    }
    let value = ((pixel as u64) & (mask as u64)) >> shift;
    (((value * 255 + max / 2) / max).min(255)) as u8
}

fn encode_png(image: &image::RgbaImage) -> Option<Vec<u8>> {
    let (width, height) = image.dimensions();
    let mut out: Vec<u8> = Vec::new();
    {
        let mut encoder = png::Encoder::new(&mut out, width, height);
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        let mut writer = encoder.write_header().ok()?;
        writer.write_image_data(image.as_raw()).ok()?;
    }
    Some(out)
}

/// Decode a Windows DIB (CF_DIB / CF_DIBV5) into an RGBA image.
/// Supports uncompressed 24-bit and 32-bit bitmaps, plus 32-bit bitfields.
fn dib_to_rgba(bytes: &[u8]) -> Option<image::RgbaImage> {
    if bytes.len() < 40 {
        return None;
    }
    let header_size = read_u32(bytes, 0) as usize;
    if header_size < 40 || header_size > bytes.len() {
        return None;
    }
    let width = read_i32(bytes, 4);
    let height = read_i32(bytes, 8);
    let planes = read_u16(bytes, 12);
    let bit_count = read_u16(bytes, 14);
    let compression = read_u32(bytes, 16);
    if planes != 1 || width <= 0 || height == 0 {
        return None;
    }
    let w = width;
    let h = height.abs();
    if w > MAX_IMAGE_DIMENSION || h > MAX_IMAGE_DIMENSION || (w as i64) * (h as i64) > MAX_IMAGE_PIXELS {
        return None;
    }
    let w_usize = w as usize;
    let h_usize = h as usize;

    let (offset, stride, bpp, masks): (usize, usize, usize, Option<(u32, u32, u32, u32)>) =
        match (bit_count, compression) {
            (24, 0) => {
                let stride = ((w_usize * 3 + 3) / 4) * 4;
                (header_size, stride, 3, None)
            }
            (32, 0) => {
                let stride = w_usize * 4;
                (header_size, stride, 4, None)
            }
            (32, 3) => {
                if header_size >= 56 && bytes.len() >= 56 {
                    let masks = (
                        read_u32(bytes, 40),
                        read_u32(bytes, 44),
                        read_u32(bytes, 48),
                        read_u32(bytes, 52),
                    );
                    (header_size, w_usize * 4, 4, Some(masks))
                } else if header_size == 40 && bytes.len() >= 52 {
                    let masks = (
                        read_u32(bytes, 40),
                        read_u32(bytes, 44),
                        read_u32(bytes, 48),
                        0,
                    );
                    (52, w_usize * 4, 4, Some(masks))
                } else {
                    return None;
                }
            }
            (32, 6) => {
                if header_size >= 56 && bytes.len() >= 56 {
                    let masks = (
                        read_u32(bytes, 40),
                        read_u32(bytes, 44),
                        read_u32(bytes, 48),
                        read_u32(bytes, 52),
                    );
                    (header_size, w_usize * 4, 4, Some(masks))
                } else if header_size == 40 && bytes.len() >= 56 {
                    let masks = (
                        read_u32(bytes, 40),
                        read_u32(bytes, 44),
                        read_u32(bytes, 48),
                        read_u32(bytes, 52),
                    );
                    (56, w_usize * 4, 4, Some(masks))
                } else {
                    return None;
                }
            }
            _ => return None,
        };

    if stride.checked_mul(h_usize)?.checked_add(offset)? > bytes.len() {
        return None;
    }

    let bottom_up = height > 0;
    let mut rgba = vec![0u8; w_usize * h_usize * 4];
    for y in 0..h_usize {
        let src_y = if bottom_up { h_usize - 1 - y } else { y };
        let row = &bytes[offset + src_y * stride..offset + src_y * stride + stride];
        let dst = &mut rgba[y * w_usize * 4..(y + 1) * w_usize * 4];
        for x in 0..w_usize {
            let (r, g, b, a) = match (bpp, masks) {
                (3, _) => {
                    let i = x * 3;
                    (
                        row[i + 2],
                        row[i + 1],
                        row[i],
                        255u8,
                    )
                }
                (4, None) => {
                    let i = x * 4;
                    (row[i + 2], row[i + 1], row[i], 255u8)
                }
                (4, Some((mr, mg, mb, ma))) => {
                    let i = x * 4;
                    let pixel = read_u32(row, i);
                    let r = extract_channel(pixel, mr);
                    let g = extract_channel(pixel, mg);
                    let b = extract_channel(pixel, mb);
                    let a = if ma == 0 {
                        255
                    } else {
                        extract_channel(pixel, ma)
                    };
                    (r, g, b, a)
                }
                _ => return None,
            };
            let o = x * 4;
            dst[o] = r;
            dst[o + 1] = g;
            dst[o + 2] = b;
            dst[o + 3] = a;
        }
    }
    Some(image::RgbaImage::from_raw(w as u32, h as u32, rgba)?)
}

fn downscale(image: image::RgbaImage) -> image::RgbaImage {
    let (w, h) = image.dimensions();
    let longest = w.max(h);
    if longest <= MAX_STORED_DIMENSION {
        return image;
    }
    let scale = MAX_STORED_DIMENSION as f64 / longest as f64;
    let nw = ((w as f64 * scale).round() as u32).max(1);
    let nh = ((h as f64 * scale).round() as u32).max(1);
    image::imageops::resize(&image, nw, nh, image::imageops::FilterType::Triangle)
}

unsafe fn read_clipboard_image() -> Option<(Vec<u8>, u32, u32)> {
    let format = if format_present(CF_DIBV5) {
        CF_DIBV5
    } else if format_present(CF_DIB) {
        CF_DIB
    } else {
        return None;
    };
    let handle = GetClipboardData(format);
    let bytes = read_hglobal_bytes(handle, MAX_DIB_BYTES)?;
    let rgba = dib_to_rgba(&bytes)?;
    let rgba = downscale(rgba);
    let (width, height) = rgba.dimensions();
    let png = encode_png(&rgba)?;
    if png.len() > 12 * 1024 * 1024 {
        return None;
    }
    Some((png, width, height))
}

unsafe fn clipboard_owner_app() -> String {
    let owner = GetClipboardOwner();
    if owner.is_null() {
        return String::new();
    }
    let mut pid: u32 = 0;
    GetWindowThreadProcessId(owner, &mut pid);
    if pid == 0 {
        return String::new();
    }
    let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
    if process.is_null() {
        return String::new();
    }
    let mut buffer = [0u16; 1024];
    let mut len = buffer.len() as u32;
    let ok = QueryFullProcessImageNameW(process, 0, buffer.as_mut_ptr(), &mut len);
    CloseHandle(process);
    if ok == 0 || len == 0 {
        return String::new();
    }
    let full = String::from_utf16_lossy(&buffer[..len as usize]);
    Path::new(&full)
        .file_name()
        .map(|name| name.to_string_lossy().to_lowercase())
        .unwrap_or_default()
}

/// Read the current clipboard once. The clipboard is opened a single time so
/// the captured content and the sensitivity flags belong to the same entry.
pub fn read_clipboard_snapshot() -> ClipboardSnapshot {
    unsafe {
        let source_app = clipboard_owner_app();
        if open_clipboard_retry().is_err() {
            return ClipboardSnapshot {
                content: None,
                source_app,
                sensitive: false,
            };
        }
        let sensitive = clipboard_is_sensitive();
        let content = if sensitive {
            None
        } else if let Some(files) = read_clipboard_files() {
            Some(CapturedContent::Files(files))
        } else if let Some((png, width, height)) = read_clipboard_image() {
            Some(CapturedContent::Image { png, width, height })
        } else {
            read_clipboard_text().map(CapturedContent::Text)
        };
        CloseClipboard();
        ClipboardSnapshot {
            content,
            source_app,
            sensitive,
        }
    }
}

unsafe fn write_clipboard_entry(format: u32, bytes: &[u8]) -> Result<(), String> {
    let handle = GlobalAlloc(GMEM_MOVEABLE, bytes.len().max(1));
    if handle.is_null() {
        return Err("Could not allocate clipboard memory.".into());
    }
    let ptr = GlobalLock(handle) as *mut u8;
    if ptr.is_null() {
        GlobalFree(handle);
        return Err("Could not lock clipboard memory.".into());
    }
    if !bytes.is_empty() {
        std::ptr::copy_nonoverlapping(bytes.as_ptr(), ptr, bytes.len());
    }
    GlobalUnlock(handle);
    if SetClipboardData(format, handle).is_null() {
        GlobalFree(handle);
        return Err("Could not write to the clipboard.".into());
    }
    Ok(())
}

unsafe fn write_clipboard_entries(entries: &[(u32, Vec<u8>)]) -> Result<(), String> {
    open_clipboard_retry()?;
    let result = (|| -> Result<(), String> {
        let _ = EmptyClipboard();
        for (format, bytes) in entries {
            write_clipboard_entry(*format, bytes)?;
        }
        Ok(())
    })();
    CloseClipboard();
    result
}

/// Put a stored PNG image back on the clipboard as CF_DIB (for classic desktop
/// apps) and as PNG (for browsers and modern apps).
pub fn write_png_to_clipboard(png_bytes: &[u8]) -> Result<(), String> {
    let decoded = image::load_from_memory_with_format(png_bytes, image::ImageFormat::Png)
        .map_err(|_| "The stored image could not be read.".to_string())?;
    let rgba = decoded.to_rgba8();
    let (width, height) = rgba.dimensions();
    if width == 0 || height == 0 || width > MAX_IMAGE_DIMENSION as u32 || height > MAX_IMAGE_DIMENSION as u32 {
        return Err("The image is too large for the clipboard.".into());
    }
    let pixel_bytes = (width as usize)
        .checked_mul(height as usize)
        .and_then(|n| n.checked_mul(4))
        .ok_or_else(|| "The image is too large for the clipboard.".to_string())?;
    let mut dib = vec![0u8; 40 + pixel_bytes];
    let header = &mut dib[..40];
    header[0..4].copy_from_slice(&40u32.to_le_bytes());
    header[4..8].copy_from_slice(&(width as i32).to_le_bytes());
    header[8..12].copy_from_slice(&(height as i32).to_le_bytes());
    header[12..14].copy_from_slice(&1u16.to_le_bytes());
    header[14..16].copy_from_slice(&32u16.to_le_bytes());
    header[20..24].copy_from_slice(&(pixel_bytes as u32).to_le_bytes());
    let src = rgba.as_raw();
    for y in 0..height as usize {
        let src_row = (height as usize - 1 - y) * width as usize * 4;
        let dst_row = 40 + y * width as usize * 4;
        for x in 0..width as usize {
            let s = src_row + x * 4;
            let d = dst_row + x * 4;
            dib[d] = src[s + 2];
            dib[d + 1] = src[s + 1];
            dib[d + 2] = src[s];
            dib[d + 3] = src[s + 3];
        }
    }
    let png_name = wide_null("PNG");
    let png_format = unsafe { RegisterClipboardFormatW(png_name.as_ptr()) };
    let mut entries = vec![(CF_DIB, dib)];
    if png_format != 0 {
        entries.push((png_format, png_bytes.to_vec()));
    }
    unsafe { write_clipboard_entries(&entries) }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn make_dib_24(width: i32, height: i32, pixels: &[(u8, u8, u8)], bottom_up: bool) -> Vec<u8> {
        let w = width as usize;
        let h = height.abs() as usize;
        let stride = ((w * 3 + 3) / 4) * 4;
        let mut bytes = vec![0u8; 40 + stride * h];
        bytes[0..4].copy_from_slice(&40u32.to_le_bytes());
        bytes[4..8].copy_from_slice(&width.to_le_bytes());
        bytes[8..12].copy_from_slice(&height.to_le_bytes());
        bytes[12..14].copy_from_slice(&1u16.to_le_bytes());
        bytes[14..16].copy_from_slice(&24u16.to_le_bytes());
        for y in 0..h {
            let sy = if bottom_up { h - 1 - y } else { y };
            for x in 0..w {
                let (r, g, b) = pixels[sy * w + x];
                let o = 40 + y * stride + x * 3;
                bytes[o] = b;
                bytes[o + 1] = g;
                bytes[o + 2] = r;
            }
        }
        bytes
    }

    #[test]
    fn decodes_24_bit_dib_bottom_up_and_top_down() {
        let pixels = [(255, 0, 0), (0, 255, 0), (0, 0, 255), (255, 255, 255)];
        for bottom_up in [true, false] {
            let height = if bottom_up { 2 } else { -2 };
            let dib = make_dib_24(2, height, &pixels, bottom_up);
            let img = dib_to_rgba(&dib).expect("dib should decode");
            assert_eq!(img.dimensions(), (2, 2));
            assert_eq!(img.get_pixel(0, 0).0, [255, 0, 0, 255]);
            assert_eq!(img.get_pixel(1, 0).0, [0, 255, 0, 255]);
            assert_eq!(img.get_pixel(0, 1).0, [0, 0, 255, 255]);
        }
        let top_down = make_dib_24(2, -2, &pixels, false);
        let img = dib_to_rgba(&top_down).expect("top-down dib should decode");
        assert_eq!(img.get_pixel(0, 0).0, [255, 0, 0, 255]);
    }

    #[test]
    fn decodes_32_bit_bitfields_with_alpha() {
        // 56-byte V4 header (4 bitfield masks included) + 1 pixel.
        let mut dib = vec![0u8; 60];
        dib[0..4].copy_from_slice(&56u32.to_le_bytes());
        dib[4..8].copy_from_slice(&1i32.to_le_bytes());
        dib[8..12].copy_from_slice(&1i32.to_le_bytes());
        dib[12..14].copy_from_slice(&1u16.to_le_bytes());
        dib[14..16].copy_from_slice(&32u16.to_le_bytes());
        dib[16..20].copy_from_slice(&3u32.to_le_bytes());
        dib[40..44].copy_from_slice(&0x00FF0000u32.to_le_bytes());
        dib[44..48].copy_from_slice(&0x0000FF00u32.to_le_bytes());
        dib[48..52].copy_from_slice(&0x000000FFu32.to_le_bytes());
        dib[52..56].copy_from_slice(&0xFF000000u32.to_le_bytes());
        // Pixel 0x80FF4020: A=0x80, R=0xFF, G=0x40, B=0x20 (BGRA in memory).
        dib[56..60].copy_from_slice(&0x80FF4020u32.to_le_bytes());
        let img = dib_to_rgba(&dib).expect("bitfields dib should decode");
        assert_eq!(img.get_pixel(0, 0).0, [255, 64, 32, 128]);
    }

    #[test]
    fn rejects_truncated_and_unsupported_dibs() {
        assert!(dib_to_rgba(&[0u8; 12]).is_none());
        let mut dib = make_dib_24(4, 4, &vec![(1, 2, 3); 16], true);
        dib.truncate(60);
        assert!(dib_to_rgba(&dib).is_none());
        let mut invalid = make_dib_24(2, 2, &vec![(0, 0, 0); 4], true);
        invalid[14..16].copy_from_slice(&8u16.to_le_bytes());
        assert!(dib_to_rgba(&invalid).is_none());
    }

    #[test]
    fn downscales_large_images_and_keeps_png_roundtrip() {
        let img = image::RgbaImage::from_pixel(2560, 1280, image::Rgba([10, 20, 30, 255]));
        let scaled = downscale(img);
        assert_eq!(scaled.dimensions(), (1280, 640));
        let png = encode_png(&scaled).expect("png encodes");
        let decoded = image::load_from_memory_with_format(&png, image::ImageFormat::Png)
            .expect("png decodes")
            .to_rgba8();
        assert_eq!(decoded.get_pixel(0, 0).0, [10, 20, 30, 255]);
    }
}
