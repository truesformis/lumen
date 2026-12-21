//! Deterministic calculator: a small tokenizer and recursive-descent parser.
//! No `eval`, no dynamic code and no network access.

use super::languages::{CALC_OPERATORS, CALC_PREFIXES, PERCENT_OF_PHRASES};
use super::numbers::{format_number, parse_number};
use super::{strip_prefixes, SmartResult};

#[derive(Debug, Clone, PartialEq)]
enum Token {
    Num(f64),
    Ident(String),
    Plus,
    Minus,
    Mul,
    Div,
    Pow,
    LParen,
    RParen,
    Percent,
}

const FUNCTIONS: &[&str] = &[
    "sqrt", "cbrt", "abs", "sin", "cos", "tan", "asin", "acos", "atan", "log", "ln", "log2",
    "exp", "round", "floor", "ceil",
];

const CONSTANTS: &[&str] = &["pi", "e", "tau"];

fn success(original: &str, value: f64) -> SmartResult {
    let text = format_number(value);
    SmartResult {
        id: "smart-calculator".into(),
        category: "calculator".into(),
        title: text.clone(),
        subtitle: original.to_string(),
        badge: "Calculator".into(),
        copy_value: text,
        status: None,
        status_label: None,
        detail: None,
        provider: None,
        rate_date: None,
        last_success_at: None,
        command: None,
    }
}

fn error(original: &str, detail: &str) -> SmartResult {
    SmartResult {
        id: "smart-calculator".into(),
        category: "calculator".into(),
        title: "Invalid expression".into(),
        subtitle: original.to_string(),
        badge: "Calculator".into(),
        copy_value: String::new(),
        status: Some("error".into()),
        status_label: None,
        detail: Some(detail.to_string()),
        provider: None,
        rate_date: None,
        last_success_at: None,
        command: None,
    }
}

/// Replace spoken operators (per, times, mal, plus, geteilt durch, ...) with
/// symbols. Whole words only, longest phrases first.
fn replace_word_operators(input: &str) -> String {
    let mut pairs: Vec<(Vec<&str>, &str)> = CALC_OPERATORS
        .iter()
        .map(|(phrase, symbol)| (phrase.split_whitespace().collect(), *symbol))
        .collect();
    pairs.sort_by(|a, b| {
        b.0.len()
            .cmp(&a.0.len())
            .then(
                b.0.iter()
                    .map(|w| w.chars().count())
                    .sum::<usize>()
                    .cmp(&a.0.iter().map(|w| w.chars().count()).sum::<usize>()),
            )
    });
    let words: Vec<&str> = input.split_whitespace().collect();
    let mut out: Vec<String> = Vec::new();
    let mut i = 0;
    while i < words.len() {
        let mut matched: Option<(usize, &str)> = None;
        for (phrase, symbol) in &pairs {
            if i + phrase.len() <= words.len()
                && phrase
                    .iter()
                    .enumerate()
                    .all(|(k, word)| words[i + k] == *word)
            {
                matched = Some((phrase.len(), *symbol));
                break;
            }
        }
        if let Some((len, symbol)) = matched {
            out.push(symbol.to_string());
            i += len;
        } else {
            out.push(words[i].to_string());
            i += 1;
        }
    }
    out.join(" ")
}

fn normalize_symbols(input: &str) -> String {
    input
        .replace('×', " * ")
        .replace('÷', " / ")
        .replace('−', "-")
        .replace('–', "-")
}

fn tokenize(input: &str) -> Result<Vec<Token>, String> {
    let chars: Vec<char> = input.chars().collect();
    let mut tokens: Vec<Token> = Vec::new();
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        if c.is_whitespace() {
            i += 1;
            continue;
        }
        if c.is_ascii_digit() || c == '.' || c == ',' {
            let start = i;
            while i < chars.len()
                && (chars[i].is_ascii_digit() || chars[i] == '.' || chars[i] == ',')
            {
                i += 1;
            }
            let raw: String = chars[start..i].iter().collect();
            let value = parse_number(&raw).ok_or_else(|| format!("Invalid number “{raw}”."))?;
            tokens.push(Token::Num(value));
            continue;
        }
        if c.is_alphabetic() || c == '_' {
            let start = i;
            while i < chars.len() && (chars[i].is_alphanumeric() || chars[i] == '_') {
                i += 1;
            }
            let raw: String = chars[start..i].iter().collect();
            let lower = raw.to_lowercase();
            let name = if lower == "π" { "pi".to_string() } else { lower };
            tokens.push(Token::Ident(name));
            continue;
        }
        let token = match c {
            '+' => Token::Plus,
            '-' => Token::Minus,
            '*' => Token::Mul,
            '/' => Token::Div,
            '^' => Token::Pow,
            '(' => Token::LParen,
            ')' => Token::RParen,
            '%' => Token::Percent,
            _ => return Err(format!("Unexpected character “{c}”.")),
        };
        tokens.push(token);
        i += 1;
    }
    Ok(tokens)
}

fn check_finite(value: f64) -> Result<f64, String> {
    if value.is_finite() {
        Ok(value)
    } else {
        Err("The result is not a real number.".into())
    }
}

fn apply_function(name: &str, x: f64) -> Result<f64, String> {
    let radians = x.to_radians();
    let out = match name {
        "sqrt" => {
            if x < 0.0 {
                return Err("The square root of a negative number is not real.".into());
            }
            x.sqrt()
        }
        "cbrt" => x.cbrt(),
        "abs" => x.abs(),
        "sin" => radians.sin(),
        "cos" => radians.cos(),
        "tan" => radians.tan(),
        "asin" => {
            if !(-1.0..=1.0).contains(&x) {
                return Err("asin needs a value between -1 and 1.".into());
            }
            x.asin().to_degrees()
        }
        "acos" => {
            if !(-1.0..=1.0).contains(&x) {
                return Err("acos needs a value between -1 and 1.".into());
            }
            x.acos().to_degrees()
        }
        "atan" => x.atan().to_degrees(),
        "log" => {
            if x <= 0.0 {
                return Err("log needs a positive number.".into());
            }
            x.log10()
        }
        "ln" => {
            if x <= 0.0 {
                return Err("ln needs a positive number.".into());
            }
            x.ln()
        }
        "log2" => {
            if x <= 0.0 {
                return Err("log2 needs a positive number.".into());
            }
            x.log2()
        }
        "exp" => x.exp(),
        "round" => x.round(),
        "floor" => x.floor(),
        "ceil" => x.ceil(),
        _ => return Err(format!("Unknown function “{name}”.")),
    };
    check_finite(out)
}

fn constant_value(name: &str) -> f64 {
    match name {
        "pi" => std::f64::consts::PI,
        "e" => std::f64::consts::E,
        "tau" => std::f64::consts::TAU,
        _ => f64::NAN,
    }
}

struct Parser {
    tokens: Vec<Token>,
    pos: usize,
}

impl Parser {
    fn peek(&self) -> Option<&Token> {
        self.tokens.get(self.pos)
    }

    fn next(&mut self) -> Option<Token> {
        let token = self.tokens.get(self.pos).cloned();
        if token.is_some() {
            self.pos += 1;
        }
        token
    }

    fn parse_expression(&mut self) -> Result<f64, String> {
        let mut value = self.parse_term()?;
        loop {
            match self.peek() {
                Some(Token::Plus) => {
                    self.pos += 1;
                    value += self.parse_term()?;
                }
                Some(Token::Minus) => {
                    self.pos += 1;
                    value -= self.parse_term()?;
                }
                _ => break,
            }
        }
        check_finite(value)
    }

    fn parse_term(&mut self) -> Result<f64, String> {
        let mut value = self.parse_unary()?;
        loop {
            match self.peek() {
                Some(Token::Mul) => {
                    self.pos += 1;
                    value *= self.parse_unary()?;
                }
                Some(Token::Div) => {
                    self.pos += 1;
                    let divisor = self.parse_unary()?;
                    if divisor == 0.0 {
                        return Err("Division by zero.".into());
                    }
                    value /= divisor;
                }
                _ => break,
            }
        }
        check_finite(value)
    }

    fn parse_unary(&mut self) -> Result<f64, String> {
        match self.peek() {
            Some(Token::Plus) => {
                self.pos += 1;
                self.parse_unary()
            }
            Some(Token::Minus) => {
                self.pos += 1;
                Ok(-self.parse_unary()?)
            }
            _ => self.parse_power(),
        }
    }

    fn parse_power(&mut self) -> Result<f64, String> {
        let base = self.parse_postfix()?;
        if matches!(self.peek(), Some(Token::Pow)) {
            self.pos += 1;
            let exponent = self.parse_unary()?;
            return check_finite(base.powf(exponent));
        }
        Ok(base)
    }

    fn parse_postfix(&mut self) -> Result<f64, String> {
        let mut value = self.parse_primary()?;
        while matches!(self.peek(), Some(Token::Percent)) {
            self.pos += 1;
            value /= 100.0;
        }
        Ok(value)
    }

    fn parse_primary(&mut self) -> Result<f64, String> {
        match self.next() {
            Some(Token::Num(value)) => Ok(value),
            Some(Token::LParen) => {
                let value = self.parse_expression()?;
                match self.next() {
                    Some(Token::RParen) => Ok(value),
                    _ => Err("Missing closing parenthesis.".into()),
                }
            }
            Some(Token::Ident(name)) => {
                if matches!(self.peek(), Some(Token::LParen)) {
                    if !FUNCTIONS.contains(&name.as_str()) {
                        return Err(format!("Unknown function “{name}”."));
                    }
                    self.pos += 1;
                    let argument = self.parse_expression()?;
                    match self.next() {
                        Some(Token::RParen) => apply_function(&name, argument),
                        _ => Err("Missing closing parenthesis.".into()),
                    }
                } else if CONSTANTS.contains(&name.as_str()) {
                    Ok(constant_value(&name))
                } else if FUNCTIONS.contains(&name.as_str()) {
                    Err(format!("Expected “(” after “{name}”."))
                } else {
                    Err(format!("Unknown name “{name}”."))
                }
            }
            Some(Token::RParen) => Err("Unexpected closing parenthesis.".into()),
            Some(_) | None => Err("Incomplete expression.".into()),
        }
    }
}

/// Try to interpret the query as a calculation. Returns `None` when the text
/// is not a mathematical request, so normal search keeps working.
pub fn try_evaluate(query: &str) -> Option<SmartResult> {
    let original = query.trim();
    if original.is_empty() {
        return None;
    }
    let mut work = normalize_symbols(&original.to_lowercase());
    while let Some(stripped) = work.trim_end().strip_suffix(['=', '?']) {
        work = stripped.trim_end().to_string();
    }
    if work.trim().is_empty() {
        return None;
    }
    let (mut body, explicit) = strip_prefixes(work.trim().to_string(), CALC_PREFIXES);
    if body.is_empty() {
        return None;
    }

    // "15% of 240" in English, Italian and German.
    let mut percent_mode = false;
    for phrase in PERCENT_OF_PHRASES {
        if let Some(index) = body.find(phrase) {
            let left = body[..index].trim().to_string();
            let right = body[index + phrase.len()..].trim().to_string();
            if let Some(percent) = parse_number(&left) {
                if right.is_empty() {
                    if explicit {
                        return Some(error(original, "Incomplete expression."));
                    }
                    return None;
                }
                let right_expr = replace_word_operators(&normalize_symbols(&right));
                body = format!("({percent}) / 100 * ({right_expr})");
                percent_mode = true;
                break;
            }
        }
    }
    if !percent_mode {
        body = replace_word_operators(&body);
    }

    let tokens = match tokenize(&body) {
        Ok(tokens) => tokens,
        Err(message) => {
            if explicit {
                return Some(error(original, &message));
            }
            return None;
        }
    };
    if tokens.is_empty() {
        return None;
    }

    let mut has_number = false;
    let mut has_operator = percent_mode;
    let mut unknown_ident: Option<String> = None;
    let mut has_constant = false;
    for (index, token) in tokens.iter().enumerate() {
        match token {
            Token::Num(_) => has_number = true,
            Token::Ident(name) => {
                let is_call = tokens.get(index + 1) == Some(&Token::LParen);
                if is_call && FUNCTIONS.contains(&name.as_str()) {
                    has_operator = true;
                } else if !is_call && CONSTANTS.contains(&name.as_str()) {
                    has_constant = true;
                } else if is_call && !FUNCTIONS.contains(&name.as_str()) {
                    if unknown_ident.is_none() {
                        unknown_ident = Some(format!("Unknown function “{name}”."));
                    }
                } else if FUNCTIONS.contains(&name.as_str()) && !is_call {
                    if unknown_ident.is_none() {
                        unknown_ident = Some(format!("Expected “(” after “{name}”."));
                    }
                } else if unknown_ident.is_none() {
                    unknown_ident = Some(format!("Unknown name “{name}”."));
                }
            }
            Token::Plus
            | Token::Minus
            | Token::Mul
            | Token::Div
            | Token::Pow
            | Token::Percent => has_operator = true,
            _ => {}
        }
    }

    if let Some(message) = unknown_ident {
        // Without an explicit request or any number, let normal search run.
        if explicit && has_number {
            return Some(error(original, &message));
        }
        return None;
    }
    // A bare "pi" or "tau" is a calculation; a single "e" stays a search
    // query because it is far more likely to be a name or a word.
    let named_constant = tokens.iter().any(|token| {
        matches!(token, Token::Ident(name) if name == "pi" || name == "tau")
    });
    if !explicit && !has_operator && !named_constant {
        return None;
    }
    if explicit && !has_number && !has_constant {
        return None;
    }

    let mut parser = Parser { tokens, pos: 0 };
    match parser.parse_expression() {
        Ok(value) => {
            if parser.pos != parser.tokens.len() {
                let message = "Unexpected input after the expression.".to_string();
                if explicit || has_operator {
                    return Some(error(original, &message));
                }
                return None;
            }
            Some(success(original, value))
        }
        Err(message) => {
            if !explicit && !has_operator {
                return None;
            }
            Some(error(original, &message))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn value_of(query: &str) -> String {
        let result = try_evaluate(query).unwrap_or_else(|| panic!("no result for {query:?}"));
        assert_ne!(result.status.as_deref(), Some("error"), "{query:?} failed: {:?}", result.detail);
        result.copy_value
    }

    fn detail_of(query: &str) -> String {
        let result = try_evaluate(query).unwrap_or_else(|| panic!("no result for {query:?}"));
        assert_eq!(result.status.as_deref(), Some("error"), "{query:?} should be an error");
        assert!(result.copy_value.is_empty());
        result.detail.unwrap_or_default()
    }

    #[test]
    fn evaluates_required_examples() {
        assert_eq!(value_of("125 * 34"), "4250");
        assert_eq!(value_of("sqrt(144)"), "12");
        assert_eq!(value_of("15% of 240"), "36");
        assert_eq!(value_of("(25 + 15) / 2"), "20");
        assert_eq!(value_of("2^10"), "1024");
        assert_eq!(value_of("sin(30)"), "0.5");
        assert_eq!(value_of("log(100)"), "2");
    }

    #[test]
    fn respects_precedence_unary_and_decimals() {
        assert_eq!(value_of("2 + 3 * 4"), "14");
        assert_eq!(value_of("(2 + 3) * 4"), "20");
        assert_eq!(value_of("2^3^2"), "512");
        assert_eq!(value_of("-2^2"), "-4");
        assert_eq!(value_of("2^-1"), "0.5");
        assert_eq!(value_of("10 / 4"), "2.5");
        assert_eq!(value_of("1,5 + 2,25"), "3.75");
        assert_eq!(value_of("1.234,5 + 0,5"), "1235");
        assert_eq!(value_of("50%"), "0.5");
        assert_eq!(value_of("200 * 10%"), "20");
        assert_eq!(value_of("pi"), "3.141593");
        assert_eq!(value_of("cos(60)"), "0.5");
        assert_eq!(value_of("ln(e)"), "1");
        assert_eq!(value_of("abs(-7) + round(2.6) + ceil(1.1) + floor(1.9)"), "13");
        assert_eq!(value_of("125 × 34"), "4250");
    }

    #[test]
    fn understands_english_italian_and_german_words() {
        assert_eq!(value_of("calculate 125 times 34"), "4250");
        assert_eq!(value_of("calcola 125 per 34"), "4250");
        assert_eq!(value_of("quanto fanno 15 percento di 240"), "36");
        assert_eq!(value_of("quanto fa 2 più 3"), "5");
        assert_eq!(value_of("berechne 125 mal 34"), "4250");
        assert_eq!(value_of("was ist 100 geteilt durch 4"), "25");
        assert_eq!(value_of("15 prozent von 240"), "36");
        assert_eq!(value_of("wandle 2 hoch 10"), "1024");
        let result = try_evaluate("Quanto fa 125 per 34?").unwrap();
        assert_eq!(result.title, "4250");
        // The original query is preserved.
        assert_eq!(result.subtitle, "Quanto fa 125 per 34?");
    }

    #[test]
    fn reports_clear_errors() {
        assert_eq!(detail_of("1 / 0"), "Division by zero.");
        assert_eq!(detail_of("5 +"), "Incomplete expression.");
        assert_eq!(detail_of("(2 + 3"), "Missing closing parenthesis.");
        assert_eq!(detail_of("2 +* 3"), "Incomplete expression.");
        assert_eq!(detail_of("sqrt(-4)"), "The square root of a negative number is not real.");
        assert_eq!(detail_of("log(0)"), "log needs a positive number.");
        assert!(detail_of("calcola foo + 2").contains("Unknown name"));
        assert!(detail_of("calcola nope(4)").contains("Unknown function"));
        assert!(detail_of("asin(2)").contains("between -1 and 1"));
    }

    #[test]
    fn leaves_normal_search_queries_alone() {
        for query in [
            "report 2024",
            "chrome",
            "artificial intelligence news",
            "C++ 20",
            "the capital of france",
            "what is the capital of france",
            "file.txt",
            "photo 2024-12-21 10.30.00",
            "invoice_100%_paid",
            "",
            "   ",
        ] {
            assert!(try_evaluate(query).is_none(), "{query:?} should not be a calculation");
        }
    }
}
