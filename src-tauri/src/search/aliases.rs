//! Maintainable application alias table.
//!
//! Add a `(query alias, canonical application name)` pair here to teach the
//! launcher a new shorthand. Discovery also stores per-app aliases in SQLite
//! (localized names, registry names, built-in abbreviations), so this table
//! only needs small, well-known shortcuts rather than a large app list.

pub const APP_ALIASES: &[(&str, &str)] = &[
    ("vs code", "visual studio code"),
    ("vscode", "visual studio code"),
    ("chrome", "google chrome"),
    ("edge", "microsoft edge"),
    ("unity", "unity hub"),
    ("calc", "calculator"),
];

/// Normalize a query phrase or alias for comparison (lowercase, punctuation
/// and repeated spaces collapsed).
pub fn normalize_phrase(text: &str) -> String {
    text.to_lowercase()
        .split(|c: char| !c.is_alphanumeric())
        .filter(|part| !part.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
}

/// Canonical names for all alias-table entries that match the whole query
/// phrase. Keeping this lookup phrase-based lets multi-word aliases such as
/// "vs code" work while partial typing still uses normal name matching.
pub fn static_alias_targets(phrase: &str) -> Vec<&'static str> {
    let key = normalize_phrase(phrase);
    if key.is_empty() {
        return Vec::new();
    }
    APP_ALIASES
        .iter()
        .filter(|(alias, _)| normalize_phrase(alias) == key)
        .map(|(_, target)| *target)
        .collect()
}
