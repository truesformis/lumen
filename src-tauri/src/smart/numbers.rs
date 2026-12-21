//! Locale-aware number parsing and result formatting shared by the calculator,
//! unit converter and currency converter.

/// Parse a number that may use English or continental-European separators.
///
/// Rules:
/// - Both `.` and `,`: the last separator is the decimal separator, the other
///   one groups thousands (`1,234.56` and `1.234,56` both become 1234.56).
/// - One separator appearing once: exactly three digits after it (and a
///   non-zero integer part of up to three digits) means thousands (`1,000`);
///   otherwise it is a decimal separator (`12,5` → 12.5, `0.125` → 0.125).
/// - One separator appearing more than once: it groups thousands
///   (`1.234.567`).
pub fn parse_number(raw: &str) -> Option<f64> {
    let token = raw.trim();
    if token.is_empty() || token.len() > 48 {
        return None;
    }
    let (sign, body) = if let Some(rest) = token.strip_prefix('-') {
        (-1.0, rest)
    } else if let Some(rest) = token.strip_prefix('+') {
        (1.0, rest)
    } else {
        (1.0, token)
    };
    if body.is_empty() || !body.chars().all(|c| c.is_ascii_digit() || c == '.' || c == ',') {
        return None;
    }
    let digits = body.chars().filter(|c| c.is_ascii_digit()).count();
    if digits == 0 || digits > 15 {
        return None;
    }
    let dots = body.matches('.').count();
    let commas = body.matches(',').count();

    let normalized: String;
    if dots > 0 && commas > 0 {
        let decimal = if body.rfind('.') > body.rfind(',') { '.' } else { ',' };
        let group = if decimal == '.' { ',' } else { '.' };
        let (int_part, frac_part) = body.rsplit_once(decimal)?;
        if frac_part.is_empty() || frac_part.contains(group) || !int_part.chars().all(|c| c.is_ascii_digit() || c == group) {
            return None;
        }
        let int_clean: String = int_part.chars().filter(|c| *c != group).collect();
        if int_clean.is_empty() {
            return None;
        }
        normalized = format!("{int_clean}.{frac_part}");
    } else if dots == 1 || commas == 1 {
        let sep = if dots == 1 { '.' } else { ',' };
        let (int_part, frac_part) = body.split_once(sep)?;
        if frac_part.contains('.') || frac_part.contains(',') {
            return None;
        }
        // ".5" or ",5" is a leading-decimal number.
        if int_part.is_empty() && !frac_part.is_empty() && digits < 3 {
            return None;
        }
        let thousands = frac_part.len() == 3
            && !int_part.is_empty()
            && int_part.len() <= 3
            && int_part != "0";
        if thousands {
            normalized = format!("{int_part}{frac_part}");
        } else {
            let int_value = if int_part.is_empty() { "0" } else { int_part };
            normalized = format!("{int_value}.{frac_part}");
        }
    } else if dots > 1 || commas > 1 {
        let sep = if dots > 1 { '.' } else { ',' };
        let groups: Vec<&str> = body.split(sep).collect();
        if groups.iter().any(|g| g.is_empty() || !g.chars().all(|c| c.is_ascii_digit())) {
            return None;
        }
        if groups[1..].iter().any(|g| g.len() != 3) {
            return None;
        }
        normalized = groups.concat();
    } else {
        normalized = body.to_string();
    }

    let value = normalized.parse::<f64>().ok()?;
    if !value.is_finite() {
        return None;
    }
    Some(sign * value)
}

/// Split a leading numeric literal from an attached unit, such as `10km` or
/// `-40°C`. Returns the number and the remaining text.
pub fn split_leading_number(text: &str) -> Option<(f64, &str)> {
    let trimmed = text.trim_start();
    let bytes = trimmed.as_bytes();
    let mut end = 0usize;
    if end < bytes.len() && (bytes[end] == b'+' || bytes[end] == b'-') {
        end += 1;
    }
    let mut seen_digit = false;
    while end < bytes.len() {
        let c = bytes[end];
        if c.is_ascii_digit() {
            seen_digit = true;
            end += 1;
        } else if c == b'.' || c == b',' {
            end += 1;
        } else {
            break;
        }
    }
    while end > 0 && !bytes[end - 1].is_ascii_digit() {
        end -= 1;
    }
    if !seen_digit || end == 0 {
        return None;
    }
    let number = parse_number(&trimmed[..end])?;
    Some((number, &trimmed[end..]))
}

fn trim_decimal(text: &mut String) {
    if text.contains('.') {
        while text.ends_with('0') {
            text.pop();
        }
        if text.ends_with('.') {
            text.pop();
        }
    }
    if text == "-0" {
        *text = "0".into();
    }
}

/// Format a calculation or conversion result with 7 significant digits and no
/// trailing zeros, so float noise such as 0.49999999999999994 becomes 0.5.
pub fn format_number(value: f64) -> String {
    if !value.is_finite() {
        return value.to_string();
    }
    if value == 0.0 || value.abs() < 1e-12 {
        return "0".into();
    }
    let abs = value.abs();
    if abs >= 1e15 || abs < 1e-7 {
        let text = format!("{value:.6e}");
        // Drop zeros in the mantissa: 1.500000e3 -> 1.5e3
        let (mantissa, exponent) = text.split_once('e').unwrap_or((&text, "0"));
        let mut mantissa = mantissa.to_string();
        trim_decimal(&mut mantissa);
        return format!("{mantissa}e{exponent}");
    }
    let digits_before = abs.log10().floor() as i32 + 1;
    let decimals = (7 - digits_before).clamp(0, 12) as usize;
    let mut text = format!("{value:.decimals$}");
    trim_decimal(&mut text);
    text
}

/// Currency amounts keep two decimals (four or six for small values).
pub fn format_currency(value: f64) -> String {
    let abs = value.abs();
    let decimals = if abs >= 1.0 || value == 0.0 {
        2
    } else if abs >= 0.01 {
        4
    } else {
        6
    };
    let mut text = format!("{value:.decimals$}");
    if text == "-0.00" {
        text = text.trim_start_matches('-').to_string();
    }
    text
}

/// Exchange rates keep four decimals for normal values and more for small
/// ones.
pub fn format_rate(rate: f64) -> String {
    if rate >= 0.01 {
        format!("{rate:.4}")
    } else if rate >= 0.0001 {
        format!("{rate:.6}")
    } else {
        format!("{rate:.8}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_english_and_localized_numbers() {
        assert_eq!(parse_number("125"), Some(125.0));
        assert_eq!(parse_number("12.5"), Some(12.5));
        assert_eq!(parse_number("12,5"), Some(12.5));
        assert_eq!(parse_number("0.125"), Some(0.125));
        assert_eq!(parse_number("1,000"), Some(1000.0));
        assert_eq!(parse_number("1.234.567"), Some(1_234_567.0));
        assert_eq!(parse_number("1,234.56"), Some(1234.56));
        assert_eq!(parse_number("1.234,56"), Some(1234.56));
        assert_eq!(parse_number("-40"), Some(-40.0));
        assert_eq!(parse_number("+3,25"), Some(3.25));
        assert_eq!(parse_number("abc"), None);
        assert_eq!(parse_number("12..5"), None);
        assert_eq!(parse_number(""), None);
    }

    #[test]
    fn splits_numbers_attached_to_units() {
        assert_eq!(split_leading_number("10km"), Some((10.0, "km")));
        assert_eq!(split_leading_number("-40°C"), Some((-40.0, "°C")));
        assert_eq!(split_leading_number("12,5kg"), Some((12.5, "kg")));
        assert_eq!(split_leading_number("km"), None);
    }

    #[test]
    fn formats_numbers_without_float_noise() {
        assert_eq!(format_number(0.49999999999999994), "0.5");
        assert_eq!(format_number(1024.0), "1024");
        assert_eq!(format_number(-0.0), "0");
        assert_eq!(format_number(6.213711922373339), "6.213712");
        assert_eq!(format_number(1.0 / 3.0), "0.3333333");
        assert_eq!(format_currency(29.296875), "29.30");
        assert_eq!(format_currency(0.012345), "0.0123");
        assert_eq!(format_rate(1.172), "1.1720");
    }
}
