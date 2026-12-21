//! Deterministic unit converter (length, mass, temperature, speed, area,
//! volume, time, data storage, energy, pressure) with multilingual unit names.

use super::languages::{CONVERT_CONNECTORS, CONVERT_PREFIXES, CONVERT_SUFFIXES, UNIT_ARTICLES};
use super::numbers::format_number;
use super::{parse_amount_leading, strip_prefixes, SmartResult};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Dimension {
    Length,
    Mass,
    Temperature,
    Speed,
    Area,
    Volume,
    Time,
    Data,
    Energy,
    Pressure,
}

impl Dimension {
    pub fn label(self) -> &'static str {
        match self {
            Dimension::Length => "Length",
            Dimension::Mass => "Mass",
            Dimension::Temperature => "Temperature",
            Dimension::Speed => "Speed",
            Dimension::Area => "Area",
            Dimension::Volume => "Volume",
            Dimension::Time => "Time",
            Dimension::Data => "Data",
            Dimension::Energy => "Energy",
            Dimension::Pressure => "Pressure",
        }
    }
}

struct Unit {
    id: &'static str,
    dim: Dimension,
    /// Size of one unit in the dimension's base unit (metre, kilogram, m/s,
    /// square metre, litre, second, byte, joule, pascal). Temperatures use
    /// dedicated formulas instead.
    factor: f64,
    symbol: &'static str,
}

macro_rules! unit {
    ($id:expr, $dim:expr, $factor:expr, $symbol:expr) => {
        Unit {
            id: $id,
            dim: $dim,
            factor: $factor,
            symbol: $symbol,
        }
    };
}

const UNITS: &[Unit] = &[
    // Length (base: metre)
    unit!("m", Dimension::Length, 1.0, "m"),
    unit!("km", Dimension::Length, 1000.0, "km"),
    unit!("cm", Dimension::Length, 0.01, "cm"),
    unit!("mm", Dimension::Length, 0.001, "mm"),
    unit!("mi", Dimension::Length, 1609.344, "mi"),
    unit!("yd", Dimension::Length, 0.9144, "yd"),
    unit!("ft", Dimension::Length, 0.3048, "ft"),
    unit!("in", Dimension::Length, 0.0254, "in"),
    unit!("nmi", Dimension::Length, 1852.0, "nmi"),
    // Mass (base: kilogram)
    unit!("kg", Dimension::Mass, 1.0, "kg"),
    unit!("g", Dimension::Mass, 0.001, "g"),
    unit!("mg", Dimension::Mass, 0.000001, "mg"),
    unit!("t", Dimension::Mass, 1000.0, "t"),
    unit!("lb", Dimension::Mass, 0.45359237, "lb"),
    unit!("oz", Dimension::Mass, 0.028349523125, "oz"),
    unit!("st", Dimension::Mass, 6.35029318, "st"),
    // Temperature (formulas)
    unit!("c", Dimension::Temperature, 1.0, "°C"),
    unit!("f", Dimension::Temperature, 1.0, "°F"),
    unit!("k", Dimension::Temperature, 1.0, "K"),
    // Speed (base: metre per second)
    unit!("mps", Dimension::Speed, 1.0, "m/s"),
    unit!("kmh", Dimension::Speed, 1.0 / 3.6, "km/h"),
    unit!("mph", Dimension::Speed, 0.44704, "mph"),
    unit!("knot", Dimension::Speed, 0.5144444444444445, "kn"),
    // Area (base: square metre)
    unit!("m2", Dimension::Area, 1.0, "m²"),
    unit!("km2", Dimension::Area, 1_000_000.0, "km²"),
    unit!("cm2", Dimension::Area, 0.0001, "cm²"),
    unit!("ha", Dimension::Area, 10_000.0, "ha"),
    unit!("acre", Dimension::Area, 4046.8564224, "acre"),
    unit!("ft2", Dimension::Area, 0.09290304, "ft²"),
    unit!("in2", Dimension::Area, 0.00064516, "in²"),
    // Volume (base: litre)
    unit!("l", Dimension::Volume, 1.0, "L"),
    unit!("ml", Dimension::Volume, 0.001, "mL"),
    unit!("m3", Dimension::Volume, 1000.0, "m³"),
    unit!("gal", Dimension::Volume, 3.785411784, "gal"),
    unit!("qt", Dimension::Volume, 0.946352946, "qt"),
    unit!("pt", Dimension::Volume, 0.473176473, "pt"),
    unit!("cup", Dimension::Volume, 0.2365882365, "cup"),
    unit!("floz", Dimension::Volume, 0.0295735295625, "fl oz"),
    unit!("tbsp", Dimension::Volume, 0.01478676478125, "tbsp"),
    unit!("tsp", Dimension::Volume, 0.00492892159375, "tsp"),
    // Time (base: second)
    unit!("s", Dimension::Time, 1.0, "s"),
    unit!("ms", Dimension::Time, 0.001, "ms"),
    unit!("min", Dimension::Time, 60.0, "min"),
    unit!("h", Dimension::Time, 3600.0, "h"),
    unit!("day", Dimension::Time, 86_400.0, "day"),
    unit!("week", Dimension::Time, 604_800.0, "week"),
    unit!("month", Dimension::Time, 2_629_746.0, "month"),
    unit!("year", Dimension::Time, 31_557_600.0, "year"),
    // Data storage (base: byte; KB/MB/GB/TB are decimal, KiB/MiB/GiB/TiB binary)
    unit!("bit", Dimension::Data, 0.125, "bit"),
    unit!("byte", Dimension::Data, 1.0, "B"),
    unit!("kb", Dimension::Data, 1_000.0, "KB"),
    unit!("mb", Dimension::Data, 1_000_000.0, "MB"),
    unit!("gb", Dimension::Data, 1_000_000_000.0, "GB"),
    unit!("tb", Dimension::Data, 1_000_000_000_000.0, "TB"),
    unit!("kib", Dimension::Data, 1024.0, "KiB"),
    unit!("mib", Dimension::Data, 1_048_576.0, "MiB"),
    unit!("gib", Dimension::Data, 1_073_741_824.0, "GiB"),
    unit!("tib", Dimension::Data, 1_099_511_627_776.0, "TiB"),
    // Energy (base: joule)
    unit!("j", Dimension::Energy, 1.0, "J"),
    unit!("kj", Dimension::Energy, 1000.0, "kJ"),
    unit!("cal", Dimension::Energy, 4.184, "cal"),
    unit!("kcal", Dimension::Energy, 4184.0, "kcal"),
    unit!("wh", Dimension::Energy, 3600.0, "Wh"),
    unit!("kwh", Dimension::Energy, 3_600_000.0, "kWh"),
    unit!("ev", Dimension::Energy, 1.602176634e-19, "eV"),
    unit!("btu", Dimension::Energy, 1055.05585262, "BTU"),
    // Pressure (base: pascal)
    unit!("pa", Dimension::Pressure, 1.0, "Pa"),
    unit!("kpa", Dimension::Pressure, 1000.0, "kPa"),
    unit!("mpa", Dimension::Pressure, 1_000_000.0, "MPa"),
    unit!("bar", Dimension::Pressure, 100_000.0, "bar"),
    unit!("atm", Dimension::Pressure, 101_325.0, "atm"),
    unit!("psi", Dimension::Pressure, 6894.757293168, "psi"),
    unit!("mmhg", Dimension::Pressure, 133.322387415, "mmHg"),
    unit!("torr", Dimension::Pressure, 133.322368421, "torr"),
];

/// Lower-case, whitespace-collapsed alias → unit id. Includes English, Italian
/// and German names, symbols and plurals.
const UNIT_ALIASES: &[(&str, &str)] = &[
    // Length
    ("m", "m"), ("metro", "m"), ("metri", "m"), ("meter", "m"), ("meters", "m"), ("metre", "m"), ("metres", "m"),
    ("km", "km"), ("kilometer", "km"), ("kilometers", "km"), ("kilometre", "km"), ("kilometres", "km"), ("chilometro", "km"), ("chilometri", "km"), ("kilometro", "km"), ("kilometri", "km"),
    ("cm", "cm"), ("centimeter", "cm"), ("centimeters", "cm"), ("centimetre", "cm"), ("centimetres", "cm"), ("centimetro", "cm"), ("centimetri", "cm"),
    ("mm", "mm"), ("millimeter", "mm"), ("millimeters", "mm"), ("millimetre", "mm"), ("millimetres", "mm"), ("millimetro", "mm"), ("millimetri", "mm"),
    ("mi", "mi"), ("mile", "mi"), ("miles", "mi"), ("miglio", "mi"), ("miglia", "mi"), ("meile", "mi"), ("meilen", "mi"),
    ("yd", "yd"), ("yard", "yd"), ("yards", "yd"), ("iarda", "yd"), ("iarde", "yd"),
    ("ft", "ft"), ("foot", "ft"), ("feet", "ft"), ("piede", "ft"), ("piedi", "ft"), ("fuß", "ft"), ("fuss", "ft"),
    ("in", "in"), ("inch", "in"), ("inches", "in"), ("pollice", "in"), ("pollici", "in"), ("zoll", "in"),
    ("nmi", "nmi"), ("nautical mile", "nmi"), ("nautical miles", "nmi"), ("miglio nautico", "nmi"), ("miglia nautiche", "nmi"), ("seemeile", "nmi"), ("seemeilen", "nmi"),
    // Mass
    ("kg", "kg"), ("kilogram", "kg"), ("kilograms", "kg"), ("kilogramme", "kg"), ("chilogrammo", "kg"), ("chilogrammi", "kg"), ("kilogramm", "kg"), ("kilo", "kg"), ("chili", "kg"),
    ("g", "g"), ("gram", "g"), ("grams", "g"), ("grammo", "g"), ("grammi", "g"), ("gramm", "g"),
    ("mg", "mg"), ("milligram", "mg"), ("milligrams", "mg"), ("milligrammo", "mg"), ("milligrammi", "mg"),
    ("t", "t"), ("ton", "t"), ("tons", "t"), ("tonne", "t"), ("tonnes", "t"), ("tonnellata", "t"), ("tonnellate", "t"),
    ("lb", "lb"), ("lbs", "lb"), ("pound", "lb"), ("pounds", "lb"), ("libbra", "lb"), ("libbre", "lb"), ("pfund", "lb"),
    ("oz", "oz"), ("ounce", "oz"), ("ounces", "oz"), ("oncia", "oz"), ("once", "oz"), ("unze", "oz"),
    ("st", "st"), ("stone", "st"), ("stones", "st"),
    // Temperature
    ("c", "c"), ("°c", "c"), ("celsius", "c"), ("centigradi", "c"), ("grado centigrado", "c"), ("gradi centigradi", "c"), ("grad celsius", "c"), ("gradi celsius", "c"), ("celsiusgrad", "c"),
    ("f", "f"), ("°f", "f"), ("fahrenheit", "f"), ("gradi fahrenheit", "f"), ("grad fahrenheit", "f"),
    ("k", "k"), ("kelvin", "k"), ("gradi kelvin", "k"),
    // Speed
    ("m/s", "mps"), ("mps", "mps"), ("meters per second", "mps"), ("metres per second", "mps"), ("metri al secondo", "mps"), ("meter pro sekunde", "mps"),
    ("km/h", "kmh"), ("kmh", "kmh"), ("kph", "kmh"), ("kilometers per hour", "kmh"), ("kilometres per hour", "kmh"), ("kilometer pro stunde", "kmh"), ("chilometri orari", "kmh"), ("chilometri all'ora", "kmh"), ("km orari", "kmh"),
    ("mph", "mph"), ("miles per hour", "mph"), ("meilen pro stunde", "mph"), ("miglia orarie", "mph"), ("miglia all'ora", "mph"),
    ("kn", "knot"), ("knot", "knot"), ("knots", "knot"), ("nodo", "knot"), ("nodi", "knot"),
    // Area
    ("m2", "m2"), ("m²", "m2"), ("square meter", "m2"), ("square meters", "m2"), ("square metre", "m2"), ("square metres", "m2"), ("metro quadro", "m2"), ("metri quadri", "m2"), ("quadratmeter", "m2"),
    ("km2", "km2"), ("km²", "km2"), ("square kilometer", "km2"), ("square kilometers", "km2"), ("chilometro quadrato", "km2"), ("chilometri quadrati", "km2"), ("quadratkilometer", "km2"),
    ("cm2", "cm2"), ("cm²", "cm2"), ("square centimeter", "cm2"), ("square centimeters", "cm2"), ("centimetro quadrato", "cm2"), ("centimetri quadrati", "cm2"),
    ("ha", "ha"), ("hectare", "ha"), ("hectares", "ha"), ("ettaro", "ha"), ("ettari", "ha"), ("hektar", "ha"),
    ("acre", "acre"), ("acres", "acre"), ("acro", "acre"), ("acri", "acre"),
    ("ft2", "ft2"), ("ft²", "ft2"), ("square foot", "ft2"), ("square feet", "ft2"), ("piede quadrato", "ft2"), ("piedi quadrati", "ft2"),
    ("in2", "in2"), ("in²", "in2"), ("square inch", "in2"), ("square inches", "in2"), ("pollice quadrato", "in2"), ("pollici quadrati", "in2"),
    // Volume
    ("l", "l"), ("liter", "l"), ("liters", "l"), ("litre", "l"), ("litres", "l"), ("litro", "l"), ("litri", "l"),
    ("ml", "ml"), ("milliliter", "ml"), ("milliliters", "ml"), ("millilitre", "ml"), ("millilitres", "ml"), ("millilitro", "ml"), ("millilitri", "ml"),
    ("m3", "m3"), ("m³", "m3"), ("cubic meter", "m3"), ("cubic meters", "m3"), ("cubic metre", "m3"), ("cubic metres", "m3"), ("metro cubo", "m3"), ("metri cubi", "m3"), ("kubikmeter", "m3"),
    ("gal", "gal"), ("gallon", "gal"), ("gallons", "gal"), ("gallone", "gal"), ("galloni", "gal"), ("us gallon", "gal"), ("us gallons", "gal"),
    ("qt", "qt"), ("quart", "qt"), ("quarts", "qt"), ("quarto", "qt"), ("quarti", "qt"),
    ("pt", "pt"), ("pint", "pt"), ("pints", "pt"), ("pinta", "pt"), ("pinte", "pt"),
    ("cup", "cup"), ("cups", "cup"), ("tazza", "cup"), ("tazze", "cup"),
    ("fl oz", "floz"), ("floz", "floz"), ("fluid ounce", "floz"), ("fluid ounces", "floz"), ("oncia liquida", "floz"), ("once liquide", "floz"),
    ("tbsp", "tbsp"), ("tablespoon", "tbsp"), ("tablespoons", "tbsp"), ("cucchiaio", "tbsp"), ("cucchiai", "tbsp"),
    ("tsp", "tsp"), ("teaspoon", "tsp"), ("teaspoons", "tsp"), ("cucchiaino", "tsp"), ("cucchiaini", "tsp"),
    // Time
    ("s", "s"), ("sec", "s"), ("secs", "s"), ("second", "s"), ("seconds", "s"), ("secondo", "s"), ("secondi", "s"), ("sekunde", "s"), ("sekunden", "s"),
    ("ms", "ms"), ("millisecond", "ms"), ("milliseconds", "ms"), ("millisecondo", "ms"), ("millisecondi", "ms"), ("millisekunde", "ms"), ("millisekunden", "ms"),
    ("min", "min"), ("mins", "min"), ("minute", "min"), ("minutes", "min"), ("minuto", "min"), ("minuti", "min"),
    ("h", "h"), ("hr", "h"), ("hrs", "h"), ("hour", "h"), ("hours", "h"), ("ora", "h"), ("ore", "h"), ("stunde", "h"), ("stunden", "h"),
    ("day", "day"), ("days", "day"), ("giorno", "day"), ("giorni", "day"), ("tag", "day"), ("tage", "day"), ("tagen", "day"),
    ("week", "week"), ("weeks", "week"), ("settimana", "week"), ("settimane", "week"), ("woche", "week"), ("wochen", "week"),
    ("month", "month"), ("months", "month"), ("mese", "month"), ("mesi", "month"), ("monat", "month"), ("monate", "month"),
    ("year", "year"), ("years", "year"), ("anno", "year"), ("anni", "year"), ("jahr", "year"), ("jahre", "year"),
    // Data storage
    ("bit", "bit"), ("bits", "bit"),
    ("b", "byte"), ("byte", "byte"), ("bytes", "byte"),
    ("kb", "kb"), ("kilobyte", "kb"), ("kilobytes", "kb"),
    ("mb", "mb"), ("megabyte", "mb"), ("megabytes", "mb"),
    ("gb", "gb"), ("gigabyte", "gb"), ("gigabytes", "gb"),
    ("tb", "tb"), ("terabyte", "tb"), ("terabytes", "tb"),
    ("kib", "kib"), ("kibibyte", "kib"), ("kibibytes", "kib"),
    ("mib", "mib"), ("mebibyte", "mib"), ("mebibytes", "mib"),
    ("gib", "gib"), ("gibibyte", "gib"), ("gibibytes", "gib"),
    ("tib", "tib"), ("tebibyte", "tib"), ("tebibytes", "tib"),
    // Energy
    ("j", "j"), ("joule", "j"), ("joules", "j"),
    ("kj", "kj"), ("kilojoule", "kj"), ("kilojoules", "kj"), ("chilojoule", "kj"),
    ("cal", "cal"), ("calorie", "cal"), ("calories", "cal"), ("caloria", "cal"), ("calorie", "cal"),
    ("kcal", "kcal"), ("kilocalorie", "kcal"), ("kilocalories", "kcal"), ("chilocalorie", "kcal"), ("kilokalorie", "kcal"), ("kilokalorien", "kcal"),
    ("wh", "wh"), ("watt hour", "wh"), ("watt hours", "wh"), ("wattora", "wh"), ("wattstunde", "wh"), ("wattstunden", "wh"),
    ("kwh", "kwh"), ("kilowatt hour", "kwh"), ("kilowatt hours", "kwh"), ("chilowattora", "kwh"), ("kilowattstunde", "kwh"), ("kilowattstunden", "kwh"),
    ("ev", "ev"), ("electronvolt", "ev"), ("electronvolts", "ev"), ("elettronvolt", "ev"),
    ("btu", "btu"),
    // Pressure
    ("pa", "pa"), ("pascal", "pa"), ("pascals", "pa"),
    ("kpa", "kpa"), ("kilopascal", "kpa"), ("kilopascals", "kpa"), ("chilopascal", "kpa"),
    ("mpa", "mpa"), ("megapascal", "mpa"), ("megapascals", "mpa"),
    ("bar", "bar"), ("bars", "bar"),
    ("atm", "atm"), ("atmosphere", "atm"), ("atmospheres", "atm"), ("atmosfera", "atm"), ("atmosfere", "atm"),
    ("psi", "psi"),
    ("mmhg", "mmhg"), ("millimeter of mercury", "mmhg"), ("millimetri di mercurio", "mmhg"),
    ("torr", "torr"),
];

fn unit_by_id(id: &str) -> Option<&'static Unit> {
    UNITS.iter().find(|unit| unit.id == id)
}

fn normalize_phrase(phrase: &str) -> String {
    let mut text = phrase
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
    text
}

pub fn lookup_unit(phrase: &str) -> Option<&'static Unit> {
    // Try the full phrase first, then without a trailing "of ..." style tail
    // is not needed: aliases are explicit.
    let normalized = normalize_phrase(phrase);
    if normalized.is_empty() {
        return None;
    }
    let id = UNIT_ALIASES
        .iter()
        .find(|(alias, _)| *alias == normalized)
        .map(|(_, id)| *id)?;
    unit_by_id(id)
}

fn to_base(unit: &Unit, value: f64) -> f64 {
    match unit.id {
        "c" => value,
        "f" => (value - 32.0) * 5.0 / 9.0,
        "k" => value - 273.15,
        _ => value * unit.factor,
    }
}

fn from_base(unit: &Unit, value: f64) -> f64 {
    match unit.id {
        "c" => value,
        "f" => value * 9.0 / 5.0 + 32.0,
        "k" => value + 273.15,
        _ => value / unit.factor,
    }
}

pub fn convert(amount: f64, from: &Unit, to: &Unit) -> Result<f64, String> {
    if from.dim != to.dim {
        return Err(format!(
            "Cannot convert {} to {}.",
            from.dim.label().to_lowercase(),
            to.dim.label().to_lowercase()
        ));
    }
    let result = from_base(to, to_base(from, amount));
    if result.is_finite() {
        Ok(result)
    } else {
        Err("The result is not a real number.".into())
    }
}

fn error(original: &str, detail: &str) -> SmartResult {
    SmartResult {
        id: "smart-conversion".into(),
        category: "conversion".into(),
        title: "Invalid conversion".into(),
        subtitle: original.to_string(),
        badge: "Conversion".into(),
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

pub fn make_result(original: &str, amount: f64, from: &'static Unit, to: &'static Unit) -> SmartResult {
    match convert(amount, from, to) {
        Ok(result) => {
            let result_text = format_number(result);
            SmartResult {
                id: "smart-conversion".into(),
                category: "conversion".into(),
                title: format!("{result_text} {}", to.symbol),
                subtitle: format!(
                    "{} {} = {result_text} {}",
                    format_number(amount),
                    from.symbol,
                    to.symbol
                ),
                badge: from.dim.label().into(),
                copy_value: result_text,
                status: None,
                status_label: None,
                detail: None,
                provider: None,
                rate_date: None,
                last_success_at: None,
                command: None,
            }
        }
        Err(message) => error(original, &message),
    }
}

/// Strip wrapper words and trailing particles from a conversion sentence.
pub fn prepare_conversion_sentence(query: &str) -> (String, bool) {
    let mut work = query
        .trim()
        .trim_end_matches(['?', '=', '.'])
        .trim()
        .to_string();
    if work.is_empty() {
        return (work, false);
    }
    let (mut body, mut explicit) = strip_prefixes(work.clone(), CONVERT_PREFIXES);
    // "10 km in meilen um" (German separable verb) and other trailing words.
    loop {
        let mut changed = false;
        for suffix in CONVERT_SUFFIXES {
            if let Some(stripped) = body.strip_suffix(suffix) {
                if stripped.is_empty() || stripped.ends_with(char::is_whitespace) {
                    body = stripped.trim_end().to_string();
                    explicit = true;
                    changed = true;
                }
            }
        }
        if !changed {
            break;
        }
    }
    work = body.trim().to_string();
    (work, explicit)
}

/// Try to interpret the query as a unit conversion.
pub fn try_convert(query: &str) -> Option<SmartResult> {
    let original = query.trim();
    let (body, explicit) = prepare_conversion_sentence(&original.to_lowercase());
    if body.is_empty() {
        return None;
    }
    let (amount, rest) = parse_amount_leading(&body)?;
    if rest.len() < 3 {
        return None;
    }

    let mut unknown: Option<String> = None;
    let mut any_known_side = false;
    for (index, token) in rest.iter().enumerate() {
        if !CONVERT_CONNECTORS.contains(&token.as_str()) {
            continue;
        }
        let left = rest[..index].join(" ");
        let right = rest[index + 1..].join(" ");
        if left.is_empty() || right.is_empty() {
            continue;
        }
        match (lookup_unit(&left), lookup_unit(&right)) {
            (Some(from), Some(to)) => return Some(make_result(original, amount, from, to)),
            (Some(_), None) => {
                any_known_side = true;
                if unknown.is_none() {
                    unknown = Some(format!("Unknown unit “{right}”."));
                }
            }
            (None, Some(_)) => {
                any_known_side = true;
                if unknown.is_none() {
                    unknown = Some(format!("Unknown unit “{left}”."));
                }
            }
            (None, None) => {}
        }
    }
    if (explicit || any_known_side) && unknown.is_some() {
        return Some(error(original, unknown.as_deref().unwrap_or("Unknown unit.")));
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn convert_to(query: &str) -> String {
        let result = try_convert(query).unwrap_or_else(|| panic!("no conversion for {query:?}"));
        assert_ne!(result.status.as_deref(), Some("error"), "{query:?} failed: {:?}", result.detail);
        result.copy_value
    }

    #[test]
    fn converts_all_required_examples() {
        assert_eq!(convert_to("10 km to miles"), "6.213712");
        assert_eq!(convert_to("180 cm to feet"), "5.905512");
        assert_eq!(convert_to("100 Fahrenheit to Celsius"), "37.77778");
        assert_eq!(convert_to("5 kg to pounds"), "11.02311");
        assert_eq!(convert_to("2 GB to MB"), "2000");
        assert_eq!(convert_to("60 mph to km/h"), "96.56064");
    }

    #[test]
    fn converts_italian_and_german_requests() {
        assert_eq!(convert_to("converti 10 chilometri in miglia"), "6.213712");
        assert_eq!(convert_to("converti 100 fahrenheit in celsius"), "37.77778");
        assert_eq!(convert_to("wandle 10 kilometer in meilen um"), "6.213712");
        assert_eq!(convert_to("rechne 5 kilogramm in pfund um"), "11.02311");
        assert_eq!(convert_to("converti 2 gb in mb"), "2000");
        assert_eq!(convert_to("converti 2 km in metri"), "2000");
        let result = try_convert("Converti 10 Chilometri in Miglia").unwrap();
        assert_eq!(result.subtitle, "10 km = 6.213712 mi");
        assert_eq!(result.badge, "Length");
    }

    #[test]
    fn handles_temperature_mass_time_data_energy_and_pressure() {
        assert_eq!(convert_to("0 c to f"), "32");
        assert_eq!(convert_to("-40 c to f"), "-40");
        assert_eq!(convert_to("212 f to c"), "100");
        assert_eq!(convert_to("0 c to k"), "273.15");
        assert_eq!(convert_to("1 lb to oz"), "16");
        assert_eq!(convert_to("1 day to hours"), "24");
        assert_eq!(convert_to("2 weeks to days"), "14");
        assert_eq!(convert_to("1 KiB to bytes"), "1024");
        assert_eq!(convert_to("1 GiB to MiB"), "1024");
        assert_eq!(convert_to("1 kWh to kJ"), "3600");
        assert_eq!(convert_to("1 kcal to cal"), "1000");
        assert_eq!(convert_to("1 bar to kPa"), "100");
        assert_eq!(convert_to("1 atm to psi"), "14.69595");
        assert_eq!(convert_to("1 m² to cm²"), "10000");
        assert_eq!(convert_to("1 m3 to liters"), "1000");
        assert_eq!(convert_to("1 hectare to m2"), "10000");
        assert_eq!(convert_to("10 km in m"), "10000");
        assert_eq!(convert_to("10 in to cm"), "25.4");
        assert_eq!(convert_to("10 in in cm"), "25.4");
    }

    #[test]
    fn reports_unknown_units_and_dimension_mismatch() {
        let result = try_convert("converti 10 km in parsecs").expect("should be an error result");
        assert_eq!(result.status.as_deref(), Some("error"));
        assert!(result.detail.unwrap().contains("parsecs"));
        let result = try_convert("10 km to kg").expect("should be an error result");
        assert_eq!(result.status.as_deref(), Some("error"));
        assert!(result.detail.unwrap().contains("length"));
    }

    #[test]
    fn leaves_normal_search_queries_alone() {
        for query in ["10 reasons to travel", "converti", "kg in", "chrome", "report 2024", "to be or not to be"] {
            assert!(try_convert(query).is_none(), "{query:?} should not be a conversion");
        }
    }
}
