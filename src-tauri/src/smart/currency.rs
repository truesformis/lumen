//! Currency converter backed by real exchange-rate data.
//!
//! Source: European Central Bank (ECB) reference rates published through the
//! free Frankfurter API (https://frankfurter.dev, no API key). Rates are cached
//! in SQLite, refreshed at most once a day, and the UI always shows whether the
//! rates are current, cached or from a failed refresh. Lumen never invents a
//! rate: without real data the converter reports that rates are unavailable.

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use rusqlite::{params, Connection};
use serde::Serialize;
use tauri::{AppHandle, Emitter};

use crate::database::{settings, Database};

use super::languages::{CONVERT_CONNECTORS, UNIT_ARTICLES};
use super::numbers::{format_currency, format_rate};
use super::units::prepare_conversion_sentence;
use super::{parse_amount_leading, SmartResult};

pub const EVENT_CURRENCY_UPDATED: &str = "lumen://currency-updated";
pub const PROVIDER_NAME: &str = "European Central Bank (ECB) via Frankfurter";
pub const PROVIDER_URL: &str = "https://frankfurter.dev";
pub const RATES_URL: &str = "https://api.frankfurter.dev/v2/rates?base=EUR&providers=ecb";

pub const REFRESH_INTERVAL_SECS: i64 = 24 * 3600;
pub const RETRY_INTERVAL_SECS: i64 = 3600;
pub const STALE_AFTER_SECS: i64 = 36 * 3600;

const KEY_LAST_SUCCESS: &str = "currency.last_success_at";
const KEY_LAST_ATTEMPT: &str = "currency.last_attempt_at";
const KEY_LAST_ERROR: &str = "currency.last_error";
const KEY_RATE_DATE: &str = "currency.rate_date";
const KEY_AUTO_REFRESH: &str = "currency.auto_refresh";

fn unix_now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

/// Currency names and symbols in English, Italian and German mapped to ISO
/// 4217 codes. Any other three-letter code in the ECB table also works.
const CURRENCY_ALIASES: &[(&str, &str)] = &[
    ("eur", "EUR"), ("euro", "EUR"), ("euros", "EUR"), ("€", "EUR"),
    ("usd", "USD"), ("dollar", "USD"), ("dollars", "USD"), ("dollaro", "USD"), ("dollari", "USD"), ("us dollar", "USD"), ("us dollars", "USD"), ("$", "USD"),
    ("gbp", "GBP"), ("pound", "GBP"), ("pounds", "GBP"), ("sterlina", "GBP"), ("sterline", "GBP"), ("pfund", "GBP"), ("£", "GBP"),
    ("jpy", "JPY"), ("yen", "JPY"), ("¥", "JPY"),
    ("chf", "CHF"), ("swiss franc", "CHF"), ("swiss francs", "CHF"), ("franco svizzero", "CHF"), ("franchi svizzeri", "CHF"), ("franken", "CHF"), ("schweizer franken", "CHF"),
    ("cad", "CAD"), ("canadian dollar", "CAD"), ("canadian dollars", "CAD"), ("dollaro canadese", "CAD"), ("dollari canadesi", "CAD"), ("kanadischer dollar", "CAD"),
    ("aud", "AUD"), ("australian dollar", "AUD"), ("australian dollars", "AUD"), ("dollaro australiano", "AUD"), ("dollari australiani", "AUD"), ("australischer dollar", "AUD"),
    ("nzd", "NZD"), ("new zealand dollar", "NZD"), ("new zealand dollars", "NZD"), ("dollaro neozelandese", "NZD"), ("neuseeland dollar", "NZD"),
    ("cny", "CNY"), ("yuan", "CNY"), ("renminbi", "CNY"),
    ("hkd", "HKD"), ("hong kong dollar", "HKD"), ("hong kong dollars", "HKD"),
    ("sgd", "SGD"), ("singapore dollar", "SGD"), ("singapore dollars", "SGD"),
    ("sek", "SEK"), ("swedish krona", "SEK"), ("krona", "SEK"), ("kronor", "SEK"), ("corona svedese", "SEK"), ("schwedische krone", "SEK"),
    ("nok", "NOK"), ("norwegian krone", "NOK"), ("krone", "NOK"), ("kroner", "NOK"), ("corona norvegese", "NOK"), ("norwegische krone", "NOK"),
    ("dkk", "DKK"), ("danish krone", "DKK"), ("corona danese", "DKK"), ("dänische krone", "DKK"),
    ("pln", "PLN"), ("zloty", "PLN"), ("zlotys", "PLN"), ("złoty", "PLN"), ("zł", "PLN"),
    ("czk", "CZK"), ("czech koruna", "CZK"), ("koruna", "CZK"), ("corona ceca", "CZK"), ("corone ceche", "CZK"), ("tschechische krone", "CZK"),
    ("huf", "HUF"), ("forint", "HUF"), ("fiorino ungherese", "HUF"),
    ("ron", "RON"), ("romanian leu", "RON"), ("leu", "RON"), ("lei", "RON"),
    ("bgn", "BGN"), ("bulgarian lev", "BGN"), ("lev", "BGN"), ("leva", "BGN"),
    ("try", "TRY"), ("turkish lira", "TRY"), ("lira", "TRY"), ("lire turche", "TRY"), ("türkische lira", "TRY"),
    ("zar", "ZAR"), ("rand", "ZAR"),
    ("brl", "BRL"), ("brazilian real", "BRL"), ("real", "BRL"), ("reais", "BRL"),
    ("mxn", "MXN"), ("mexican peso", "MXN"), ("peso", "MXN"), ("pesos", "MXN"), ("peso messicano", "MXN"), ("pesos messicani", "MXN"),
    ("inr", "INR"), ("indian rupee", "INR"), ("rupee", "INR"), ("rupees", "INR"), ("rupia", "INR"), ("rupie", "INR"),
    ("idr", "IDR"), ("rupiah", "IDR"),
    ("ils", "ILS"), ("shekel", "ILS"), ("sicli", "ILS"), ("schekel", "ILS"),
    ("isk", "ISK"), ("icelandic krona", "ISK"), ("corona islandese", "ISK"),
    ("krw", "KRW"), ("won", "KRW"), ("won sudcoreano", "KRW"),
    ("myr", "MYR"), ("ringgit", "MYR"),
    ("php", "PHP"), ("philippine peso", "PHP"), ("peso filippino", "PHP"),
    ("thb", "THB"), ("baht", "THB"),
    ("aed", "AED"), ("dirham", "AED"), ("dirham degli emirati", "AED"),
];

/// All codes understood by the parser (3-letter codes not listed here still
/// work when the cached ECB table contains them).
pub fn known_currency_codes() -> Vec<&'static str> {
    let mut codes: Vec<&'static str> = CURRENCY_ALIASES.iter().map(|(_, code)| *code).collect();
    codes.sort_unstable();
    codes.dedup();
    codes
}

fn lookup_currency(phrase: &str) -> Option<String> {
    let mut text = phrase
        .replace('-', " ")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase();
    loop {
        let mut stripped = false;
        for article in UNIT_ARTICLES {
            if let Some(rest) = text.strip_prefix(article) {
                if rest.starts_with(' ') {
                    text = rest.trim_start().to_string();
                    stripped = true;
                    break;
                }
            }
        }
        if !stripped {
            break;
        }
    }
    if text.is_empty() {
        return None;
    }
    if let Some((_, code)) = CURRENCY_ALIASES.iter().find(|(alias, _)| *alias == text) {
        return Some((*code).to_string());
    }
    if text.len() == 3 && text.chars().all(|c| c.is_ascii_alphabetic()) {
        let upper = text.to_uppercase();
        if known_currency_codes().contains(&upper.as_str()) {
            return Some(upper);
        }
    }
    None
}

// ---------------------------------------------------------------------------
// Stored rates, status and refresh
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CurrencyStatus {
    pub provider_name: String,
    pub provider_url: String,
    pub rates_count: usize,
    pub rate_date: Option<String>,
    pub last_success_at: Option<i64>,
    pub last_attempt_at: Option<i64>,
    pub last_error: Option<String>,
    pub auto_refresh: bool,
    /// "current", "cached", "failed" or "unavailable".
    pub status: String,
    pub status_label: String,
    pub currencies: Vec<String>,
}

fn optional_i64(conn: &Connection, key: &str) -> Option<i64> {
    settings::get(conn, key).and_then(|value| value.parse::<i64>().ok())
}

fn status_label(status: &str) -> &'static str {
    match status {
        "current" => "Current rates",
        "cached" => "Cached rates",
        "failed" => "Refresh failed — showing cached rates",
        _ => "Rates unavailable",
    }
}

/// Compute the rate status from stored timestamps. Never labels stale or
/// failed data as current.
pub fn status_from_meta(
    rates_count: usize,
    last_success_at: Option<i64>,
    last_attempt_at: Option<i64>,
    last_error: Option<&str>,
    now: i64,
) -> (&'static str, &'static str) {
    let Some(last_success) = last_success_at else {
        return ("unavailable", status_label("unavailable"));
    };
    let failed_after_success = last_error.map_or(false, |error| !error.is_empty())
        && last_attempt_at.map_or(true, |attempt| attempt >= last_success);
    if failed_after_success {
        return ("failed", status_label("failed"));
    }
    if rates_count == 0 {
        return ("unavailable", status_label("unavailable"));
    }
    if now.saturating_sub(last_success) > STALE_AFTER_SECS {
        return ("cached", status_label("cached"));
    }
    ("current", status_label("current"))
}

pub fn status(conn: &Connection) -> CurrencyStatus {
    let now = unix_now();
    let mut rates: Vec<(String, String)> = Vec::new();
    if let Ok(mut stmt) = conn.prepare("SELECT quote, rate_date FROM currency_rates ORDER BY quote") {
        if let Ok(rows) = stmt.query_map([], |row| Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))) {
            rates.extend(rows.filter_map(Result::ok));
        }
    }
    let count = rates.len();
    let last_success = optional_i64(conn, KEY_LAST_SUCCESS).filter(|v| *v > 0);
    let last_attempt = optional_i64(conn, KEY_LAST_ATTEMPT).filter(|v| *v > 0);
    let last_error = settings::get(conn, KEY_LAST_ERROR).filter(|e| !e.trim().is_empty());
    let rate_date = settings::get(conn, KEY_RATE_DATE)
        .filter(|d| !d.is_empty())
        .or_else(|| rates.iter().map(|(_, date)| date.clone()).max());
    let (code, label) = status_from_meta(
        count,
        last_success,
        last_attempt,
        last_error.as_deref(),
        now,
    );
    CurrencyStatus {
        provider_name: PROVIDER_NAME.to_string(),
        provider_url: PROVIDER_URL.to_string(),
        rates_count: count,
        rate_date,
        last_success_at: last_success,
        last_attempt_at: last_attempt,
        last_error,
        auto_refresh: settings::get_bool(conn, KEY_AUTO_REFRESH, true),
        status: code.to_string(),
        status_label: label.to_string(),
        currencies: rates.into_iter().map(|(code, _)| code).collect(),
    }
}

pub fn set_auto_refresh(conn: &Connection, enabled: bool) -> Result<(), String> {
    settings::set_bool(conn, KEY_AUTO_REFRESH, enabled)
}

/// True when the background refresh should run now.
pub fn needs_refresh(conn: &Connection, now: i64) -> bool {
    if !settings::get_bool(conn, KEY_AUTO_REFRESH, true) {
        return false;
    }
    let last_success = optional_i64(conn, KEY_LAST_SUCCESS).unwrap_or(0);
    let last_attempt = optional_i64(conn, KEY_LAST_ATTEMPT).unwrap_or(0);
    let last_error = settings::get(conn, KEY_LAST_ERROR).unwrap_or_default();
    if last_success <= 0 {
        return true;
    }
    if !last_error.trim().is_empty() {
        return now.saturating_sub(last_attempt.max(last_success)) >= RETRY_INTERVAL_SECS;
    }
    now.saturating_sub(last_success) >= REFRESH_INTERVAL_SECS
}

/// Validate and parse the Frankfurter v2 response into (quote, rate, date).
/// Rejects empty, malformed or non-positive data instead of guessing.
pub fn parse_rates_json(body: &[u8]) -> Result<Vec<(String, f64, String)>, String> {
    let value: serde_json::Value =
        serde_json::from_slice(body).map_err(|_| "The exchange-rate response was not valid JSON.".to_string())?;
    let rows = value
        .as_array()
        .ok_or_else(|| "The exchange-rate response was not a list of rates.".to_string())?;
    let mut rates: Vec<(String, f64, String)> = Vec::new();
    for row in rows {
        let Some(object) = row.as_object() else {
            return Err("The exchange-rate response contained an invalid entry.".into());
        };
        let base = object.get("base").and_then(|v| v.as_str()).unwrap_or("");
        if !base.eq_ignore_ascii_case("EUR") {
            return Err("The exchange-rate response used an unexpected base currency.".into());
        }
        let quote = object
            .get("quote")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .trim()
            .to_uppercase();
        if quote.len() != 3 || !quote.chars().all(|c| c.is_ascii_alphabetic()) {
            return Err("The exchange-rate response contained an invalid currency code.".into());
        }
        let rate = object.get("rate").and_then(|v| v.as_f64()).unwrap_or(0.0);
        if !rate.is_finite() || rate <= 0.0 {
            return Err("The exchange-rate response contained an invalid rate.".into());
        }
        // The ECB table includes the base currency itself (EUR = 1). Keeping
        // that row lets every cross-rate use the same EUR-based formula.
        if quote == "EUR" && (rate - 1.0).abs() > 1e-6 {
            return Err("The exchange-rate response contained an invalid EUR base rate.".into());
        }
        let date = object
            .get("date")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .trim()
            .to_string();
        if date.len() != 10 {
            return Err("The exchange-rate response contained an invalid date.".into());
        }
        rates.push((quote, rate, date));
    }
    if rates.len() < 10 {
        return Err("The exchange-rate response did not contain enough currencies.".into());
    }
    Ok(rates)
}

fn record_failure(db: &Database, message: &str) {
    let conn = db.writer();
    let _ = settings::set_i64(&conn, KEY_LAST_ATTEMPT, unix_now());
    let _ = settings::set(&conn, KEY_LAST_ERROR, message);
}

/// Download fresh rates and store them. Network I/O happens without holding
/// the database lock so the rest of Lumen stays responsive. On failure the
/// cached rates stay in place and the error is recorded.
pub fn refresh(db: &Database) -> Result<(), String> {
    let response = crate::system::http_get(
        RATES_URL,
        &[("Accept", "application/json")],
        2 * 1024 * 1024,
    );
    let result = match response {
        Ok(response) if response.status == 200 => parse_rates_json(&response.body),
        Ok(response) => Err(format!(
            "The exchange-rate service answered with HTTP {}.",
            response.status
        )),
        Err(error) => Err(format!("Could not download exchange rates: {error}")),
    };
    match result {
        Ok(rates) => {
            let now = unix_now();
            let latest_date = rates
                .iter()
                .map(|(_, _, date)| date.clone())
                .max()
                .unwrap_or_default();
            let conn = db.writer();
            let tx_result = (|| -> Result<(), String> {
                conn.execute("DELETE FROM currency_rates", [])
                    .map_err(|e| e.to_string())?;
                for (quote, rate, date) in &rates {
                    conn.execute(
                        "INSERT INTO currency_rates(quote, rate, rate_date) VALUES (?1, ?2, ?3)",
                        params![quote, rate, date],
                    )
                    .map_err(|e| e.to_string())?;
                }
                settings::set_i64(&conn, KEY_LAST_SUCCESS, now)?;
                settings::set_i64(&conn, KEY_LAST_ATTEMPT, now)?;
                settings::set(&conn, KEY_LAST_ERROR, "")?;
                settings::set(&conn, KEY_RATE_DATE, &latest_date)?;
                Ok(())
            })();
            tx_result.map_err(|error| {
                let message = format!("Could not save exchange rates: {error}");
                drop(conn);
                record_failure(db, &message);
                message
            })
        }
        Err(message) => {
            record_failure(db, &message);
            Err(message)
        }
    }
}

pub struct CurrencyShared {
    in_flight: AtomicBool,
}

impl CurrencyShared {
    pub fn new() -> Self {
        Self {
            in_flight: AtomicBool::new(false),
        }
    }
}

/// Start a background refresh when due (never blocks the caller). Emits
/// `lumen://currency-updated` when the attempt finishes.
pub fn refresh_in_background(app: AppHandle, db: Arc<Database>, shared: &Arc<CurrencyShared>, force: bool) {
    if shared.in_flight.swap(true, Ordering::SeqCst) {
        return;
    }
    let db_check = db.clone();
    let shared_thread = shared.clone();
    let spawned = std::thread::Builder::new()
        .name("lumen-currency-refresh".into())
        .spawn(move || {
            let should_run = if force {
                true
            } else {
                let conn = db_check.reader();
                needs_refresh(&conn, unix_now())
            };
            if should_run {
                // Small pause so the caller's UI work finishes first.
                std::thread::sleep(Duration::from_millis(60));
                let _ = refresh(&db_check);
                // Notify only after a real attempt, so querying a currency
                // never triggers an update event that re-runs the query.
                let _ = app.emit(EVENT_CURRENCY_UPDATED, ());
            }
            shared_thread.in_flight.store(false, Ordering::SeqCst);
        });
    if spawned.is_err() {
        shared.in_flight.store(false, Ordering::SeqCst);
    }
}

// ---------------------------------------------------------------------------
// Currency conversion parsing
// ---------------------------------------------------------------------------

fn error(original: &str, title: &str, detail: &str, status: &str, status_label: &str) -> SmartResult {
    SmartResult {
        id: "smart-currency".into(),
        category: "currency".into(),
        title: title.to_string(),
        subtitle: original.to_string(),
        badge: "Currency".into(),
        copy_value: String::new(),
        status: Some(status.to_string()),
        status_label: Some(status_label.to_string()),
        detail: Some(detail.to_string()),
        provider: Some(PROVIDER_NAME.to_string()),
        rate_date: None,
        last_success_at: None,
        command: None,
    }
}

fn load_rates(conn: &Connection) -> HashMap<String, (f64, String)> {
    let mut map: HashMap<String, (f64, String)> = HashMap::new();
    map.insert("EUR".to_string(), (1.0, String::new()));
    if let Ok(mut stmt) = conn.prepare("SELECT quote, rate, rate_date FROM currency_rates") {
        if let Ok(rows) = stmt.query_map([], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, f64>(1)?,
                row.get::<_, String>(2)?,
            ))
        }) {
            for row in rows.flatten() {
                map.insert(row.0.to_uppercase(), (row.1, row.2));
            }
        }
    }
    map
}

/// Try to interpret the query as a currency conversion (for example
/// `25 EUR to USD`, `25 euro in dollari`, `25 Euro in US-Dollar`).
pub fn try_convert(query: &str, conn: &Connection) -> Option<SmartResult> {
    let original = query.trim();
    let (body, _explicit) = prepare_conversion_sentence(&original.to_lowercase());
    if body.is_empty() {
        return None;
    }
    let (amount, rest) = parse_amount_leading(&body)?;
    if rest.len() < 3 {
        return None;
    }
    let mut from_code: Option<String> = None;
    let mut to_code: Option<String> = None;
    for (index, token) in rest.iter().enumerate() {
        if !CONVERT_CONNECTORS.contains(&token.as_str()) {
            continue;
        }
        let left = rest[..index].join(" ");
        let right = rest[index + 1..].join(" ");
        if left.is_empty() || right.is_empty() {
            continue;
        }
        if let (Some(from), Some(to)) = (lookup_currency(&left), lookup_currency(&right)) {
            from_code = Some(from);
            to_code = Some(to);
            break;
        }
    }
    let (from_code, to_code) = match (from_code, to_code) {
        (Some(from), Some(to)) => (from, to),
        _ => return None,
    };

    let now = unix_now();
    let rates = load_rates(conn);
    let meta_status = status(conn);
    let last_success_at = optional_i64(conn, KEY_LAST_SUCCESS).filter(|v| *v > 0);

    if from_code == to_code {
        let amount_text = format_currency(amount);
        return Some(SmartResult {
            id: "smart-currency".into(),
            category: "currency".into(),
            title: format!("{amount_text} {to_code}"),
            subtitle: format!("1 {from_code} = 1.0000 {to_code}"),
            badge: "Currency".into(),
            copy_value: amount_text,
            status: Some("current".into()),
            status_label: Some(status_label("current").into()),
            detail: None,
            provider: Some(PROVIDER_NAME.to_string()),
            rate_date: meta_status.rate_date.clone(),
            last_success_at,
            command: None,
        });
    }

    let has_any_rates = rates.len() > 1;
    if !has_any_rates {
        return Some(error(
            original,
            "Exchange rates unavailable",
            "No exchange rates are saved yet. Connect to the internet and refresh in Settings. Lumen never invents rates.",
            "unavailable",
            status_label("unavailable"),
        ));
    }
    let (Some((from_rate, _)), Some((to_rate, _))) = (rates.get(&from_code), rates.get(&to_code)) else {
        let missing = if rates.contains_key(&from_code) { &to_code } else { &from_code };
        return Some(error(
            original,
            "No exchange rate",
            &format!("No stored exchange rate is available for {missing}."),
            "unavailable",
            status_label("unavailable"),
        ));
    };
    if *from_rate <= 0.0 || *to_rate <= 0.0 {
        return Some(error(
            original,
            "Exchange rates unavailable",
            "The saved exchange rates are not valid. Refresh them in Settings.",
            "unavailable",
            status_label("unavailable"),
        ));
    }
    let result = amount / from_rate * to_rate;
    if !result.is_finite() {
        return Some(error(
            original,
            "Invalid conversion",
            "The result is not a real number.",
            "error",
            "",
        ));
    }
    let cross_rate = to_rate / from_rate;
    let result_text = format_currency(result);
    let (code, label) = status_from_meta(
        meta_status.rates_count,
        last_success_at,
        meta_status.last_attempt_at,
        meta_status.last_error.as_deref(),
        now,
    );
    Some(SmartResult {
        id: "smart-currency".into(),
        category: "currency".into(),
        title: format!("{result_text} {to_code}"),
        subtitle: format!(
            "1 {from_code} = {} {to_code}",
            format_rate(cross_rate)
        ),
        badge: "Currency".into(),
        copy_value: result_text,
        status: Some(code.to_string()),
        status_label: Some(label.to_string()),
        detail: meta_status.last_error.clone(),
        provider: Some(PROVIDER_NAME.to_string()),
        rate_date: meta_status.rate_date.clone().or_else(|| {
            rates
                .get(&to_code)
                .map(|(_, date)| date.clone())
                .filter(|date| !date.is_empty())
        }),
        last_success_at,
        command: None,
    })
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

    fn seed_rates(conn: &Connection, now: i64) {
        conn.execute("DELETE FROM currency_rates", []).unwrap();
        for (quote, rate) in [("USD", 1.1720), ("GBP", 0.8530), ("JPY", 170.0), ("CHF", 0.9293)] {
            conn.execute(
                "INSERT INTO currency_rates(quote, rate, rate_date) VALUES (?1, ?2, '2026-12-18')",
                params![quote, rate],
            )
            .unwrap();
        }
        settings::set_i64(conn, KEY_LAST_SUCCESS, now).unwrap();
        settings::set_i64(conn, KEY_LAST_ATTEMPT, now).unwrap();
        settings::set(conn, KEY_LAST_ERROR, "").unwrap();
        settings::set(conn, KEY_RATE_DATE, "2026-12-18").unwrap();
    }

    #[test]
    fn parses_valid_frankfurter_response() {
        // The live Frankfurter v2 response includes the EUR base row itself.
        let mut rows: Vec<String> = vec![
            "{\"date\":\"2026-12-18\",\"base\":\"EUR\",\"quote\":\"EUR\",\"rate\":1}".to_string(),
        ];
        for i in 0..12 {
            let quote = format!("X{}{}", (b'A' + (i / 26) as u8) as char, (b'A' + (i % 26) as u8) as char);
            rows.push(format!(
                "{{\"date\":\"2026-12-18\",\"base\":\"EUR\",\"quote\":\"{quote}\",\"rate\":{}}}",
                1.0 + i as f64 / 10.0
            ));
        }
        let body = format!("[{}]", rows.join(","));
        let rates = parse_rates_json(body.as_bytes()).expect("valid rates");
        assert_eq!(rates.len(), 13);
        assert_eq!(rates[0].0, "EUR");
        assert_eq!(rates[0].1, 1.0);
        assert_eq!(rates[1].0, "XAA");
        assert_eq!(rates[1].2, "2026-12-18");
    }

    #[test]
    fn rejects_invalid_rate_responses() {
        assert!(parse_rates_json(b"not json").is_err());
        assert!(parse_rates_json(b"{\"rates\":{}}").is_err());
        assert!(parse_rates_json(b"[]").is_err());
        let one = br#"[{"date":"2026-12-18","base":"EUR","quote":"USD","rate":1.17}]"#;
        assert!(parse_rates_json(one).is_err()); // too few currencies
        let mut rows: Vec<String> = (0..10)
            .map(|i| format!("{{\"date\":\"2026-12-18\",\"base\":\"EUR\",\"quote\":\"X{}{}\",\"rate\":1.0}}", (b'A' + (i / 26) as u8) as char, (b'A' + (i % 26) as u8) as char))
            .collect();
        rows[3] = "{\"date\":\"2026-12-18\",\"base\":\"EUR\",\"quote\":\"XAD\",\"rate\":-1}".into();
        assert!(parse_rates_json(format!("[{}]", rows.join(",")).as_bytes()).is_err());
        rows[3] = "{\"date\":\"2026-12-18\",\"base\":\"USD\",\"quote\":\"XAD\",\"rate\":1.0}".into();
        assert!(parse_rates_json(format!("[{}]", rows.join(",")).as_bytes()).is_err());
    }

    #[test]
    fn converts_major_currencies_with_real_rate_direction() {
        let conn = memory_db();
        let now = unix_now();
        seed_rates(&conn, now);
        let result = try_convert("25 EUR to USD", &conn).expect("result");
        assert_eq!(result.title, "29.30 USD");
        assert_eq!(result.copy_value, "29.30");
        assert_eq!(result.subtitle, "1 EUR = 1.1720 USD");
        assert_eq!(result.status.as_deref(), Some("current"));
        assert_eq!(result.provider.as_deref(), Some(PROVIDER_NAME));
        let reverse = try_convert("117.20 USD to EUR", &conn).expect("result");
        assert_eq!(reverse.title, "100.00 EUR");
        let cross = try_convert("100 GBP to JPY", &conn).expect("result");
        // 100 GBP -> EUR (100 / 0.8530) -> JPY (* 170)
        assert_eq!(cross.title, "19929.66 JPY");
        assert!(cross.subtitle.starts_with("1 GBP = 199.2966 JPY"));
    }

    #[test]
    fn understands_localized_currency_requests() {
        let conn = memory_db();
        seed_rates(&conn, unix_now());
        let it = try_convert("converti 25 euro in dollari", &conn).expect("result");
        assert_eq!(it.title, "29.30 USD");
        let it2 = try_convert("25 sterline in euro", &conn).expect("result");
        assert_eq!(it2.title, "29.31 EUR");
        let de = try_convert("rechne 25 euro in us-dollar um", &conn).expect("result");
        assert_eq!(de.title, "29.30 USD");
        let symbols = try_convert("25 € to $", &conn).expect("result");
        assert_eq!(symbols.title, "29.30 USD");
        let same = try_convert("25 EUR to EUR", &conn).expect("result");
        assert_eq!(same.title, "25.00 EUR");
    }

    #[test]
    fn never_presents_stale_or_failed_rates_as_current() {
        let conn = memory_db();
        let now = 1_800_000_000i64;
        seed_rates(&conn, now - 10 * 3600);
        let current = status_from_meta(4, Some(now - 10 * 3600), Some(now - 10 * 3600), Some(""), now);
        assert_eq!(current.0, "current");

        let cached = status_from_meta(4, Some(now - 72 * 3600), Some(now - 72 * 3600), Some(""), now);
        assert_eq!(cached.0, "cached");

        let failed = status_from_meta(4, Some(now - 10 * 3600), Some(now - 60), Some("offline"), now);
        assert_eq!(failed.0, "failed");
        assert!(failed.1.contains("cached"));

        let unavailable = status_from_meta(0, None, None, None, now);
        assert_eq!(unavailable.0, "unavailable");
    }

    #[test]
    fn offline_uses_cache_and_reports_failed_refresh_but_never_invents_rates() {
        let conn = memory_db();
        let now = unix_now();
        // No rates at all: conversion is refused with a clear message.
        let result = try_convert("25 EUR to USD", &conn).expect("result");
        assert_eq!(result.status.as_deref(), Some("unavailable"));
        assert!(result.copy_value.is_empty());
        assert!(result.detail.unwrap().contains("never invents"));

        // Cached rates plus a failed refresh: conversion still works, marked failed.
        seed_rates(&conn, now - 5 * 3600);
        settings::set_i64(&conn, KEY_LAST_ATTEMPT, now - 30).unwrap();
        settings::set(&conn, KEY_LAST_ERROR, "Could not download exchange rates: offline").unwrap();
        let result = try_convert("25 EUR to USD", &conn).expect("result");
        assert_eq!(result.status.as_deref(), Some("failed"));
        assert_eq!(result.title, "29.30 USD");
        assert_eq!(result.copy_value, "29.30");

        // A currency without a stored rate is reported, not guessed.
        let missing = try_convert("25 EUR to CZK", &conn).expect("result");
        assert_eq!(missing.status.as_deref(), Some("unavailable"));
        assert!(missing.detail.unwrap().contains("CZK"));
    }

    #[test]
    fn refresh_due_logic_respects_interval_retry_and_toggle() {
        let conn = memory_db();
        let now = 1_800_000_000i64;
        assert!(needs_refresh(&conn, now)); // never fetched
        seed_rates(&conn, now - 3600);
        assert!(!needs_refresh(&conn, now));
        assert!(needs_refresh(&conn, now + 24 * 3600));
        settings::set_i64(&conn, KEY_LAST_ATTEMPT, now).unwrap();
        settings::set(&conn, KEY_LAST_ERROR, "offline").unwrap();
        seed_rates(&conn, now - 3600);
        settings::set_i64(&conn, KEY_LAST_ATTEMPT, now).unwrap();
        settings::set(&conn, KEY_LAST_ERROR, "offline").unwrap();
        assert!(!needs_refresh(&conn, now + 60));
        assert!(needs_refresh(&conn, now + 3600));
        set_auto_refresh(&conn, false).unwrap();
        assert!(!needs_refresh(&conn, now + 10 * 24 * 3600));
        let status = status(&conn);
        assert!(!status.auto_refresh);
    }

    #[test]
    fn leaves_normal_search_queries_alone() {
        let conn = memory_db();
        for query in ["euro", "dollar", "25 to 30", "converti", "us dollar", "euro in"] {
            assert!(try_convert(query, &conn).is_none(), "{query:?} should not convert");
        }
    }
}
