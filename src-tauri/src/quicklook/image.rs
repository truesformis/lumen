//! Image previews: decode once, fit to a preview-friendly size and encode as a
//! compact data URL. Transparent images stay PNG; opaque images become JPEG.

use std::fs::File;
use std::io::{BufReader, Cursor};
use std::path::Path;

use base64::Engine as _;
use image::codecs::jpeg::JpegEncoder;
use image::imageops::FilterType;
use image::{DynamicImage, ExtendedColorType, ImageEncoder, ImageFormat, ImageReader};

use super::{cancelled, map_io_error, PreviewData, QuickLookError};

/// Largest edge kept for the encoded preview sent to the webview.
const MAX_PREVIEW_EDGE: u32 = 1400;
/// Decoding guard against decompression bombs (~400 MB RGBA).
const MAX_DECODE_PIXELS: u64 = 100_000_000;
const JPEG_QUALITY: u8 = 86;

pub fn data_url(mime: &str, bytes: &[u8]) -> String {
    format!(
        "data:{mime};base64,{}",
        base64::engine::general_purpose::STANDARD.encode(bytes)
    )
}

pub(crate) fn encode_preview_image(
    image: &DynamicImage,
    max_edge: u32,
) -> Result<(&'static str, Vec<u8>), image::ImageError> {
    let resized;
    let img = if image.width() > max_edge || image.height() > max_edge {
        let ratio = max_edge as f32 / image.width().max(image.height()) as f32;
        let width = ((image.width() as f32 * ratio).round() as u32).max(1);
        let height = ((image.height() as f32 * ratio).round() as u32).max(1);
        resized = image.resize(width, height, FilterType::Lanczos3);
        &resized
    } else {
        image
    };

    if img.color().has_alpha() {
        let rgba = img.to_rgba8();
        if rgba.pixels().any(|pixel| pixel.0[3] < 250) {
            let mut out = Vec::new();
            rgba.write_to(&mut Cursor::new(&mut out), ImageFormat::Png)?;
            return Ok(("image/png", out));
        }
    }

    let rgb = img.to_rgb8();
    let mut out = Vec::new();
    let encoder = JpegEncoder::new_with_quality(&mut out, JPEG_QUALITY);
    encoder.write_image(
        rgb.as_raw(),
        rgb.width(),
        rgb.height(),
        ExtendedColorType::Rgb8,
    )?;
    Ok(("image/jpeg", out))
}

/// Decode an image stored in memory (for example embedded audio art) and turn
/// it into a small preview data URL. Any failure simply means "no artwork".
pub fn data_url_from_encoded_bytes(bytes: &[u8], max_edge: u32) -> Option<String> {
    let image = image::load_from_memory(bytes).ok()?;
    if (image.width() as u64).saturating_mul(image.height() as u64) > MAX_DECODE_PIXELS {
        return None;
    }
    let (mime, out) = encode_preview_image(&image, max_edge).ok()?;
    Some(data_url(mime, &out))
}

fn corrupt(name: &str) -> QuickLookError {
    QuickLookError::new(
        "corrupt",
        format!("“{name}” could not be decoded as an image."),
    )
}

fn open_reader(path: &Path, name: &str) -> Result<ImageReader<BufReader<File>>, QuickLookError> {
    let file = File::open(path).map_err(|error| map_io_error(&error, name))?;
    ImageReader::new(BufReader::new(file))
        .with_guessed_format()
        .map_err(|_| corrupt(name))
}

pub fn build(
    path: &Path,
    name: &str,
    cancel: &dyn Fn() -> bool,
) -> Result<PreviewData, QuickLookError> {
    let (width, height) = open_reader(path, name)?
        .into_dimensions()
        .map_err(|_| corrupt(name))?;
    if width == 0 || height == 0 {
        return Err(corrupt(name));
    }
    if (width as u64).saturating_mul(height as u64) > MAX_DECODE_PIXELS {
        return Err(QuickLookError::new(
            "too_large",
            format!("“{name}” is too large to decode safely."),
        ));
    }
    if cancel() {
        return Err(cancelled());
    }

    let image = open_reader(path, name)?
        .decode()
        .map_err(|_| corrupt(name))?;
    if cancel() {
        return Err(cancelled());
    }

    let (mime, bytes) = encode_preview_image(&image, MAX_PREVIEW_EDGE).map_err(|_| corrupt(name))?;
    Ok(PreviewData::Image {
        width,
        height,
        mime: mime.to_string(),
        data_url: data_url(mime, &bytes),
    })
}
