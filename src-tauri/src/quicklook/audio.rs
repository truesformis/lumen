//! Audio previews: tags, technical properties and embedded cover art via lofty.

use std::fs::File;
use std::path::Path;

use lofty::file::{AudioFile, TaggedFileExt};
use lofty::probe::Probe;
use lofty::tag::Accessor;

use super::image::data_url_from_encoded_bytes;
use super::{cancelled, map_io_error, PreviewData, QuickLookError};

const MAX_COVER_BYTES: usize = 3 * 1024 * 1024;

fn clean(value: Option<std::borrow::Cow<'_, str>>) -> Option<String> {
    value
        .map(|text| text.trim().to_string())
        .filter(|text| !text.is_empty())
}

pub fn build(
    path: &Path,
    name: &str,
    cancel: &dyn Fn() -> bool,
) -> Result<PreviewData, QuickLookError> {
    // Open first so permission errors map to clear messages.
    File::open(path).map_err(|error| map_io_error(&error, name))?;
    if cancel() {
        return Err(cancelled());
    }

    let unreadable = || {
        QuickLookError::new(
            "corrupt",
            format!("“{name}” could not be read as audio. It may be damaged or use an unsupported codec."),
        )
    };
    let tagged = Probe::open(path)
        .map_err(|_| unreadable())?
        .read()
        .map_err(|_| unreadable())?;
    if cancel() {
        return Err(cancelled());
    }

    let properties = tagged.properties();
    let duration = properties.duration();
    let duration_ms = if duration.is_zero() {
        None
    } else {
        Some(duration.as_millis().min(u64::MAX as u128) as u64)
    };
    let bitrate_kbps = properties
        .audio_bitrate()
        .or_else(|| properties.overall_bitrate())
        .filter(|value| *value > 0);
    let sample_rate_hz = properties.sample_rate().filter(|value| *value > 0);
    let channels = properties.channels().filter(|value| *value > 0);

    let tag = tagged.primary_tag().or_else(|| tagged.first_tag());
    let (title, artist, album, cover_data_url) = match tag {
        Some(tag) => {
            let cover = tag
                .pictures()
                .iter()
                .filter(|picture| {
                    let len = picture.data().len();
                    len > 32 && len <= MAX_COVER_BYTES
                })
                .find_map(|picture| data_url_from_encoded_bytes(picture.data(), 360));
            (
                clean(tag.title()),
                clean(tag.artist()),
                clean(tag.album()),
                cover,
            )
        }
        None => (None, None, None, None),
    };

    Ok(PreviewData::Audio {
        title,
        artist,
        album,
        duration_ms,
        bitrate_kbps,
        sample_rate_hz,
        channels,
        cover_data_url,
    })
}
