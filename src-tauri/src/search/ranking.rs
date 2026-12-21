//! Ranking is pure and independent from SQLite. Higher scores win.
//!
//! Tiers: exact name > prefix > word prefix > substring > fuzzy similarity.
//! Applications receive a small relevance bonus over files; usage frequency
//! and last-used timestamps add bounded boosts so favorites rise over time
//! without beating a clearly better textual match.

use super::query_parser::ParsedQuery;

const APP_BASE: f64 = 70.0;
const FILE_BASE: f64 = 0.0;
const EXACT: f64 = 1000.0;
const PREFIX: f64 = 820.0;
const WORD_PREFIX: f64 = 720.0;
const CONTAINS: f64 = 560.0;
const PATH_CONTAINS: f64 = 250.0;
const FUZZY_MAX: f64 = 430.0;
/// Application alias matches rank below every direct name tier (partial name
/// match starts at CONTAINS = 560) and above publisher-only matches.
const APP_ALIAS_TIER: f64 = 530.0;
/// Publisher-only matches use the same bounded scaling as an alias match.
const APP_PUBLISHER_TIER: f64 = 380.0;

pub fn now_secs() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

/// Optimal string alignment distance (Levenshtein + adjacent transposition).
pub fn edit_distance(a: &str, b: &str) -> usize {
    let a: Vec<char> = a.chars().collect();
    let b: Vec<char> = b.chars().collect();
    let (n, m) = (a.len(), b.len());
    if n == 0 {
        return m;
    }
    if m == 0 {
        return n;
    }
    let mut prev2 = vec![0usize; m + 1];
    let mut prev: Vec<usize> = (0..=m).collect();
    let mut cur = vec![0usize; m + 1];
    for i in 1..=n {
        cur[0] = i;
        for j in 1..=m {
            let cost = if a[i - 1] == b[j - 1] { 0 } else { 1 };
            let mut value = (prev[j] + 1).min(cur[j - 1] + 1).min(prev[j - 1] + cost);
            if i > 1 && j > 1 && a[i - 1] == b[j - 2] && a[i - 2] == b[j - 1] {
                value = value.min(prev2[j - 2] + 1);
            }
            cur[j] = value;
        }
        std::mem::swap(&mut prev2, &mut prev);
        std::mem::swap(&mut prev, &mut cur);
    }
    prev[m]
}

fn fuzzy_score(term: &str, text: &str) -> Option<f64> {
    if term.chars().count() < 3 {
        return None;
    }
    let words: Vec<&str> = text
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| w.chars().count() >= 2)
        .collect();
    let mut best: Option<f64> = None;
    for word in words {
        let distance = edit_distance(term, word);
        let max_allowed = match term.chars().count() {
            3..=4 => 1,
            5..=7 => 2,
            _ => 3,
        };
        if distance <= max_allowed {
            let similarity = 1.0 - distance as f64 / word.chars().count().max(term.chars().count()) as f64;
            let score = FUZZY_MAX * similarity.max(0.35);
            if best.map_or(true, |b| score > b) {
                best = Some(score);
            }
        }
    }
    best
}

/// Match quality of one term against a name (0..=1 factor applied to tier).
fn term_match(term: &str, name: &str, name_words: &[&str], allow_fuzzy: bool) -> Option<f64> {
    if name == term {
        return Some(EXACT);
    }
    if name.starts_with(term) {
        // Slightly prefer shorter names for prefix matches.
        let extra = (name.len() - term.len()) as f64;
        return Some(PREFIX - (extra * 0.6).min(45.0));
    }
    if name_words.iter().any(|w| *w == term) {
        return Some(PREFIX + 20.0);
    }
    if name_words.iter().any(|w| w.starts_with(term)) {
        return Some(WORD_PREFIX);
    }
    if let Some(pos) = name.find(term) {
        return Some(CONTAINS - (pos as f64 * 0.8).min(60.0));
    }
    if allow_fuzzy {
        if let Some(score) = fuzzy_score(term, name) {
            return Some(score);
        }
        // Subsequence match only for short abbreviations (e.g. "vsc" ->
        // "visual studio code"). Longer loose subsequences match many
        // unrelated file names and flood typo searches with noise.
        let term_len = term.chars().count();
        if (3..=4).contains(&term_len) {
            let mut chars = name.chars();
            let mut matched = true;
            for ch in term.chars() {
                if chars.by_ref().any(|c| c == ch) {
                    continue;
                }
                matched = false;
                break;
            }
            if matched {
                return Some(300.0);
            }
        }
        // Compact acronym match ("vscode", from word initials).
        if name_words.len() > 1 {
            let initials: String = name_words.iter().filter_map(|w| w.chars().next()).collect();
            if initials.starts_with(term) {
                return Some(320.0);
            }
        }
    }
    None
}

/// User-adjustable ranking preferences (Settings → Search).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RankingPrefs {
    /// Boost items opened often.
    pub usage: bool,
    /// Boost recently opened / recently modified items.
    pub recency: bool,
    /// Allow typo-tolerant fuzzy matches.
    pub fuzzy: bool,
}

impl Default for RankingPrefs {
    fn default() -> Self {
        Self {
            usage: true,
            recency: true,
            fuzzy: true,
        }
    }
}

impl RankingPrefs {
    pub fn from_search(settings: &crate::preferences::SearchSettings) -> Self {
        Self {
            usage: settings.ranking_usage,
            recency: settings.ranking_recency,
            fuzzy: settings.ranking_fuzzy,
        }
    }
}

fn usage_boost(count: i64, last_used: i64, now: i64, prefs: RankingPrefs) -> f64 {
    if count <= 0 || last_used <= 0 || (!prefs.usage && !prefs.recency) {
        return 0.0;
    }
    let freq = if prefs.usage {
        (count.min(20) as f64).ln_1p() * 9.0
    } else {
        0.0
    };
    let recency = if prefs.recency {
        let age_days = ((now - last_used).max(0) as f64) / 86400.0;
        26.0 * (-age_days / 14.0).exp()
    } else {
        0.0
    };
    freq + recency
}

fn modified_boost(modified: i64, now: i64, include_recency: bool) -> f64 {
    if modified <= 0 || !include_recency {
        return 0.0;
    }
    let age_days = ((now - modified).max(0) as f64) / 86400.0;
    let boost = 22.0 * (-age_days / 30.0).exp();
    boost
}

pub struct ScoreInput<'a> {
    pub name: &'a str,
    pub is_dir: bool,
    pub is_app: bool,
    pub dir: &'a str,
    pub modified: i64,
    pub usage_count: i64,
    pub last_used: i64,
}

/// Returns `None` when the candidate does not satisfy all query terms.
pub fn score(input: &ScoreInput<'_>, parsed: &ParsedQuery, now: i64) -> Option<f64> {
    score_with_prefs(input, parsed, now, RankingPrefs::default())
}

pub fn score_with_prefs(
    input: &ScoreInput<'_>,
    parsed: &ParsedQuery,
    now: i64,
    prefs: RankingPrefs,
) -> Option<f64> {
    let name = input.name.to_lowercase();
    let name_clean = name.strip_suffix(".exe").unwrap_or(&name).to_string();
    let dir = input.dir.to_lowercase();
    let phrase = parsed.terms.join(" ");
    let name_words: Vec<&str> = name_clean
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .collect();

    let mut total = 0.0;
    if parsed.terms.is_empty() {
        // Filter-only queries: recent-modified ordering dominates.
        total += 100.0;
    } else {
        // Whole-phrase bonus on the full (joined) query.
        let phrase_score = if parsed.terms.len() > 1 {
            term_match(&phrase, &name_clean, &name_words, false)
        } else {
            None
        };
        let mut term_total = 0.0;
        for term in &parsed.terms {
            let in_name = term_match(term, &name_clean, &name_words, prefs.fuzzy);
            let in_dir = if dir.contains(term.as_str()) {
                Some(PATH_CONTAINS)
            } else {
                None
            };
            let best = match (in_name, in_dir) {
                (Some(a), Some(b)) => Some(a.max(b)),
                (Some(a), None) => Some(a),
                (None, Some(b)) => Some(b),
                (None, None) => None,
            };
            term_total += best?;
        }
        total += term_total / parsed.terms.len() as f64;
        if let Some(bonus) = phrase_score {
            total += bonus * 0.35;
        }
    }

    // Directory (folder) searches rank a bit below files with the same match.
    if input.is_dir {
        total -= 18.0;
    }
    if input.is_app {
        total += APP_BASE;
    } else {
        total += FILE_BASE;
    }
    total += usage_boost(input.usage_count, input.last_used, now, prefs);
    if parsed.recent.is_some() || parsed.terms.is_empty() || parsed.has_filters() {
        total += modified_boost(input.modified, now, prefs.recency);
    }
    // Deterministic file-type relevance/intent signal: when the query names
    // file types, matching file candidates get a small uniform boost.
    if !input.is_app && (!parsed.extensions.is_empty() || !parsed.categories.is_empty()) {
        total += 2.0;
    }
    // Tiny tie-breaker preferring shorter names.
    total -= name.len() as f64 * 0.01;
    Some(total)
}

pub struct AppScoreInput<'a> {
    pub name: &'a str,
    pub aliases: &'a [String],
    pub publisher: &'a str,
    pub usage_count: i64,
    pub last_used: i64,
}

fn normalized_phrase(text: &str) -> String {
    super::aliases::normalize_phrase(text)
}

fn alias_match_score(
    name_clean: &str,
    name_words: &[&str],
    aliases: &[String],
    targets: &[&str],
    terms: &[String],
    phrase_norm: &str,
) -> Option<f64> {
    let mut best: Option<f64> = None;
    let name_norm = normalized_phrase(name_clean);

    // Static table aliases (query phrase -> canonical application name).
    for target in targets {
        let target_norm = normalized_phrase(target);
        let target_words: Vec<&str> = target
            .split(|c: char| !c.is_alphanumeric())
            .filter(|w| !w.is_empty())
            .collect();
        let score = if name_norm == target_norm {
            APP_ALIAS_TIER
        } else if name_norm.starts_with(&target_norm) || target_norm.starts_with(&name_norm) {
            APP_ALIAS_TIER - 20.0
        } else if !target_words.is_empty()
            && target_words.iter().all(|w| name_words.contains(w))
        {
            APP_ALIAS_TIER - 45.0
        } else {
            0.0
        };
        if score > 0.0 {
            best = Some(best.map_or(score, |b: f64| b.max(score)));
        }
    }

    // Per-app stored aliases (localized names, registry names, abbreviations).
    for alias in aliases {
        let alias_norm = super::aliases::normalize_phrase(alias);
        if alias_norm.is_empty() {
            continue;
        }
        let alias_words: Vec<&str> = alias_norm.split(' ').collect();
        let score = if alias_norm == phrase_norm {
            Some(APP_ALIAS_TIER)
        } else if phrase_norm.chars().count() >= 3 && alias_norm.starts_with(phrase_norm) {
            Some(APP_ALIAS_TIER - 25.0)
        } else {
            let mut total = 0.0;
            let mut all_match = true;
            for term in terms {
                if let Some(value) = term_match(term, &alias_norm, &alias_words, false) {
                    total += value;
                } else {
                    all_match = false;
                    break;
                }
            }
            if all_match && !terms.is_empty() {
                let average = total / terms.len() as f64;
                Some((average / EXACT * APP_ALIAS_TIER).min(APP_ALIAS_TIER - 15.0))
            } else {
                None
            }
        };
        if let Some(score) = score {
            best = Some(best.map_or(score, |b: f64| b.max(score)));
        }
    }
    best
}

/// Application ranking: direct name exact > prefix > word/token > partial >
/// alias > publisher. Alias and publisher matches are bounded below direct
/// partial name matches while keeping the existing usage and base bonuses.
pub fn score_app(input: &AppScoreInput<'_>, parsed: &ParsedQuery, now: i64) -> Option<f64> {
    score_app_with_prefs(input, parsed, now, RankingPrefs::default())
}

pub fn score_app_with_prefs(
    input: &AppScoreInput<'_>,
    parsed: &ParsedQuery,
    now: i64,
    prefs: RankingPrefs,
) -> Option<f64> {
    let name = input.name.to_lowercase();
    let name_clean = name.strip_suffix(".exe").unwrap_or(&name).to_string();
    let name_words: Vec<&str> = name_clean
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .collect();
    let phrase = parsed.terms.join(" ");
    let phrase_norm = normalized_phrase(&phrase);
    let mut total = APP_BASE;

    if parsed.terms.is_empty() {
        total += 100.0;
    } else {
        // Direct matches against the application name use the same tier
        // functions as files, so exact/prefix/word/partial/fuzzy order holds.
        let direct_phrase = if parsed.terms.len() > 1 {
            term_match(&phrase, &name_clean, &name_words, false)
        } else {
            None
        };
        let mut direct_total = 0.0;
        let mut direct_all = true;
        for term in &parsed.terms {
            if let Some(value) = term_match(term, &name_clean, &name_words, prefs.fuzzy) {
                direct_total += value;
            } else {
                direct_all = false;
                break;
            }
        }
        let direct = if direct_all {
            let mut value = direct_total / parsed.terms.len() as f64;
            if let Some(bonus) = direct_phrase {
                value += bonus * 0.35;
            }
            Some(value)
        } else {
            None
        };

        let targets = super::aliases::static_alias_targets(&phrase);
        let alias = alias_match_score(
            &name_clean,
            &name_words,
            input.aliases,
            &targets,
            &parsed.terms,
            &phrase_norm,
        );

        let publisher_score = {
            let publisher_norm = normalized_phrase(input.publisher);
            if publisher_norm.is_empty() {
                None
            } else {
                let publisher_words: Vec<&str> = publisher_norm.split(' ').collect();
                let mut value_total = 0.0;
                let mut all_match = true;
                for term in &parsed.terms {
                    if let Some(value) = term_match(term, &publisher_norm, &publisher_words, prefs.fuzzy) {
                        value_total += value;
                    } else {
                        all_match = false;
                        break;
                    }
                }
                if all_match {
                    let average = value_total / parsed.terms.len() as f64;
                    Some((average / EXACT * APP_PUBLISHER_TIER).min(APP_PUBLISHER_TIER))
                } else {
                    None
                }
            }
        };

        let best = [direct, alias, publisher_score]
            .into_iter()
            .flatten()
            .fold(None, |acc: Option<f64>, value| {
                Some(acc.map_or(value, |best: f64| best.max(value)))
            })?;
        total += best;
    }

    total += usage_boost(input.usage_count, input.last_used, now, prefs);
    total -= name.len() as f64 * 0.01;
    Some(total)
}

const CONTENT_BASE: f64 = 80.0;
const CONTENT_RELEVANCE_MAX: f64 = 100.0;
const CONTENT_PHRASE_BONUS: f64 = 20.0;

/// Score for a document that matched only inside its body. The whole tier
/// stays below every filename tier (including a path-only match at 250) so
/// filename matches keep priority. `bm25` is the FTS5 rank (zero or negative;
/// more negative is a better match).
pub fn content_score(
    bm25: f64,
    exact_phrase: bool,
    usage_count: i64,
    last_used: i64,
    modified: i64,
    now: i64,
) -> f64 {
    content_score_with_prefs(
        bm25,
        exact_phrase,
        usage_count,
        last_used,
        modified,
        now,
        RankingPrefs::default(),
    )
}

pub fn content_score_with_prefs(
    bm25: f64,
    exact_phrase: bool,
    usage_count: i64,
    last_used: i64,
    modified: i64,
    now: i64,
    prefs: RankingPrefs,
) -> f64 {
    let relevance = (-bm25).max(0.0);
    let mut total = CONTENT_BASE + CONTENT_RELEVANCE_MAX * (relevance / (relevance + 4.0));
    if exact_phrase {
        total += CONTENT_PHRASE_BONUS;
    }
    total += usage_boost(usage_count, last_used, now, prefs) * 0.5;
    total += modified_boost(modified, now, prefs.recency) * 0.3;
    total
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::search::query_parser::parse;

    fn input<'a>(name: &'a str, is_app: bool) -> ScoreInput<'a> {
        ScoreInput {
            name,
            is_dir: false,
            is_app,
            dir: r"C:\Users\me\Documents",
            modified: 0,
            usage_count: 0,
            last_used: 0,
        }
    }

    #[test]
    fn exact_beats_prefix_beats_fuzzy() {
        let q = parse("chrome");
        let exact = score(&input("chrome", true), &q, 1_000_000).unwrap();
        let prefix = score(&input("google chrome", true), &q, 1_000_000).unwrap();
        let fuzzy = score(&input("chorme", true), &q, 1_000_000).unwrap();
        assert!(exact > prefix);
        assert!(exact > fuzzy && prefix > fuzzy);
        let app = score(&input("google chrome", true), &q, 1_000_000).unwrap();
        let file = score(&input("chrome-notes.txt", false), &q, 1_000_000).unwrap();
        assert!(app > file);
    }

    #[test]
    fn typo_matches() {
        let q = parse("notpad");
        assert!(score(&input("Notepad", true), &q, 1_000_000).is_some());
        let q = parse("calcul");
        assert!(score(&input("Calculator", true), &q, 1_000_000).is_some());
    }

    #[test]
    fn content_matches_stay_below_filename_tiers() {
        let now = 1_700_000_000;
        // Even a very strong content match (best relevance, exact phrase,
        // heavy usage, brand-new file) stays below a path-only filename match.
        let best_content = content_score(-1000.0, true, 500, now, now, now);
        assert!(best_content < PATH_CONTAINS, "content score was {best_content}");
        let q = parse("island");
        let path_match = score(
            &ScoreInput {
                name: "Holidays.md",
                is_dir: false,
                is_app: false,
                dir: r"C:\Users\me\Pictures\Island",
                modified: 0,
                usage_count: 0,
                last_used: 0,
            },
            &q,
            now,
        )
        .unwrap();
        assert!(path_match > best_content);
        assert!(content_score(-50.0, true, 0, 0, now, now) > content_score(-0.5, false, 0, 0, now, now));
    }
}
