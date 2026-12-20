//! PDF previews: rasterize the first page with the pure-Rust hayro renderer.

use std::fs::File;
use std::io::Read;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::path::Path;

use hayro::hayro_interpret::InterpreterSettings;
use hayro::hayro_syntax::Pdf;
use hayro::vello_cpu::color::palette::css::WHITE;
use hayro::{render, PixmapSettings, RenderCache, RenderSettings};

use super::image::data_url;
use super::{cancelled, map_io_error, PreviewData, QuickLookError};

const MAX_PDF_BYTES: u64 = 80 * 1024 * 1024;
const MAX_PAGE_EDGE: f32 = 1400.0;
const MAX_RENDER_PIXELS: f32 = 2_600_000.0;

fn corrupt(name: &str) -> QuickLookError {
    QuickLookError::new(
        "corrupt",
        format!("“{name}” could not be rendered. It may be damaged."),
    )
}

pub fn build(
    path: &Path,
    name: &str,
    cancel: &dyn Fn() -> bool,
) -> Result<PreviewData, QuickLookError> {
    let file = File::open(path).map_err(|error| map_io_error(&error, name))?;
    let mut bytes = Vec::new();
    file.take(MAX_PDF_BYTES + 1)
        .read_to_end(&mut bytes)
        .map_err(|error| map_io_error(&error, name))?;
    if bytes.len() as u64 > MAX_PDF_BYTES {
        return Err(QuickLookError::new(
            "too_large",
            format!("“{name}” is larger than 80 MB and cannot be previewed."),
        ));
    }
    if cancel() {
        return Err(cancelled());
    }

    let pdf = Pdf::new(bytes).map_err(|error| {
        let text = error.to_string();
        if text.contains("decrypt") {
            QuickLookError::new(
                "password_protected",
                format!("“{name}” is password-protected. Open it in a PDF reader to enter the password."),
            )
        } else {
            QuickLookError::new(
                "corrupt",
                format!("“{name}” is damaged or is not a valid PDF file."),
            )
        }
    })?;

    let page_count = pdf.pages().len();
    let Some(page) = pdf.pages().first() else {
        return Err(corrupt(name));
    };
    let (page_width, page_height) = page.render_dimensions();
    if !page_width.is_finite()
        || !page_height.is_finite()
        || page_width <= 0.0
        || page_height <= 0.0
    {
        return Err(corrupt(name));
    }

    // Render large enough for a crisp inline preview, but keep memory bounded.
    let mut scale = (MAX_PAGE_EDGE / page_width.max(page_height)).clamp(0.25, 2.0);
    let pixels = (page_width * scale) * (page_height * scale);
    if pixels > MAX_RENDER_PIXELS {
        scale *= (MAX_RENDER_PIXELS / pixels).sqrt();
    }
    if cancel() {
        return Err(cancelled());
    }

    // The renderer is pure Rust; guard against panics on malformed documents.
    let png = catch_unwind(AssertUnwindSafe(|| {
        let cache = RenderCache::new();
        let interpreter = InterpreterSettings::default();
        let settings = RenderSettings::default();
        let pixmap = render(
            page,
            &cache,
            &interpreter,
            &settings,
            &PixmapSettings {
                x_scale: scale,
                y_scale: scale,
                bg_color: WHITE,
            },
        );
        pixmap.into_png().ok()
    }))
    .map_err(|_| corrupt(name))?
    .ok_or_else(|| corrupt(name))?;

    if cancel() {
        return Err(cancelled());
    }

    Ok(PreviewData::Pdf {
        page_count,
        page_width: (page_width * 10.0).round() / 10.0,
        page_height: (page_height * 10.0).round() / 10.0,
        data_url: data_url("image/png", &png),
    })
}
