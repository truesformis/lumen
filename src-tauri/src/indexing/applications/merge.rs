//! Candidate merging and deduplication for the application catalog.
//!
//! Launch sources (Start Menu shortcuts, packaged apps) define real launch
//! options. A Start Menu shortcut's identity includes its arguments so two
//! shortcuts for the same executable with different arguments stay distinct.
//! Registry and built-in entries are metadata hints: they merge into matching
//! launch options (or into another hint) instead of creating duplicates.

use std::collections::HashSet;

use crate::database::repository::AppRecord;

use super::{PRIORITY_LAUNCH_MIN};

#[derive(Debug, Clone)]
pub struct AppCandidate {
    pub name: String,
    pub target_path: String,
    pub shortcut_path: Option<String>,
    pub arguments: String,
    pub working_dir: Option<String>,
    /// Human-readable primary source shown in the UI.
    pub source: String,
    /// Comma-separated machine tokens for all contributing sources.
    pub discovery_source: String,
    pub publisher: String,
    pub install_location: String,
    pub app_identifier: String,
    pub launch_kind: String,
    pub icon_source: String,
    pub can_elevate: bool,
    /// For packaged apps: the package name (used by built-in hints). For
    /// built-in hints: package names to match.
    pub package_names: Vec<String>,
    /// Optional app-id suffixes (after `!`) used with package hints.
    pub app_id_hints: Vec<String>,
    /// True for hints that only exist to enrich a packaged entry and must be
    /// dropped when no packaged entry matches (for example missing fallback
    /// executables such as mspaint.exe).
    pub hint_only: bool,
    /// Use this candidate's name as the canonical display name when merging
    /// (keeps English built-in names over localized packaged names).
    pub preferred_name: bool,
    pub aliases: Vec<String>,
    pub priority: u32,
}

pub fn normalize_name(name: &str) -> String {
    name.to_lowercase()
        .split(|c: char| !c.is_alphanumeric())
        .filter(|part| !part.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
}

fn normalize_arguments(arguments: &str) -> String {
    arguments
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase()
}

fn launch_identity(c: &AppCandidate) -> String {
    match c.launch_kind.as_str() {
        "packaged" => format!("aumid:{}", c.target_path.trim().to_lowercase()),
        "protocol" => format!("protocol:{}", c.target_path.trim().to_lowercase()),
        _ => format!(
            "exe:{}|{}",
            c.target_path.trim().to_lowercase(),
            normalize_arguments(&c.arguments)
        ),
    }
}

struct Group {
    base: AppCandidate,
    aliases: Vec<String>,
    alias_keys: HashSet<String>,
    tokens: Vec<String>,
    token_set: HashSet<String>,
    publisher: String,
    install_location: String,
    app_identifier: String,
    package_name: String,
    name_key: String,
    is_hint: bool,
}

impl Group {
    fn new(candidate: AppCandidate) -> Self {
        let name_key = normalize_name(&candidate.name);
        let package_name = if candidate.launch_kind == "packaged" {
            candidate
                .package_names
                .first()
                .map(|p| p.trim().to_lowercase())
                .unwrap_or_default()
        } else {
            String::new()
        };
        let is_hint = candidate.priority < PRIORITY_LAUNCH_MIN;
        let mut group = Self {
            publisher: candidate.publisher.trim().to_string(),
            install_location: candidate.install_location.trim().to_string(),
            app_identifier: candidate.app_identifier.trim().to_string(),
            aliases: Vec::new(),
            alias_keys: HashSet::new(),
            tokens: Vec::new(),
            token_set: HashSet::new(),
            package_name,
            name_key,
            is_hint,
            base: candidate,
        };
        let aliases = std::mem::take(&mut group.base.aliases);
        for alias in aliases {
            group.add_alias(&alias);
        }
        let token_text = group.base.discovery_source.clone();
        group.add_tokens(&token_text);
        group
    }

    fn add_alias(&mut self, alias: &str) {
        let clean = alias.split_whitespace().collect::<Vec<_>>().join(" ");
        let key = normalize_name(&clean);
        if clean.is_empty()
            || key.is_empty()
            || key == self.name_key
            || key == normalize_name(&self.base.name)
            || !self.alias_keys.insert(key)
            || self.aliases.len() >= 12
        {
            return;
        }
        self.aliases.push(clean);
    }

    fn add_tokens(&mut self, tokens: &str) {
        for token in tokens.split(',') {
            let token = token.trim();
            if !token.is_empty() && self.token_set.insert(token.to_lowercase()) {
                self.tokens.push(token.to_string());
            }
        }
    }

    fn apply(&mut self, candidate: &AppCandidate) {
        let candidate_name = candidate.name.trim();
        if candidate.preferred_name && !candidate_name.is_empty() {
            let new_key = normalize_name(candidate_name);
            if !new_key.is_empty() && new_key != self.name_key {
                let old_name = self.base.name.clone();
                self.base.name = candidate_name.to_string();
                self.name_key = new_key;
                self.add_alias(&old_name);
            }
        } else if !candidate_name.is_empty() && normalize_name(candidate_name) != self.name_key {
            self.add_alias(candidate_name);
        }
        for alias in &candidate.aliases {
            self.add_alias(alias);
        }
        self.add_tokens(&candidate.discovery_source);
        if self.publisher.is_empty() && !candidate.publisher.trim().is_empty() {
            self.publisher = candidate.publisher.trim().to_string();
        }
        if self.install_location.is_empty() && !candidate.install_location.trim().is_empty() {
            self.install_location = candidate.install_location.trim().to_string();
        }
        if self.app_identifier.is_empty() && !candidate.app_identifier.trim().is_empty() {
            self.app_identifier = candidate.app_identifier.trim().to_string();
        }
        // Only other real launch options (duplicate shortcuts) may fill launch
        // details; metadata hints never replace argument or working-directory
        // choices made by a shortcut or packaged app.
        if candidate.priority >= PRIORITY_LAUNCH_MIN {
            if self.base.working_dir.is_none() && candidate.working_dir.is_some() {
                self.base.working_dir = candidate.working_dir.clone();
            }
            if self.base.shortcut_path.is_none() && candidate.shortcut_path.is_some() {
                self.base.shortcut_path = candidate.shortcut_path.clone();
            }
        }
    }
}

fn package_matches(candidate: &AppCandidate, group: &Group) -> bool {
    if group.package_name.is_empty()
        || group.base.launch_kind != "packaged"
        || !candidate
            .package_names
            .iter()
            .any(|name| name.eq_ignore_ascii_case(&group.package_name))
    {
        return false;
    }
    if candidate.app_id_hints.is_empty() {
        return true;
    }
    let identifier = group.base.app_identifier.as_str();
    let app_id = identifier
        .rsplit_once('!')
        .map(|(_, id)| id)
        .unwrap_or(identifier);
    candidate
        .app_id_hints
        .iter()
        .any(|hint| hint.eq_ignore_ascii_case(app_id))
}

fn name_key_candidate(candidate: &AppCandidate) -> String {
    normalize_name(&candidate.name)
}

fn default_icon_source(base: &AppCandidate) -> String {
    if !base.icon_source.trim().is_empty() {
        return base.icon_source.clone();
    }
    if base.launch_kind == "packaged" {
        return format!("shell:AppsFolder\\{}", base.target_path);
    }
    if let Some(shortcut) = &base.shortcut_path {
        return shortcut.clone();
    }
    base.target_path.clone()
}

/// Merge all discovery candidates into the final, deduplicated catalog.
pub fn merge_candidates(mut candidates: Vec<AppCandidate>) -> Vec<AppRecord> {
    candidates.sort_by(|a, b| {
        b.priority
            .cmp(&a.priority)
            .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
            .then_with(|| a.target_path.cmp(&b.target_path))
    });
    let mut groups: Vec<Group> = Vec::new();

    for candidate in candidates {
        if candidate.name.trim().is_empty() {
            continue;
        }
        if candidate.priority >= PRIORITY_LAUNCH_MIN {
            let identity = launch_identity(&candidate);
            if let Some(index) = groups
                .iter()
                .position(|g| !g.is_hint && launch_identity(&g.base) == identity)
            {
                groups[index].apply(&candidate);
            } else {
                groups.push(Group::new(candidate));
            }
            continue;
        }

        // Metadata hint: enrich every matching real launch option.
        let mut matched: Vec<usize> = Vec::new();
        if !candidate.package_names.is_empty() {
            for (index, group) in groups.iter().enumerate() {
                if package_matches(&candidate, group) {
                    matched.push(index);
                }
            }
        }
        let target_lower = candidate.target_path.trim().to_lowercase();
        if matched.is_empty() && !target_lower.is_empty() {
            for (index, group) in groups.iter().enumerate() {
                if !group.is_hint
                    && group.base.launch_kind == candidate.launch_kind
                    && group.base.target_path.trim().to_lowercase() == target_lower
                {
                    matched.push(index);
                }
            }
        }
        // Registry hints also deduplicate into an executable launch option
        // with the same normalized display name (for example an Uninstall
        // entry pointing at a versioned folder while the Start Menu shortcut
        // points at the stable launcher path).
        if matched.is_empty() && candidate.launch_kind == "executable" {
            let candidate_key = name_key_candidate(&candidate);
            for (index, group) in groups.iter().enumerate() {
                if group.is_hint {
                    continue;
                }
                let executable_name_match = group.base.launch_kind == "executable"
                    && normalize_name(&group.base.name) == candidate_key;
                let packaged_alias_match = group.base.launch_kind == "packaged"
                    && (normalize_name(&group.base.name) == candidate_key
                        || group
                            .aliases
                            .iter()
                            .any(|alias| normalize_name(alias) == candidate_key));
                if executable_name_match || packaged_alias_match {
                    matched.push(index);
                }
            }
        }
        if !matched.is_empty() {
            for index in matched {
                groups[index].apply(&candidate);
            }
            continue;
        }
        if candidate.hint_only {
            continue;
        }
        // No launch option yet: merge with another hint (same target or same
        // normalized name) or keep this one as a normal catalog entry.
        let name_key = name_key_candidate(&candidate);
        let existing_hint = groups.iter().position(|group| {
            group.is_hint
                && ((!target_lower.is_empty()
                    && group.base.target_path.trim().to_lowercase() == target_lower)
                    || normalize_name(&group.base.name) == name_key)
        });
        if let Some(index) = existing_hint {
            groups[index].apply(&candidate);
        } else {
            groups.push(Group::new(candidate));
        }
    }

    let mut records: Vec<AppRecord> = groups
        .into_iter()
        .filter_map(|group| {
            let base = &group.base;
            if base.target_path.trim().is_empty() {
                return None;
            }
            let name = base.name.trim().to_string();
            let name_key = normalize_name(&name);
            let aliases: Vec<String> = group
                .aliases
                .into_iter()
                .filter(|alias| normalize_name(alias) != name_key)
                .take(12)
                .collect();
            let discovery_source = if group.tokens.is_empty() {
                base.source.clone()
            } else {
                group.tokens.join(",")
            };
            Some(AppRecord {
                app_key: launch_identity(base),
                name,
                target_path: base.target_path.trim().to_string(),
                shortcut_path: base.shortcut_path.clone(),
                arguments: base.arguments.trim().to_string(),
                working_dir: base.working_dir.clone(),
                source: base.source.clone(),
                discovery_source,
                publisher: group.publisher.trim().to_string(),
                install_location: group.install_location.trim().to_string(),
                app_identifier: group.app_identifier.trim().to_string(),
                launch_kind: base.launch_kind.clone(),
                aliases,
                icon_source: default_icon_source(base),
                icon_png: None,
                can_elevate: base.can_elevate,
            })
        })
        .collect();
    records.sort_by(|a, b| {
        a.name
            .to_lowercase()
            .cmp(&b.name.to_lowercase())
            .then_with(|| a.app_key.cmp(&b.app_key))
    });
    records
}
