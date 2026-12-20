//! Small bounded LRU cache for generated previews.
//!
//! Entries are keyed by item path and carry a fingerprint built from the file
//! size and modification time. When a file changes, the old entry is dropped on
//! the next lookup instead of being served stale.

use std::collections::HashMap;

use super::{PreviewData, QuickLookPreview};

const MAX_ENTRIES: usize = 64;
const MAX_WEIGHT_BYTES: usize = 64 * 1024 * 1024;

struct Entry {
    fingerprint: String,
    preview: QuickLookPreview,
    weight: usize,
    last_used: u64,
}

pub struct PreviewCache {
    entries: HashMap<String, Entry>,
    total_weight: usize,
    tick: u64,
    max_entries: usize,
    max_weight: usize,
}

impl PreviewCache {
    pub fn new() -> Self {
        Self {
            entries: HashMap::new(),
            total_weight: 0,
            tick: 0,
            max_entries: MAX_ENTRIES,
            max_weight: MAX_WEIGHT_BYTES,
        }
    }

    pub fn get(&mut self, key: &str, fingerprint: &str) -> Option<QuickLookPreview> {
        match self.entries.get(key) {
            Some(entry) if entry.fingerprint == fingerprint => {
                self.tick += 1;
                let tick = self.tick;
                let entry = self.entries.get_mut(key)?;
                entry.last_used = tick;
                Some(entry.preview.clone())
            }
            Some(_) => {
                self.remove(key);
                None
            }
            None => None,
        }
    }

    pub fn insert(&mut self, key: String, fingerprint: String, preview: QuickLookPreview) {
        self.remove(&key);
        let weight = preview_weight(&preview);
        self.tick += 1;
        self.total_weight = self.total_weight.saturating_add(weight);
        self.entries.insert(
            key,
            Entry {
                fingerprint,
                preview,
                weight,
                last_used: self.tick,
            },
        );
        self.evict();
    }

    fn remove(&mut self, key: &str) {
        if let Some(entry) = self.entries.remove(key) {
            self.total_weight = self.total_weight.saturating_sub(entry.weight);
        }
    }

    fn evict(&mut self) {
        while self.entries.len() > self.max_entries || self.total_weight > self.max_weight {
            let oldest = self
                .entries
                .iter()
                .min_by_key(|(_, entry)| entry.last_used)
                .map(|(key, _)| key.clone());
            let Some(key) = oldest else { break };
            self.remove(&key);
        }
    }

    #[cfg(test)]
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    #[cfg(test)]
    pub fn with_limits(max_entries: usize, max_weight: usize) -> Self {
        let mut cache = Self::new();
        cache.max_entries = max_entries;
        cache.max_weight = max_weight;
        cache
    }
}

fn preview_weight(preview: &QuickLookPreview) -> usize {
    let data = match &preview.data {
        PreviewData::Image { data_url, .. } => data_url.len(),
        PreviewData::Pdf { data_url, .. } => data_url.len(),
        PreviewData::Video {
            thumbnail_data_url, ..
        } => thumbnail_data_url.as_ref().map(String::len).unwrap_or(0),
        PreviewData::Audio { cover_data_url, .. } => {
            cover_data_url.as_ref().map(String::len).unwrap_or(0)
        }
        PreviewData::Text { content, .. } => content.len(),
        PreviewData::Docx { paragraphs, .. } => paragraphs.iter().map(String::len).sum(),
        PreviewData::Folder { items, .. } => items.iter().map(|i| i.name.len() + 64).sum(),
        PreviewData::Unsupported => 0,
    };
    512 + data + preview.name.len() + preview.path.len()
}
