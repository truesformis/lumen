//! Deterministic smart results: calculator, unit converter and currency
//! converter. Nothing here uses an AI model or evaluates arbitrary code.

pub mod calculator;
pub mod currency;
pub mod languages;
pub mod numbers;
pub mod units;

use rusqlite::Connection;
use serde::Serialize;

use numbers::{parse_number, split_leading_number};

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SmartResult {
    pub id: String,
    /// "calculator", "conversion" or "currency"
    pub category: String,
    pub title: String,
    pub subtitle: String,
    pub badge: String,
    /// Plain value copied to the clipboard on Enter (empty for errors).
    pub copy_value: String,
    /// "error" for invalid expressions; currency: "current", "cached",
    /// "failed" or "unavailable".
    pub status: Option<String>,
    pub status_label: Option<String>,
    /// Error explanation when the request was understood but could not run.
    pub detail: Option<String>,
    pub provider: Option<String>,
    pub rate_date: Option<String>,
    pub last_success_at: Option<i64>,
    /// Present for system commands (category "command"). The interface uses
    /// it to confirm dangerous actions and to call `system_command_execute`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub command: Option<crate::syscmd::CommandPayload>,
}

/// Evaluate a query as a calculator expression, currency conversion or unit
/// conversion. Returns an empty list when the query is a normal search.
pub fn evaluate(query: &str, conn: &Connection) -> Vec<SmartResult> {
    let trimmed = query.trim();
    if trimmed.is_empty() {
        return Vec::new();
    }
    // Conversions run before the calculator: requests such as
    // "wandle 10 kilometer in meilen um" or "rechne 25 euro in us-dollar um"
    // start with a word the calculator also knows, and the unit/currency
    // parser must claim them first.
    if let Some(result) = currency::try_convert(trimmed, conn) {
        return vec![result];
    }
    if let Some(result) = units::try_convert(trimmed) {
        return vec![result];
    }
    if let Some(result) = calculator::try_evaluate(trimmed) {
        return vec![result];
    }
    Vec::new()
}

/// Strip leading request words (in any supported language), longest first.
/// Returns the remaining text and whether a request word was found.
pub fn strip_prefixes(text: String, prefixes: &[&str]) -> (String, bool) {
    let mut sorted: Vec<&str> = prefixes.to_vec();
    sorted.sort_by_key(|prefix| std::cmp::Reverse(prefix.chars().count()));
    let mut current = text.trim().to_string();
    let mut explicit = false;
    loop {
        let lower = current.to_lowercase();
        let mut matched = false;
        for prefix in &sorted {
            if lower.starts_with(prefix) {
                let prefix_chars = prefix.chars().count();
                let boundary = current
                    .char_indices()
                    .nth(prefix_chars)
                    .map(|(index, ch)| (index, ch));
                let next_ok = boundary.map_or(true, |(_, ch)| !ch.is_alphabetic());
                if next_ok {
                    let cut = boundary.map_or(current.len(), |(index, _)| index);
                    current = current[cut..].trim_start().to_string();
                    explicit = true;
                    matched = true;
                    break;
                }
            }
        }
        if !matched {
            break;
        }
    }
    (current, explicit)
}

/// Split "10km to miles", "-40°C to F" or "25€ to USD" into the leading
/// amount and the remaining words.
pub fn parse_amount_leading(body: &str) -> Option<(f64, Vec<String>)> {
    let mut tokens: Vec<String> = body.split_whitespace().map(|s| s.to_string()).collect();
    if tokens.is_empty() {
        return None;
    }
    let first = tokens.remove(0);
    if let Some(value) = parse_number(&first) {
        return Some((value, tokens));
    }
    let (value, remainder) = split_leading_number(&first)?;
    let mut rest: Vec<String> = Vec::new();
    let remainder = remainder.trim();
    if !remainder.is_empty() {
        rest.push(remainder.to_string());
    }
    rest.extend(tokens);
    Some((value, rest))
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

    #[test]
    fn strips_multilingual_prefixes_with_word_boundaries() {
        let (rest, hit) = strip_prefixes("Calcola 125 per 34".into(), languages::CALC_PREFIXES);
        assert!(hit);
        assert_eq!(rest, "125 per 34");
        let (rest, hit) = strip_prefixes("quanto fanno 15 percento di 240".into(), languages::CALC_PREFIXES);
        assert!(hit);
        assert_eq!(rest, "15 percento di 240");
        let (rest, hit) = strip_prefixes("calculation help".into(), languages::CALC_PREFIXES);
        assert!(!hit);
        assert_eq!(rest, "calculation help");
    }

    #[test]
    fn parses_amounts_attached_to_units_or_symbols() {
        assert_eq!(
            parse_amount_leading("10km to miles"),
            Some((10.0, vec!["km".into(), "to".into(), "miles".into()]))
        );
        assert_eq!(parse_amount_leading("25 € to $"), Some((25.0, vec!["€".into(), "to".into(), "$".into()])));
        let (value, rest) = parse_amount_leading("-40°C to °F").unwrap();
        assert_eq!(value, -40.0);
        assert_eq!(rest, vec!["°C".to_string(), "to".to_string(), "°F".to_string()]);
        assert!(parse_amount_leading("km to miles").is_none());
    }

    #[test]
    fn evaluate_routes_categories_and_leaves_search_alone() {
        let conn = memory_db();
        let calc = evaluate("125 * 34", &conn);
        assert_eq!(calc.len(), 1);
        assert_eq!(calc[0].category, "calculator");
        let unit = evaluate("10 km to miles", &conn);
        assert_eq!(unit[0].category, "conversion");
        let currency = evaluate("25 EUR to USD", &conn);
        assert_eq!(currency[0].category, "currency");
        assert_eq!(currency[0].status.as_deref(), Some("unavailable"));
        assert!(evaluate("chrome", &conn).is_empty());
        assert!(evaluate("artificial intelligence news", &conn).is_empty());
        assert!(evaluate("   ", &conn).is_empty());
        // The original query is preserved in every result.
        assert_eq!(evaluate("calcola 125 per 34", &conn)[0].subtitle, "calcola 125 per 34");
        // Conversion sentences that start with a calculator keyword are
        // routed to the converter.
        let german = evaluate("wandle 10 kilometer in meilen um", &conn);
        assert_eq!(german[0].category, "conversion");
        let currency_sentence = evaluate("rechne 25 euro in us-dollar um", &conn);
        assert_eq!(currency_sentence[0].category, "currency");
    }
}
