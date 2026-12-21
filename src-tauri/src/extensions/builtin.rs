//! Audited built-in command handlers. Extensions can only name these
//! handlers; there is no dynamic code loading, shell or arbitrary filesystem
//! access.

use std::collections::HashMap;

use base64::{engine::general_purpose::STANDARD, Engine as _};
use serde_json::Value;

use super::{
    config_string, CommandAction, ExtensionManifest, ExtensionsState, LocalizedText,
};
use crate::database::Database;

pub const ALLOWED_HANDLERS: &[&str] = &[
    "dev.uuid",
    "dev.base64.encode",
    "dev.base64.decode",
    "dev.url.encode",
    "dev.url.decode",
    "dev.sha256",
    "dev.json.format",
    "dev.json.validate",
    "translate",
    "unit.convert",
];

const TRANSLATE_HOST: &str = "api.mymemory.translated.net";
const TRANSLATE_URL: &str = "https://api.mymemory.translated.net/get";
const MAX_TRANSLATE_RESPONSE: usize = 512 * 1024;

fn tr(lang: &str, en: &str, it: &str, de: &str) -> String {
    match lang {
        "it" => it.to_string(),
        "de" => de.to_string(),
        _ => en.to_string(),
    }
}

pub fn execute(
    db: &Database,
    state: &ExtensionsState,
    manifest: &ExtensionManifest,
    action: &CommandAction,
    input: &str,
    lang: &str,
) -> Result<String, String> {
    let handler = action.handler.as_deref().unwrap_or("");
    if action.action_type != "handler" || !ALLOWED_HANDLERS.contains(&handler) {
        return Err("The extension handler is not allowed.".into());
    }
    if !manifest.permissions.iter().any(|p| p == "clipboard:write") {
        return Err("The extension lacks the clipboard:write permission.".into());
    }
    match handler {
        "dev.uuid" | "dev.base64.encode" | "dev.base64.decode" | "dev.url.encode"
        | "dev.url.decode" | "dev.sha256" | "dev.json.format" | "dev.json.validate" => {
            run_dev(handler, input, lang)
        }
        "unit.convert" => run_units(input, lang),
        "translate" => run_translate(db, state, manifest, input, lang),
        _ => Err("The extension handler is not allowed.".into()),
    }
}

fn require_input<'a>(input: &'a str, lang: &str) -> Result<&'a str, String> {
    let trimmed = input.trim();
    if trimmed.is_empty() {
        return Err(tr(
            lang,
            "Type the text after the command, for example: base64 encode hello",
            "Scrivi il testo dopo il comando, per esempio: base64 encode ciao",
            "Gib den Text nach dem Befehl ein, zum Beispiel: base64 encode hallo",
        ));
    }
    Ok(trimmed)
}

fn run_dev(handler: &str, input: &str, lang: &str) -> Result<String, String> {
    match handler {
        "dev.uuid" => crate::hashing::uuid_v4(),
        "dev.base64.encode" => {
            let text = require_input(input, lang)?;
            Ok(STANDARD.encode(text.as_bytes()))
        }
        "dev.base64.decode" => {
            let text = require_input(input, lang)?;
            let compact: String = text.chars().filter(|c| !c.is_whitespace()).collect();
            let bytes = STANDARD.decode(compact.as_bytes()).map_err(|_| {
                tr(
                    lang,
                    "The text is not valid Base64.",
                    "Il testo non è Base64 valido.",
                    "Der Text ist kein gültiges Base64.",
                )
            })?;
            String::from_utf8(bytes).map_err(|_| {
                tr(
                    lang,
                    "The decoded Base64 is not valid UTF-8 text.",
                    "Il Base64 decodificato non è testo UTF-8 valido.",
                    "Das dekodierte Base64 ist kein gültiger UTF-8-Text.",
                )
            })
        }
        "dev.url.encode" => {
            let text = require_input(input, lang)?;
            Ok(url_encode(text))
        }
        "dev.url.decode" => {
            let text = require_input(input, lang)?;
            percent_decode(text).map_err(|_| {
                tr(
                    lang,
                    "The text contains invalid percent encoding.",
                    "Il testo contiene una codifica percentuale non valida.",
                    "Der Text enthält eine ungültige Prozentkodierung.",
                )
            })
        }
        "dev.sha256" => {
            let text = require_input(input, lang)?;
            crate::hashing::sha256_hex(text.as_bytes())
        }
        "dev.json.format" => {
            let text = require_input(input, lang)?;
            let value: Value = serde_json::from_str(text)
                .map_err(|error| format!("Invalid JSON: {error}"))?;
            serde_json::to_string_pretty(&value).map_err(|error| format!("JSON error: {error}"))
        }
        "dev.json.validate" => {
            let text = require_input(input, lang)?;
            match serde_json::from_str::<Value>(text) {
                Ok(_) => Ok(tr(lang, "Valid JSON.", "JSON valido.", "Gültiges JSON.")),
                Err(error) => Err(format!("Invalid JSON: {error}")),
            }
        }
        _ => Err("The extension handler is not allowed.".into()),
    }
}

fn run_units(input: &str, lang: &str) -> Result<String, String> {
    let text = require_input(input, lang)?;
    match crate::smart::units::try_convert(text) {
        Some(result) if result.status.as_deref() == Some("error") => Err(result
            .detail
            .unwrap_or_else(|| tr(lang, "Unknown unit.", "Unità sconosciuta.", "Unbekannte Einheit."))),
        Some(result) if !result.copy_value.is_empty() => Ok(result.copy_value),
        _ => Err(tr(
            lang,
            "Enter a conversion, for example: convert 10 km to miles",
            "Scrivi una conversione, per esempio: converti 10 km in miglia",
            "Gib eine Umrechnung ein, zum Beispiel: umrechnen 10 km in meilen",
        )),
    }
}

fn alt_language(lang: &str) -> &'static str {
    match lang {
        "it" => "en",
        _ => "en",
    }
}

fn run_translate(
    db: &Database,
    state: &ExtensionsState,
    manifest: &ExtensionManifest,
    input: &str,
    lang: &str,
) -> Result<String, String> {
    let text = require_input(input, lang)?;
    if text.chars().count() > 500 {
        return Err(tr(
            lang,
            "Text is too long for translation (max 500 characters).",
            "Testo troppo lungo per la traduzione (massimo 500 caratteri).",
            "Text ist zu lang für die Übersetzung (maximal 500 Zeichen).",
        ));
    }
    if !manifest
        .permissions
        .iter()
        .any(|permission| permission == &format!("network:{TRANSLATE_HOST}"))
    {
        return Err(format!(
            "The translator needs the network:{TRANSLATE_HOST} permission."
        ));
    }
    let provider = config_string(db, state, &manifest.id, "provider")
        .unwrap_or_else(|| "mymemory".into());
    if provider != "mymemory" {
        return Err(tr(
            lang,
            "Unsupported translation provider.",
            "Fornitore di traduzione non supportato.",
            "Nicht unterstützter Übersetzungsanbieter.",
        ));
    }
    let setting = config_string(db, state, &manifest.id, "targetLanguage")
        .unwrap_or_else(|| "auto".into());
    let detected = crate::smart::languages::detect_language(text).map(|l| l.code());
    let target = resolve_target_language(&setting, detected, lang);
    let source = match detected {
        Some(code) if code != target => code,
        _ => {
            if target == "en" {
                "it"
            } else {
                "en"
            }
        }
    };
    let email = config_string(db, state, &manifest.id, "email").unwrap_or_default();
    let mut url = format!(
        "{TRANSLATE_URL}?q={}&langpair={}|{}",
        crate::websearch::percent_encode(text),
        crate::websearch::percent_encode(source),
        crate::websearch::percent_encode(target)
    );
    if !email.trim().is_empty() {
        url.push_str("&de=");
        url.push_str(&crate::websearch::percent_encode(email.trim()));
    }
    let headers = [("Accept", "application/json")];
    let response = crate::system::http_get(&url, &headers, MAX_TRANSLATE_RESPONSE).map_err(|error| {
        tr(
            lang,
            &format!("Translation request failed: {error}"),
            &format!("Richiesta di traduzione non riuscita: {error}"),
            &format!("Übersetzungsanfrage fehlgeschlagen: {error}"),
        )
    })?;
    if response.status != 200 {
        return Err(match lang {
            "it" => format!("Il servizio di traduzione ha risposto HTTP {}.", response.status),
            "de" => format!("Der Übersetzungsdienst antwortete mit HTTP {}.", response.status),
            _ => format!("The translation service returned HTTP {}.", response.status),
        });
    }
    let value: Value = serde_json::from_slice(&response.body).map_err(|_| {
        tr(
            lang,
            "The translation service returned an invalid response.",
            "Il servizio di traduzione ha restituito una risposta non valida.",
            "Der Übersetzungsdienst hat eine ungültige Antwort geliefert.",
        )
    })?;
    let status_ok = match value.get("responseStatus") {
        Some(Value::Number(number)) => number.as_i64() == Some(200),
        Some(Value::String(text)) => text == "200",
        _ => false,
    };
    let translated = value
        .pointer("/responseData/translatedText")
        .and_then(|item| item.as_str())
        .unwrap_or("")
        .trim()
        .to_string();
    if !status_ok || translated.is_empty() || translated.starts_with("MYMEMORY WARNING") {
        let detail = value
            .get("responseDetails")
            .and_then(|item| item.as_str())
            .filter(|text| !text.trim().is_empty())
            .unwrap_or("quota or service error");
        return Err(match lang {
            "it" => format!("Traduzione non disponibile: {detail}"),
            "de" => format!("Übersetzung nicht verfügbar: {detail}"),
            _ => format!("Translation unavailable: {detail}"),
        });
    }
    Ok(decode_entities(&translated))
}

fn resolve_target_language(setting: &str, detected: Option<&str>, ui_lang: &str) -> &'static str {
    let supported = |code: &str| matches!(code, "en" | "it" | "de");
    if setting != "auto" && supported(setting) {
        return match setting {
            "it" => "it",
            "de" => "de",
            _ => "en",
        };
    }
    let ui = if supported(ui_lang) { ui_lang } else { "en" };
    let detected = detected.filter(|code| supported(code));
    match (detected, ui) {
        (Some(source), ui) if source != ui => match ui {
            "it" => "it",
            "de" => "de",
            _ => "en",
        },
        _ => {
            if ui == "en" {
                "it"
            } else if detected == Some("en") {
                if ui == "it" {
                    "it"
                } else {
                    "de"
                }
            } else {
                "en"
            }
        }
    }
}

fn url_encode(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for byte in input.as_bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(*byte as char)
            }
            other => out.push_str(&format!("%{other:02X}")),
        }
    }
    out
}

fn percent_decode(input: &str) -> Result<String, String> {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        if bytes[index] == b'%' {
            if index + 2 >= bytes.len() {
                return Err("truncated escape".into());
            }
            let high = hex_value(bytes[index + 1]).ok_or_else(|| "bad escape".to_string())?;
            let low = hex_value(bytes[index + 2]).ok_or_else(|| "bad escape".to_string())?;
            out.push((high << 4) | low);
            index += 3;
        } else {
            out.push(bytes[index]);
            index += 1;
        }
    }
    String::from_utf8(out).map_err(|_| "invalid UTF-8".to_string())
}

fn hex_value(byte: u8) -> Option<u8> {
    match byte {
        b'0'..=b'9' => Some(byte - b'0'),
        b'a'..=b'f' => Some(byte - b'a' + 10),
        b'A'..=b'F' => Some(byte - b'A' + 10),
        _ => None,
    }
}

fn decode_entities(input: &str) -> String {
    let mut out = input.to_string();
    for (from, to) in [
        ("&quot;", "\""),
        ("&#39;", "'"),
        ("&apos;", "'"),
        ("&lt;", "<"),
        ("&gt;", ">"),
        ("&nbsp;", " "),
        ("&amp;", "&"),
    ] {
        out = out.replace(from, to);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn developer_handlers_work_locally() {
        assert_eq!(run_dev("dev.base64.encode", "hello", "en").unwrap(), "aGVsbG8=");
        assert_eq!(run_dev("dev.base64.decode", "aGVsbG8=", "en").unwrap(), "hello");
        assert!(run_dev("dev.base64.decode", "***", "en").is_err());
        assert_eq!(run_dev("dev.url.encode", "a b&c/è", "en").unwrap(), "a%20b%26c%2F%C3%A8");
        assert_eq!(run_dev("dev.url.decode", "a%20b%26c%2F%C3%A8", "en").unwrap(), "a b&c/è");
        assert!(run_dev("dev.url.decode", "bad%2", "en").is_err());
        assert_eq!(
            run_dev("dev.sha256", "abc", "en").unwrap(),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        assert_eq!(
            run_dev("dev.json.format", "{\"a\":1}", "en").unwrap(),
            "{\n  \"a\": 1\n}"
        );
        assert!(run_dev("dev.json.validate", "{\"a\":1}", "en").is_ok());
        assert!(run_dev("dev.json.validate", "{broken", "en").is_err());
        let uuid = run_dev("dev.uuid", "", "en").unwrap();
        assert_eq!(uuid.len(), 36);
        assert!(run_dev("dev.base64.encode", "   ", "en").is_err());
    }

    #[test]
    fn unit_handler_reuses_existing_engine() {
        assert_eq!(run_units("10 km to miles", "en").unwrap(), "6.213712");
        assert!(run_units("nonsense", "en").is_err());
        assert!(run_units("", "en").is_err());
    }

    #[test]
    fn translation_target_language_is_deterministic() {
        assert_eq!(resolve_target_language("auto", Some("it"), "en"), "en");
        assert_eq!(resolve_target_language("auto", Some("en"), "it"), "it");
        assert_eq!(resolve_target_language("auto", Some("it"), "it"), "en");
        assert_eq!(resolve_target_language("de", Some("en"), "it"), "de");
        assert_eq!(resolve_target_language("auto", None, "de"), "en");
    }

    #[test]
    fn decodes_common_html_entities() {
        assert_eq!(decode_entities("Ciao &quot;mondo&quot; &amp; altro"), "Ciao \"mondo\" & altro");
    }

    #[test]
    fn localized_text_helper_is_available() {
        let _ = LocalizedText::default();
        let _: HashMap<String, String> = HashMap::new();
    }
}
