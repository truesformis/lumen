//! Integrated web search.
//!
//! Providers:
//! - Wikipedia (default): official MediaWiki REST search API, free, no key.
//! - Brave Search: official Brave Search API, paid plan with $5 monthly credit
//!   and a user-supplied API key stored only in the local database.
//!
//! Results come only from the selected provider. They are cached in SQLite for
//! a short time so typing does not cause a network request per keystroke.

use std::collections::HashMap;
use std::sync::Mutex;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};

use crate::database::{settings, Database};
use crate::smart::languages::{detect_language, Lang};
use crate::system;

pub const MAX_RESULTS: usize = 6;
pub const CACHE_TTL_SECS: i64 = 600;
pub const STALE_CACHE_MAX_AGE_SECS: i64 = 7 * 24 * 3600;
const MIN_REQUEST_INTERVAL: Duration = Duration::from_millis(650);

const KEY_ENABLED: &str = "web.enabled";
const KEY_PROVIDER: &str = "web.provider";
const KEY_LANGUAGE: &str = "web.language";
/// Older builds stored the Brave key as plain text. It is migrated to DPAPI at
/// startup and on first read; the legacy key is deleted after migration.
const KEY_API_KEY_LEGACY: &str = "web.brave_api_key";
const KEY_API_KEY_PROTECTED: &str = "web.brave_api_key_protected";

pub const PROVIDER_WIKIPEDIA: &str = "wikipedia";
pub const PROVIDER_BRAVE: &str = "brave";

fn unix_now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WebProviderInfo {
    pub id: String,
    pub label: String,
    pub requires_key: bool,
    pub description: String,
    pub pricing: String,
    pub setup_url: String,
    pub free: bool,
}

pub fn providers() -> Vec<WebProviderInfo> {
    vec![
        WebProviderInfo {
            id: PROVIDER_WIKIPEDIA.to_string(),
            label: "Wikipedia".to_string(),
            requires_key: false,
            description: "Searches Wikipedia through its official REST search API. No account or API key. Results use the detected query language (English, Italian, German) or the language you choose.".to_string(),
            pricing: "Free · no API key · official Wikimedia API".to_string(),
            setup_url: "https://www.mediawiki.org/wiki/API:REST_API".to_string(),
            free: true,
        },
        WebProviderInfo {
            id: PROVIDER_BRAVE.to_string(),
            label: "Brave Search".to_string(),
            requires_key: true,
            description: "Searches the whole web through the official Brave Search API with title, snippet, domain, favicon and thumbnail when the API returns them.".to_string(),
            pricing: "Paid, with a monthly credit: $5 per 1,000 requests; every plan includes $5 of free credit each month (about 1,000 searches). A credit card is required to activate the plan.".to_string(),
            setup_url: "https://api-dashboard.search.brave.com/register".to_string(),
            free: false,
        },
    ]
}

fn provider_label(provider: &str) -> &'static str {
    match provider {
        PROVIDER_BRAVE => "Brave Search",
        _ => "Wikipedia",
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WebSettings {
    pub enabled: bool,
    pub provider: String,
    /// "auto", "en", "it" or "de"
    pub language: String,
    /// True when a Brave Search API key is stored. The key is never sent back
    /// to the interface and never written to source control.
    pub has_api_key: bool,
    /// Number of cached web queries stored locally.
    pub cached_queries: i64,
    pub providers: Vec<WebProviderInfo>,
}

/// Migrate a legacy plain-text Brave key to Windows DPAPI protection.
/// Returns true when a key was migrated. A migration failure keeps the old
/// value so the user does not lose the key.
pub fn migrate_legacy_api_key(conn: &Connection) -> bool {
    let Some(legacy) = settings::get(conn, KEY_API_KEY_LEGACY) else {
        return false;
    };
    let trimmed = legacy.trim();
    if trimmed.is_empty() {
        let _ = settings::delete(conn, KEY_API_KEY_LEGACY);
        return false;
    }
    match system::secret::protect(trimmed) {
        Ok(protected) => {
            if settings::set(conn, KEY_API_KEY_PROTECTED, &protected).is_ok() {
                let _ = settings::delete(conn, KEY_API_KEY_LEGACY);
                crate::elog!("lumen: Brave API key migrated to Windows DPAPI protection");
                true
            } else {
                false
            }
        }
        Err(error) => {
            crate::elog!("lumen: could not protect the Brave API key: {error}");
            false
        }
    }
}

pub fn load_settings(conn: &Connection) -> WebSettings {
    let provider = settings::get(conn, KEY_PROVIDER)
        .filter(|p| p == PROVIDER_WIKIPEDIA || p == PROVIDER_BRAVE)
        .unwrap_or_else(|| PROVIDER_WIKIPEDIA.to_string());
    let language = settings::get(conn, KEY_LANGUAGE)
        .filter(|l| l == "auto" || Lang::from_code(l).is_some())
        .unwrap_or_else(|| "auto".to_string());
    let has_api_key = settings::get(conn, KEY_API_KEY_PROTECTED)
        .map(|key| !key.trim().is_empty())
        .unwrap_or(false)
        || settings::get(conn, KEY_API_KEY_LEGACY)
            .map(|key| !key.trim().is_empty())
            .unwrap_or(false);
    WebSettings {
        enabled: settings::get_bool(conn, KEY_ENABLED, true),
        provider,
        language,
        has_api_key,
        cached_queries: cached_query_count(conn),
        providers: providers(),
    }
}

pub fn save_settings(
    conn: &Connection,
    enabled: bool,
    provider: &str,
    language: &str,
) -> Result<(), String> {
    if provider != PROVIDER_WIKIPEDIA && provider != PROVIDER_BRAVE {
        return Err("Unknown web search provider.".into());
    }
    let language = language.trim().to_lowercase();
    if language != "auto" && !matches!(language.as_str(), "en" | "it" | "de") {
        return Err("Unknown web search language.".into());
    }
    settings::set_bool(conn, KEY_ENABLED, enabled)?;
    settings::set(conn, KEY_PROVIDER, provider)?;
    settings::set(conn, KEY_LANGUAGE, &language)?;
    Ok(())
}

/// Store or remove the Brave Search API key. New keys are encrypted with
/// Windows DPAPI (current-user scope); the plaintext key is never stored.
pub fn set_api_key(conn: &Connection, api_key: Option<&str>) -> Result<(), String> {
    match api_key.map(|key| key.trim()) {
        Some(key) if !key.is_empty() => {
            if key.len() > 512 || key.chars().any(|c| c.is_control()) {
                return Err("The API key is not valid.".into());
            }
            let protected = system::secret::protect(key)?;
            settings::set(conn, KEY_API_KEY_PROTECTED, &protected)?;
            // Remove any old plaintext copy only after the protected key is saved.
            let _ = settings::delete(conn, KEY_API_KEY_LEGACY);
            Ok(())
        }
        _ => {
            settings::delete(conn, KEY_API_KEY_PROTECTED)?;
            settings::delete(conn, KEY_API_KEY_LEGACY)
        }
    }
}

fn api_key(conn: &Connection) -> String {
    if let Some(protected) = settings::get(conn, KEY_API_KEY_PROTECTED) {
        if !protected.trim().is_empty() {
            match system::secret::unprotect(&protected) {
                Ok(plain) => return plain,
                Err(error) => {
                    crate::elog!("lumen: could not unlock the Brave API key: {error}");
                    return String::new();
                }
            }
        }
    }
    // Legacy plain-text key (migrated lazily if DPAPI becomes available).
    settings::get(conn, KEY_API_KEY_LEGACY).unwrap_or_default()
}

/// Delete every cached web search result and return how many rows were removed.
pub fn clear_cache(conn: &Connection) -> Result<i64, String> {
    conn.execute("DELETE FROM web_search_cache", [])
        .map(|count| count as i64)
        .map_err(|error| format!("Could not clear the web search cache: {error}"))
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct WebResult {
    pub id: String,
    pub title: String,
    pub url: String,
    pub description: String,
    pub domain: String,
    pub favicon_url: Option<String>,
    pub thumbnail_url: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WebSearchResponse {
    /// "ok", "disabled", "needs_key" or "error".
    pub status: String,
    pub message: Option<String>,
    pub provider: String,
    pub provider_label: String,
    pub results: Vec<WebResult>,
    pub fetched_at: Option<i64>,
    /// True when results come from the local cache instead of a fresh request.
    pub cached: bool,
    pub language: String,
}

pub struct WebShared {
    request_lock: Mutex<Option<Instant>>,
}

impl WebShared {
    pub fn new() -> Self {
        Self {
            request_lock: Mutex::new(None),
        }
    }
}

// ---------------------------------------------------------------------------
// Text helpers
// ---------------------------------------------------------------------------

/// Convert an HTML fragment (for example a Wikipedia excerpt with
/// `<span class="searchmatch">`) to plain text and decode common entities.
pub fn html_to_text(input: &str) -> String {
    let mut without_tags = String::with_capacity(input.len());
    let mut in_tag = false;
    for ch in input.chars() {
        match ch {
            '<' => in_tag = true,
            '>' => in_tag = false,
            _ if !in_tag => without_tags.push(ch),
            _ => {}
        }
    }
    let decoded = decode_entities(&without_tags);
    decoded.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn decode_entities(input: &str) -> String {
    let chars: Vec<char> = input.chars().collect();
    let mut out = String::with_capacity(input.len());
    let mut i = 0;
    while i < chars.len() {
        if chars[i] == '&' {
            let mut end = i + 1;
            while end < chars.len() && end - i <= 10 && chars[end] != ';' && chars[end] != '&' {
                end += 1;
            }
            if end < chars.len() && chars[end] == ';' {
                let entity: String = chars[i + 1..end].iter().collect();
                let replacement = match entity.as_str() {
                    "amp" => Some('&'),
                    "lt" => Some('<'),
                    "gt" => Some('>'),
                    "quot" => Some('"'),
                    "apos" | "#039" | "#39" => Some('\''),
                    "nbsp" => Some(' '),
                    "ndash" => Some('–'),
                    "mdash" => Some('—'),
                    "hellip" => Some('…'),
                    "lsquo" => Some('‘'),
                    "rsquo" => Some('’'),
                    "ldquo" => Some('“'),
                    "rdquo" => Some('”'),
                    _ => {
                        if let Some(hex) = entity.strip_prefix("#x").or_else(|| entity.strip_prefix("#X")) {
                            u32::from_str_radix(hex, 16).ok().and_then(char::from_u32)
                        } else if let Some(dec) = entity.strip_prefix('#') {
                            dec.parse::<u32>().ok().and_then(char::from_u32)
                        } else {
                            None
                        }
                    }
                };
                if let Some(ch) = replacement {
                    out.push(ch);
                    i = end + 1;
                    continue;
                }
            }
        }
        out.push(chars[i]);
        i += 1;
    }
    out
}

/// Percent-encode a query string for a URL (RFC 3986 unreserved characters
/// stay as they are).
pub fn percent_encode(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for byte in input.as_bytes() {
        let ch = *byte as char;
        if ch.is_ascii_alphanumeric() || matches!(ch, '-' | '_' | '.' | '~') {
            out.push(ch);
        } else {
            out.push_str(&format!("%{byte:02X}"));
        }
    }
    out
}

pub fn domain_of(url: &str) -> String {
    let rest = url
        .strip_prefix("https://")
        .or_else(|| url.strip_prefix("http://"))
        .unwrap_or(url);
    let host = rest
        .split(['/', '?', '#'])
        .next()
        .unwrap_or("")
        .rsplit('@')
        .next()
        .unwrap_or("")
        .split(':')
        .next()
        .unwrap_or("");
    host.trim_start_matches("www.").to_lowercase()
}

fn normalize_protocol_relative(url: &str) -> Option<String> {
    let trimmed = url.trim();
    if trimmed.is_empty() {
        return None;
    }
    if let Some(rest) = trimmed.strip_prefix("//") {
        Some(format!("https://{rest}"))
    } else if trimmed.starts_with("https://") || trimmed.starts_with("http://") {
        Some(trimmed.to_string())
    } else {
        None
    }
}

// ---------------------------------------------------------------------------
// Providers
// ---------------------------------------------------------------------------

struct ProviderError {
    status: &'static str,
    message: String,
}

impl ProviderError {
    fn error(message: impl Into<String>) -> Self {
        Self {
            status: "error",
            message: message.into(),
        }
    }
}

fn resolve_language(setting: &str, query: &str) -> Lang {
    if setting != "auto" {
        if let Some(lang) = Lang::from_code(setting) {
            return lang;
        }
    }
    detect_language(query).unwrap_or(Lang::En)
}

/// Parse the Wikipedia REST search response.
pub fn parse_wikipedia_response(body: &[u8], lang: Lang) -> Result<Vec<WebResult>, String> {
    let value: serde_json::Value =
        serde_json::from_slice(body).map_err(|_| "Wikipedia returned an invalid response.".to_string())?;
    let pages = value
        .get("pages")
        .and_then(|p| p.as_array())
        .ok_or_else(|| "Wikipedia returned an invalid response.".to_string())?;
    let code = lang.code();
    let favicon = format!("https://{code}.wikipedia.org/static/favicon/wikipedia.ico");
    let mut results: Vec<WebResult> = Vec::new();
    for page in pages {
        let Some(object) = page.as_object() else {
            continue;
        };
        let title = object.get("title").and_then(|v| v.as_str()).unwrap_or("").trim();
        let key = object.get("key").and_then(|v| v.as_str()).unwrap_or("").trim();
        if title.is_empty() || key.is_empty() {
            continue;
        }
        let id = object
            .get("id")
            .map(|v| v.as_i64().map(|n| n.to_string()).unwrap_or_default())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| key.to_string());
        let excerpt = object.get("excerpt").and_then(|v| v.as_str()).unwrap_or("");
        let description = object.get("description").and_then(|v| v.as_str()).unwrap_or("");
        let excerpt_text = html_to_text(excerpt);
        let description_text = html_to_text(description);
        let snippet = if !excerpt_text.is_empty() {
            if !description_text.is_empty() && !excerpt_text.to_lowercase().starts_with(&description_text.to_lowercase()) {
                format!("{description_text} — {excerpt_text}")
            } else {
                excerpt_text
            }
        } else {
            description_text
        };
        let thumbnail_url = object
            .get("thumbnail")
            .and_then(|t| t.get("url"))
            .and_then(|u| u.as_str())
            .and_then(normalize_protocol_relative);
        results.push(WebResult {
            id: format!("wiki-{id}"),
            title: title.to_string(),
            url: format!("https://{code}.wikipedia.org/wiki/{}", percent_encode(key)),
            description: snippet,
            domain: format!("{code}.wikipedia.org"),
            favicon_url: Some(favicon.clone()),
            thumbnail_url,
        });
        if results.len() >= MAX_RESULTS {
            break;
        }
    }
    Ok(results)
}

fn fetch_wikipedia(query: &str, lang: Lang) -> Result<Vec<WebResult>, ProviderError> {
    let url = format!(
        "https://{}.wikipedia.org/w/rest.php/v1/search/page?q={}&limit={MAX_RESULTS}",
        lang.code(),
        percent_encode(query)
    );
    let response = system::http_get(
        &url,
        &[
            ("Accept", "application/json"),
            ("User-Agent", "Lumen/0.1 (Windows desktop launcher; local web search)"),
        ],
        2 * 1024 * 1024,
    )
    .map_err(|_| ProviderError::error("Web search failed. Check your internet connection."))?;
    if response.status != 200 {
        return Err(ProviderError::error(format!(
            "Wikipedia returned HTTP {}.",
            response.status
        )));
    }
    parse_wikipedia_response(&response.body, lang).map_err(ProviderError::error)
}

/// Parse the Brave Search API web response.
pub fn parse_brave_response(body: &[u8]) -> Result<Vec<WebResult>, String> {
    let value: serde_json::Value =
        serde_json::from_slice(body).map_err(|_| "Brave Search returned an invalid response.".to_string())?;
    let Some(results) = value
        .get("web")
        .and_then(|w| w.get("results"))
        .and_then(|r| r.as_array())
    else {
        return Ok(Vec::new());
    };
    let mut out: Vec<WebResult> = Vec::new();
    for item in results {
        let Some(object) = item.as_object() else {
            continue;
        };
        let title = object.get("title").and_then(|v| v.as_str()).unwrap_or("").trim();
        let url = object.get("url").and_then(|v| v.as_str()).unwrap_or("").trim();
        if title.is_empty() || !(url.starts_with("https://") || url.starts_with("http://")) {
            continue;
        }
        let description = object
            .get("description")
            .and_then(|v| v.as_str())
            .map(html_to_text)
            .unwrap_or_default();
        let favicon_url = object
            .get("meta_url")
            .and_then(|m| m.get("favicon"))
            .and_then(|v| v.as_str())
            .and_then(normalize_protocol_relative);
        let thumbnail_url = object
            .get("thumbnail")
            .and_then(|t| t.get("src").or_else(|| t.get("original")))
            .and_then(|v| v.as_str())
            .and_then(normalize_protocol_relative);
        let id = object
            .get("profile")
            .and_then(|p| p.get("url"))
            .and_then(|v| v.as_str())
            .map(|_| format!("brave-{}", out.len()))
            .unwrap_or_else(|| format!("brave-{}", out.len()));
        out.push(WebResult {
            id,
            title: html_to_text(title),
            url: url.to_string(),
            description,
            domain: domain_of(url),
            favicon_url,
            thumbnail_url,
        });
        if out.len() >= MAX_RESULTS {
            break;
        }
    }
    Ok(out)
}

fn fetch_brave(query: &str, lang: Lang, key: &str) -> Result<Vec<WebResult>, ProviderError> {
    let url = format!(
        "https://api.search.brave.com/res/v1/web/search?q={}&count={MAX_RESULTS}&text_decorations=false&safesearch=moderate&search_lang={}",
        percent_encode(query),
        lang.code()
    );
    let response = system::http_get(
        &url,
        &[
            ("Accept", "application/json"),
            ("X-Subscription-Token", key),
        ],
        4 * 1024 * 1024,
    )
    .map_err(|_| ProviderError::error("Web search failed. Check your internet connection."))?;
    match response.status {
        200 => parse_brave_response(&response.body).map_err(ProviderError::error),
        401 | 403 => Err(ProviderError {
            status: "needs_key",
            message: "Brave Search rejected the API key. Check the key in Settings.".into(),
        }),
        422 => Err(ProviderError {
            status: "needs_key",
            message: "Brave Search could not validate the request. Check the API key in Settings."
                .into(),
        }),
        429 => Err(ProviderError::error(
            "Brave Search rate limit reached. Try again in a moment.",
        )),
        status => Err(ProviderError::error(format!(
            "Brave Search returned HTTP {status}."
        ))),
    }
}

// ---------------------------------------------------------------------------
// Cache and search
// ---------------------------------------------------------------------------

fn cache_key(provider: &str, lang: Lang, normalized_query: &str) -> String {
    format!("{provider}|{}|{normalized_query}", lang.code())
}

fn load_cache(
    conn: &Connection,
    key: &str,
    now: i64,
    max_age: i64,
) -> Option<(Vec<WebResult>, i64)> {
    let row: Option<(String, i64)> = conn
        .query_row(
            "SELECT results_json, fetched_at FROM web_search_cache WHERE cache_key = ?1",
            params![key],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .optional()
        .ok()
        .flatten();
    let (json, fetched_at) = row?;
    if now.saturating_sub(fetched_at) > max_age {
        return None;
    }
    let results: Vec<WebResult> = serde_json::from_str(&json).ok()?;
    Some((results, fetched_at))
}

fn save_cache(
    conn: &Connection,
    key: &str,
    provider: &str,
    lang: Lang,
    query: &str,
    results: &[WebResult],
    now: i64,
) {
    let Ok(json) = serde_json::to_string(results) else {
        return;
    };
    let _ = conn.execute(
        "INSERT INTO web_search_cache(cache_key, provider, language, query, results_json, fetched_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6)
         ON CONFLICT(cache_key) DO UPDATE SET
            results_json = excluded.results_json, fetched_at = excluded.fetched_at,
            query = excluded.query",
        params![key, provider, lang.code(), query, json, now],
    );
    let _ = conn.execute(
        "DELETE FROM web_search_cache WHERE fetched_at < ?1",
        params![now - STALE_CACHE_MAX_AGE_SECS],
    );
}

fn response_base(provider: &str, lang: Lang) -> WebSearchResponse {
    WebSearchResponse {
        status: "ok".into(),
        message: None,
        provider: provider.to_string(),
        provider_label: provider_label(provider).to_string(),
        results: Vec::new(),
        fetched_at: None,
        cached: false,
        language: lang.code().to_string(),
    }
}

fn luhn_valid(digits: &[u8]) -> bool {
    if digits.len() < 13 || digits.len() > 19 {
        return false;
    }
    let mut sum = 0u32;
    let mut double = false;
    for digit in digits.iter().rev() {
        let mut value = (*digit - b'0') as u32;
        if double {
            value *= 2;
            if value > 9 {
                value -= 9;
            }
        }
        sum += value;
        double = !double;
    }
    sum % 10 == 0
}

fn looks_like_card(token: &str) -> bool {
    if token.is_empty()
        || token
            .chars()
            .any(|c| !(c.is_ascii_digit() || matches!(c, ' ' | '-')))
    {
        return false;
    }
    let digits: Vec<u8> = token
        .chars()
        .filter(|c| c.is_ascii_digit())
        .map(|c| c as u8)
        .collect();
    luhn_valid(&digits)
}

fn looks_like_iban(text: &str) -> bool {
    let compact: String = text
        .chars()
        .filter(|c| !c.is_whitespace())
        .collect::<String>()
        .to_ascii_uppercase();
    if !(15..=34).contains(&compact.len()) {
        return false;
    }
    let bytes = compact.as_bytes();
    if !(bytes[0].is_ascii_alphabetic()
        && bytes[1].is_ascii_alphabetic()
        && bytes[2].is_ascii_digit()
        && bytes[3].is_ascii_digit()
        && bytes.iter().all(|b| b.is_ascii_alphanumeric()))
    {
        return false;
    }
    let rearranged = format!("{}{}", &compact[4..], &compact[..4]);
    let mut remainder: u32 = 0;
    for ch in rearranged.chars() {
        if let Some(digit) = ch.to_digit(10) {
            remainder = (remainder * 10 + digit) % 97;
        } else if ch.is_ascii_uppercase() {
            let value = ch as u32 - 'A' as u32 + 10;
            remainder = (remainder * 100 + value) % 97;
        } else {
            return false;
        }
    }
    remainder == 1
}

fn looks_like_email(token: &str) -> bool {
    let Some((local, domain)) = token.split_once('@') else {
        return false;
    };
    if local.is_empty() || domain.is_empty() || domain.contains('@') {
        return false;
    }
    if local.len() > 64 || domain.len() > 253 {
        return false;
    }
    let local_ok = local
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '%' | '+' | '-'));
    let Some((_, tld)) = domain.rsplit_once('.') else {
        return false;
    };
    let domain_ok = domain.split('.').all(|label| {
        !label.is_empty() && label.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
    });
    local_ok && domain_ok && tld.len() >= 2 && tld.chars().all(|c| c.is_ascii_alphabetic())
}

fn looks_like_jwt(token: &str) -> bool {
    let lower = token.to_ascii_lowercase();
    lower.len() >= 40
        && lower.starts_with("eyj")
        && token.matches('.').count() == 2
        && token.split('.').all(|part| part.len() >= 8)
        && token
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_'))
}

fn looks_like_long_secret(token: &str) -> bool {
    token.len() >= 32
        && token.chars().any(|c| c.is_ascii_digit())
        && token.chars().any(|c| c.is_ascii_alphabetic())
        && token
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '+' | '/' | '='))
}

/// True when a query looks like a credential or personal identifier. Such
/// queries are never sent to a search provider and never cached locally.
pub fn looks_sensitive(query: &str) -> bool {
    let lower = query.to_lowercase();
    if lower.contains("-----begin")
        || lower.contains("ssh-rsa ")
        || lower.contains("ssh-ed25519 ")
    {
        return true;
    }
    for marker in [
        "password=",
        "password:",
        "passwd=",
        "passphrase=",
        "secret=",
        "token=",
        "api_key=",
        "api-key=",
        "apikey=",
        "access_token=",
        "password is ",
    ] {
        if let Some(position) = lower.find(marker) {
            if lower[position + marker.len()..]
                .chars()
                .any(|c| !c.is_whitespace())
            {
                return true;
            }
        }
    }
    if looks_like_iban(query) || looks_like_card(query) {
        return true;
    }
    const TOKEN_PREFIXES: &[&str] = &[
        "ghp_", "gho_", "ghu_", "ghs_", "ghr_", "github_pat_", "glpat_", "xoxb-", "xoxp-",
        "xoxa-", "xoxr-", "sk-", "sk_live_", "sk_test_", "rk_live_", "pk_live_", "akia", "asia",
        "aiza", "ya29.",
    ];
    for raw in query.split_whitespace() {
        let token = raw.trim_matches(|c: char| {
            matches!(c, '"' | '\'' | ',' | ';' | '(' | ')' | '[' | ']' | '<' | '>' | ':' | '=')
        });
        if token.is_empty() {
            continue;
        }
        let low = token.to_lowercase();
        if token.len() >= 16 && TOKEN_PREFIXES.iter().any(|prefix| low.starts_with(prefix)) {
            return true;
        }
        if looks_like_email(token)
            || looks_like_jwt(token)
            || looks_like_long_secret(token)
        {
            return true;
        }
    }
    false
}

/// Search the web with the configured provider. Never blocks on typing: the
/// frontend debounces, fresh cached results skip the network entirely, and
/// outbound requests are serialized with a small minimum interval.
pub fn search(db: &Database, shared: &WebShared, query: &str) -> WebSearchResponse {
    let normalized: String = query
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase();
    let (enabled, provider, language_setting, key) = {
        let conn = db.reader();
        let settings = load_settings(&conn);
        (settings.enabled, settings.provider, settings.language, api_key(&conn))
    };
    let lang = resolve_language(&language_setting, &normalized);

    if normalized.is_empty() {
        let mut response = response_base(&provider, lang);
        response.status = "ok".into();
        response.message = Some("No web results.".into());
        return response;
    }
    if looks_sensitive(&normalized) {
        let mut response = response_base(&provider, lang);
        response.status = "skipped".into();
        response.message = Some(
            "This query was not sent to the web because it looks like a password, key or personal data."
                .into(),
        );
        return response;
    }
    if !enabled {
        let mut response = response_base(&provider, lang);
        response.status = "disabled".into();
        response.message = Some("Web search is off. Enable it in Settings.".into());
        return response;
    }
    if provider == PROVIDER_BRAVE && key.is_empty() {
        let mut response = response_base(&provider, lang);
        response.status = "needs_key".into();
        response.message = Some("Brave Search needs an API key. Add one in Settings.".into());
        return response;
    }

    let key_cache = cache_key(&provider, lang, &normalized);
    let now = unix_now();
    {
        let conn = db.reader();
        if let Some((results, fetched_at)) = load_cache(&conn, &key_cache, now, CACHE_TTL_SECS) {
            let mut response = response_base(&provider, lang);
            response.cached = true;
            response.fetched_at = Some(fetched_at);
            if results.is_empty() {
                response.message = Some("No web results.".into());
            }
            response.results = results;
            return response;
        }
    }

    // Serialize outbound requests and keep a polite minimum interval.
    let mut last_request = shared.request_lock.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(previous) = *last_request {
        let elapsed = previous.elapsed();
        if elapsed < MIN_REQUEST_INTERVAL {
            std::thread::sleep(MIN_REQUEST_INTERVAL - elapsed);
        }
    }
    let fetched: Result<Vec<WebResult>, ProviderError> = if provider == PROVIDER_BRAVE {
        fetch_brave(&normalized, lang, &key)
    } else {
        fetch_wikipedia(&normalized, lang)
    };
    *last_request = Some(Instant::now());
    drop(last_request);

    match fetched {
        Ok(results) => {
            let fetched_at = unix_now();
            {
                let conn = db.writer();
                save_cache(&conn, &key_cache, &provider, lang, &normalized, &results, fetched_at);
            }
            let mut response = response_base(&provider, lang);
            response.fetched_at = Some(fetched_at);
            if results.is_empty() {
                response.message = Some("No web results.".into());
            }
            response.results = results;
            response
        }
        Err(error) => {
            // Serve a saved result set with an explicit "cached" flag instead
            // of inventing or silently hiding the failure.
            let stale = {
                let conn = db.reader();
                load_cache(&conn, &key_cache, unix_now(), STALE_CACHE_MAX_AGE_SECS)
            };
            if let Some((results, fetched_at)) = stale {
                if !results.is_empty() {
                    let mut response = response_base(&provider, lang);
                    response.cached = true;
                    response.fetched_at = Some(fetched_at);
                    response.message = Some(format!("Showing saved web results. {}", error.message));
                    response.results = results;
                    return response;
                }
            }
            let mut response = response_base(&provider, lang);
            response.status = error.status.to_string();
            response.message = Some(error.message);
            response
        }
    }
}

/// Number of cached queries.
pub fn cached_query_count(conn: &Connection) -> i64 {
    conn.query_row("SELECT COUNT(*) FROM web_search_cache", [], |row| row.get(0))
        .unwrap_or(0)
}

#[allow(dead_code)]
pub fn provider_map() -> HashMap<&'static str, &'static str> {
    HashMap::from([
        (PROVIDER_WIKIPEDIA, "Wikipedia"),
        (PROVIDER_BRAVE, "Brave Search"),
    ])
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::database::schema;

    fn memory_db() -> Connection {
        let conn = Connection::open_in_memory().expect("memory db");
        schema::init(&conn).expect("schema");
        conn
    }

    const WIKI_SAMPLE: &str = r#"{
      "pages": [
        {
          "id": 1164,
          "key": "Artificial_intelligence",
          "title": "Artificial intelligence",
          "excerpt": "<span class=\"searchmatch\">Artificial</span> <span class=\"searchmatch\">intelligence</span> (AI) is the capability of computational systems.",
          "description": "Intelligence in machines",
          "thumbnail": {"url": "//upload.wikimedia.org/wikipedia/commons/thumb/a/ai.png/60px-ai.png"}
        },
        {
          "id": 2284463,
          "key": "Intelligenza_artificiale",
          "title": "Intelligenza artificiale",
          "excerpt": "L&#039;intelligenza artificiale &egrave; un campo.",
          "description": "abilit\u00e0 di un computer",
          "thumbnail": null
        }
      ]
    }"#;

    const BRAVE_SAMPLE: &str = r#"{
      "web": {
        "results": [
          {
            "title": "Artificial intelligence - Wikipedia",
            "url": "https://en.wikipedia.org/wiki/Artificial_intelligence",
            "description": "Artificial <strong>intelligence</strong> is the capability of computational systems.",
            "meta_url": {"favicon": "https://imgs.search.brave.com/favicon.ico"},
            "thumbnail": {"src": "https://imgs.search.brave.com/thumb.jpg"}
          },
          {
            "title": "No URL item",
            "url": "javascript:alert(1)",
            "description": "must be skipped"
          }
        ]
      }
    }"#;

    #[test]
    fn strips_html_and_decodes_entities() {
        assert_eq!(
            html_to_text("<span class=\"searchmatch\">Artificial</span> <b>intelligence</b> &#039;AI&#039; &amp; more"),
            "Artificial intelligence 'AI' & more"
        );
        assert_eq!(html_to_text("  a&nbsp;&nbsp;b  "), "a b");
        assert_eq!(html_to_text("l&#039;intelligenza &egrave;"), "l'intelligenza &egrave;");
    }

    #[test]
    fn parses_wikipedia_results_with_urls_favicons_and_thumbnails() {
        let results = parse_wikipedia_response(WIKI_SAMPLE.as_bytes(), Lang::En).expect("valid");
        assert_eq!(results.len(), 2);
        assert_eq!(results[0].title, "Artificial intelligence");
        assert_eq!(results[0].url, "https://en.wikipedia.org/wiki/Artificial_intelligence");
        assert_eq!(results[0].domain, "en.wikipedia.org");
        assert_eq!(results[0].description, "Intelligence in machines — Artificial intelligence (AI) is the capability of computational systems.");
        assert_eq!(results[0].thumbnail_url.as_deref(), Some("https://upload.wikimedia.org/wikipedia/commons/thumb/a/ai.png/60px-ai.png"));
        assert_eq!(results[0].favicon_url.as_deref(), Some("https://en.wikipedia.org/static/favicon/wikipedia.ico"));
        assert_eq!(results[1].description, "abilità di un computer — L'intelligenza artificiale &egrave; un campo.");
        let it = parse_wikipedia_response(WIKI_SAMPLE.as_bytes(), Lang::It).expect("valid");
        assert_eq!(it[0].url, "https://it.wikipedia.org/wiki/Artificial_intelligence");
        assert!(parse_wikipedia_response(b"{}", Lang::En).is_err());
        assert!(parse_wikipedia_response(b"not json", Lang::En).is_err());
    }

    #[test]
    fn parses_brave_results_and_skips_unsafe_urls() {
        let results = parse_brave_response(BRAVE_SAMPLE.as_bytes()).expect("valid");
        assert_eq!(results.len(), 1);
        assert_eq!(results[0].title, "Artificial intelligence - Wikipedia");
        assert_eq!(results[0].domain, "en.wikipedia.org");
        assert_eq!(results[0].description, "Artificial intelligence is the capability of computational systems.");
        assert_eq!(results[0].favicon_url.as_deref(), Some("https://imgs.search.brave.com/favicon.ico"));
        assert_eq!(results[0].thumbnail_url.as_deref(), Some("https://imgs.search.brave.com/thumb.jpg"));
        assert!(parse_brave_response(b"oops").is_err());
        assert_eq!(parse_brave_response(b"{}").unwrap().len(), 0);
    }

    #[test]
    fn encodes_queries_and_extracts_domains() {
        assert_eq!(percent_encode("intelligenza artificiale & AI"), "intelligenza%20artificiale%20%26%20AI");
        assert_eq!(domain_of("https://www.example.com/path?q=1"), "example.com");
        assert_eq!(domain_of("https://sub.domain.co.uk"), "sub.domain.co.uk");
        assert_eq!(domain_of("not a url"), "not a url");
    }

    #[test]
    fn settings_validate_provider_language_and_hide_api_key() {
        let conn = memory_db();
        let defaults = load_settings(&conn);
        assert!(defaults.enabled);
        assert_eq!(defaults.provider, "wikipedia");
        assert_eq!(defaults.language, "auto");
        assert!(!defaults.has_api_key);
        assert_eq!(defaults.providers.len(), 2);
        let brave = defaults.providers.iter().find(|p| p.id == "brave").unwrap();
        assert!(brave.requires_key);
        assert!(brave.pricing.contains("$5"));

        save_settings(&conn, true, "brave", "it").unwrap();
        set_api_key(&conn, Some("  secret-key-value  ")).unwrap();
        let saved = load_settings(&conn);
        assert_eq!(saved.provider, "brave");
        assert_eq!(saved.language, "it");
        assert!(saved.has_api_key);
        let serialized = serde_json::to_string(&saved).unwrap();
        assert!(!serialized.contains("secret-key-value"));
        let protected = settings::get(&conn, KEY_API_KEY_PROTECTED).unwrap();
        assert!(protected.starts_with("dpapi:"));
        assert!(!protected.contains("secret-key-value"));
        assert!(settings::get(&conn, KEY_API_KEY_LEGACY).is_none());
        assert_eq!(api_key(&conn), "secret-key-value");

        assert!(save_settings(&conn, true, "unknown", "auto").is_err());
        assert!(save_settings(&conn, true, "brave", "fr").is_err());
        set_api_key(&conn, None).unwrap();
        assert!(!load_settings(&conn).has_api_key);
        assert!(settings::get(&conn, KEY_API_KEY_PROTECTED).is_none());
    }

    #[test]
    fn migrates_legacy_plaintext_key_to_dpapi() {
        let conn = memory_db();
        settings::set(&conn, KEY_API_KEY_LEGACY, "legacy-plain-key").unwrap();
        assert!(load_settings(&conn).has_api_key);
        assert!(migrate_legacy_api_key(&conn));
        assert!(settings::get(&conn, KEY_API_KEY_LEGACY).is_none());
        let protected = settings::get(&conn, KEY_API_KEY_PROTECTED).unwrap();
        assert!(protected.starts_with("dpapi:"));
        assert!(!protected.contains("legacy-plain-key"));
        assert_eq!(api_key(&conn), "legacy-plain-key");
        // Second migration is a no-op.
        assert!(!migrate_legacy_api_key(&conn));
    }

    #[test]
    fn clears_cached_queries() {
        let conn = memory_db();
        let key = cache_key("wikipedia", Lang::En, "cache me");
        save_cache(&conn, &key, "wikipedia", Lang::En, "cache me", &[], 1_000);
        assert_eq!(cached_query_count(&conn), 1);
        assert_eq!(load_settings(&conn).cached_queries, 1);
        assert_eq!(clear_cache(&conn).unwrap(), 1);
        assert_eq!(cached_query_count(&conn), 0);
    }

    #[test]
    fn cache_roundtrip_respects_ttl_and_stale_limit() {
        let conn = memory_db();
        let results = vec![WebResult {
            id: "wiki-1".into(),
            title: "Test".into(),
            url: "https://en.wikipedia.org/wiki/Test".into(),
            description: "A test".into(),
            domain: "en.wikipedia.org".into(),
            favicon_url: None,
            thumbnail_url: None,
        }];
        let key = cache_key("wikipedia", Lang::En, "test query");
        save_cache(&conn, &key, "wikipedia", Lang::En, "test query", &results, 1_000);
        assert_eq!(cached_query_count(&conn), 1);
        let fresh = load_cache(&conn, &key, 1_000 + CACHE_TTL_SECS, CACHE_TTL_SECS).expect("fresh cache");
        assert_eq!(fresh.0, results);
        assert!(load_cache(&conn, &key, 1_000 + CACHE_TTL_SECS + 1, CACHE_TTL_SECS).is_none());
        assert!(load_cache(&conn, &key, 1_000 + STALE_CACHE_MAX_AGE_SECS, STALE_CACHE_MAX_AGE_SECS).is_some());
        assert!(load_cache(&conn, &key, 1_000 + STALE_CACHE_MAX_AGE_SECS + 1, STALE_CACHE_MAX_AGE_SECS).is_none());
    }

    #[test]
    fn detects_queries_that_look_like_secrets_or_personal_data() {
        for query in [
            "ghp_1234567890abcdefghijklmnop",
            "sk-proj-abcdefghijklmnop1234",
            "AIzaSyA1234567890abcdefghijk",
            "user@example.com",
            "my email is mario.rossi@example.it",
            "4111 1111 1111 1111",
            "IT60 X054 2811 1010 0000 0123 456",
            "password=hunter2",
            "password: hunter2",
            "-----BEGIN PRIVATE KEY-----",
            "eyJhbGciOiJIUzI1NiJ9.eyJzdWIiOiIxMjM0NTY3ODkwIn0.abcdefghijklmnopqrstuvwxyz",
            "9f86d081884c7d659a2feaa0c55ad015a3bf4f1b2b0b822cd15d6c15b0f00a08",
        ] {
            assert!(looks_sensitive(query), "should skip: {query}");
        }
        for query in [
            "artificial intelligence",
            "weather tomorrow",
            "password manager",
            "how to create strong passwords",
            "10 km to miles",
            "gh tauri",
            "windows 11 settings",
        ] {
            assert!(!looks_sensitive(query), "should allow: {query}");
        }
    }

    #[test]
    fn search_returns_status_without_fabricating_results() {
        let db = {
            let tmp = std::env::temp_dir().join(format!("lumen-websearch-test-{}.db", std::process::id()));
            let _ = std::fs::remove_file(&tmp);
            let db = Database::open(&tmp).expect("db");
            (db, tmp)
        };
        let (db, tmp) = db;
        let shared = WebShared::new();

        // Disabled: no request, clear status.
        {
            let conn = db.writer();
            save_settings(&conn, false, "wikipedia", "auto").unwrap();
        }
        let disabled = search(&db, &shared, "artificial intelligence");
        assert_eq!(disabled.status, "disabled");
        assert!(disabled.results.is_empty());

        // Brave without a key: asks for a key, no request.
        {
            let conn = db.writer();
            save_settings(&conn, true, "brave", "auto").unwrap();
        }
        let needs_key = search(&db, &shared, "artificial intelligence");
        assert_eq!(needs_key.status, "needs_key");
        assert!(needs_key.results.is_empty());
        assert_eq!(needs_key.provider_label, "Brave Search");

        // Fresh cache is served without any network access.
        {
            let conn = db.writer();
            save_settings(&conn, true, "wikipedia", "en").unwrap();
            let results = vec![WebResult {
                id: "wiki-42".into(),
                title: "Cached result".into(),
                url: "https://en.wikipedia.org/wiki/Cached_result".into(),
                description: "from cache".into(),
                domain: "en.wikipedia.org".into(),
                favicon_url: None,
                thumbnail_url: None,
            }];
            let key = cache_key("wikipedia", Lang::En, "cached query");
            save_cache(&conn, &key, "wikipedia", Lang::En, "cached query", &results, unix_now());
        }
        let cached = search(&db, &shared, "  Cached   Query ");
        assert_eq!(cached.status, "ok");
        assert!(cached.cached);
        assert_eq!(cached.results.len(), 1);
        assert_eq!(cached.results[0].title, "Cached result");
        assert_eq!(cached.provider_label, "Wikipedia");

        // Sensitive-looking queries never hit the network or the cache.
        let before = {
            let conn = db.reader();
            cached_query_count(&conn)
        };
        for query in [
            "user@example.com",
            "4111 1111 1111 1111",
            "ghp_1234567890abcdefghijklmnop",
        ] {
            let skipped = search(&db, &shared, query);
            assert_eq!(skipped.status, "skipped");
            assert!(skipped.results.is_empty());
            assert!(!skipped.cached);
        }
        let after = {
            let conn = db.reader();
            cached_query_count(&conn)
        };
        assert_eq!(before, after);

        drop(db);
        let _ = std::fs::remove_file(&tmp);
    }
}
