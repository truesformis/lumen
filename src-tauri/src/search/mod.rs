//! Search engine: query parsing, candidate retrieval and ranking.

pub mod aliases;
pub mod dates;
pub mod duplicates;
pub mod engine;
pub mod query_parser;
pub mod ranking;
#[cfg(test)]
mod content_tests;
#[cfg(test)]
mod tests;

use serde::Serialize;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SearchResultItem {
    pub id: String,
    pub kind: String,
    pub title: String,
    pub subtitle: String,
    pub meta: String,
    pub target: String,
    pub app_id: Option<i64>,
    pub app_icon: Option<String>,
    pub can_elevate: bool,
    pub path: Option<String>,
    /// `Some("content")` when the query matched inside the document body
    /// rather than in its name; `None` for filename matches.
    pub match_source: Option<String>,
    /// Short plain-text excerpt around the body match (content matches only).
    pub excerpt: Option<String>,
    /// File size in bytes (files only).
    pub size: Option<i64>,
    /// Last modification time, Unix seconds (files and folders).
    pub modified: Option<i64>,
    /// Creation time, Unix seconds (files and folders).
    pub created: Option<i64>,
    /// Whether the file has the Windows hidden attribute.
    pub hidden: bool,
    /// Why the result matched: exact, prefix, token, name, folder, content,
    /// filter or application.
    pub match_reason: Option<String>,
}
