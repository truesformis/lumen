//! Language tables for multilingual input (English, Italian, German).
//!
//! The deterministic parsers only consult these tables; adding a language
//! means adding entries here (and, for web search, a Wikipedia host).

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Lang {
    En,
    It,
    De,
}

impl Lang {
    pub fn code(self) -> &'static str {
        match self {
            Lang::En => "en",
            Lang::It => "it",
            Lang::De => "de",
        }
    }

    pub fn from_code(code: &str) -> Option<Self> {
        match code.trim().to_lowercase().as_str() {
            "en" | "english" => Some(Lang::En),
            "it" | "italian" | "italiano" => Some(Lang::It),
            "de" | "german" | "deutsch" | "tedesco" => Some(Lang::De),
            _ => None,
        }
    }
}

/// Words that open a calculator request. Sorted longest-first at use time.
pub const CALC_PREFIXES: &[&str] = &[
    "calculate",
    "calcola",
    "calcolare",
    "compute",
    "what is",
    "what's",
    "whats",
    "how much is",
    "quanto fa",
    "quanto fanno",
    "quanto è",
    "quanto e",
    "quanto vale",
    "berechne",
    "berechnen",
    "rechne",
    "wandle",
    "was ist",
    "wie viel ist",
    "wieviel ist",
    "wie viel macht",
];

/// Spoken operators replaced with symbols before parsing.
pub const CALC_OPERATORS: &[(&str, &str)] = &[
    ("multiplied by", "*"),
    ("divided by", "/"),
    ("to the power of", "^"),
    ("divided by", "/"),
    ("multipliziert mit", "*"),
    ("geteilt durch", "/"),
    ("moltiplicato per", "*"),
    ("diviso per", "/"),
    ("elevato a", "^"),
    ("alla potenza di", "^"),
    ("times", "*"),
    ("plus", "+"),
    ("minus", "-"),
    ("per", "*"),
    ("diviso", "/"),
    ("più", "+"),
    ("meno", "-"),
    ("mal", "*"),
    ("geteilt", "/"),
    ("hoch", "^"),
];

/// Phrases that mean "X percent of Y".
pub const PERCENT_OF_PHRASES: &[&str] = &[
    "percent of",
    "% of",
    "percento di",
    "% di",
    "per cento di",
    "prozent von",
    "% von",
];

/// Verbs that introduce a conversion request. Sorted longest-first at use
/// time.
pub const CONVERT_PREFIXES: &[&str] = &[
    "convert",
    "converti",
    "converte",
    "convertire",
    "conversion",
    "konvertiere",
    "konvertieren",
    "umrechnen",
    "rechne",
    "wandle",
    "wie viel sind",
    "wieviel sind",
    "how many",
    "quanti",
    "quante",
];

/// Words that separate the source unit from the target unit.
pub const CONVERT_CONNECTORS: &[&str] = &["into", "to", "in", "as", "a"];

/// Trailing words that end a German conversion sentence ("... in meilen um").
pub const CONVERT_SUFFIXES: &[&str] = &["um", "bitte"];

/// Leading articles to ignore inside a unit or currency phrase.
pub const UNIT_ARTICLES: &[&str] = &["a", "an", "un", "uno", "una", "ein", "eine", "einen"];

const DETECT_WORDS: &[(Lang, &[&str])] = &[
    (
        Lang::En,
        &[
            "the", "of", "and", "for", "search", "news", "about", "what", "how", "calculate",
            "convert", "miles", "pounds", "feet", "inches", "celsius", "fahrenheit", "dollars",
            "euros", "square", "cubic", "per", "ounce", "ounces", "gallon", "gallons", "speed",
            "weather", "capital", "latest", "best", "near", "me", "buy", "price",
        ],
    ),
    (
        Lang::It,
        &[
            "di", "che", "della", "dello", "delle", "degli", "dei", "cerca", "notizie", "calcola",
            "converti", "quanto", "fanno", "sull", "sulla", "intelligenza", "miglia", "chilometri",
            "chilometro", "libbre", "piedi", "gradi", "dollari", "euro", "sterline", "litri",
            "grammi", "ore", "minuti", "giorni", "metri", "quadrati", "cubi", "prezzo", "meteo",
            "capitale", "ultime", "migliori", "vicino", "comprare", "cosa", "come", "perché",
        ],
    ),
    (
        Lang::De,
        &[
            "der", "die", "das", "und", "für", "nachrichten", "suche", "berechne", "rechne",
            "wandle", "wie", "viel", "kilometer", "meilen", "pfund", "fuß", "grad", "prozent",
            "um", "meter", "liter", "gramm", "stunden", "minuten", "tage", "quadratmeter",
            "kubikmeter", "wetter", "preis", "kaufen", "besten", "neuesten", "was", "ist",
        ],
    ),
];

/// Lightweight language guess used by web search when the language is set to
/// automatic. Returns `None` when there is not enough signal.
pub fn detect_language(query: &str) -> Option<Lang> {
    let lower = query.to_lowercase();
    let tokens: Vec<&str> = lower
        .split(|c: char| !c.is_alphanumeric() && c != '\'')
        .filter(|t| !t.is_empty())
        .collect();
    if tokens.is_empty() {
        return None;
    }
    let mut best: Option<(Lang, usize)> = None;
    for (lang, words) in DETECT_WORDS {
        let mut score = 0usize;
        for token in &tokens {
            if words.contains(token)
                || token.starts_with("sull")
                || token.starts_with("nell")
                || token.starts_with("all'")
            {
                score += 1;
            }
        }
        if score > 0 && best.map_or(true, |(_, best_score)| score > best_score) {
            best = Some((*lang, score));
        }
    }
    best.map(|(lang, _)| lang)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_language_from_common_words() {
        assert_eq!(detect_language("cerca notizie sull'intelligenza artificiale"), Some(Lang::It));
        assert_eq!(detect_language("search for artificial intelligence news"), Some(Lang::En));
        assert_eq!(detect_language("Suche nachrichten über das wetter"), Some(Lang::De));
        assert_eq!(detect_language("converti 10 chilometri in miglia"), Some(Lang::It));
        assert_eq!(detect_language("berechne 125 mal 34"), Some(Lang::De));
        assert_eq!(detect_language("125 * 34"), None);
    }

    #[test]
    fn language_codes_roundtrip() {
        for lang in [Lang::En, Lang::It, Lang::De] {
            assert_eq!(Lang::from_code(lang.code()), Some(lang));
        }
        assert_eq!(Lang::from_code("fr"), None);
    }
}
