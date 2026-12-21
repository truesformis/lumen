//! Extension foundation: declarative manifests, permission model, registry,
//! search providers and simple commands.
//!
//! Extensions never run code. Each extension is a folder under
//! `%APPDATA%\com.lumen.launcher\extensions\<id>\` with a validated
//! `manifest.json`. A manifest may declare HTTPS search providers (GET URL
//! template with static headers and JSON field paths) and commands that open
//! an HTTPS link. Every network host and every link host must be listed in
//! `permissions`. Errors in one manifest are isolated and shown in Settings;
//! they never block other extensions or the core search.

use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::database::{settings, Database};
use crate::smart::SmartResult;
use crate::websearch::WebResult;

pub const API_VERSION: u32 = 1;
pub const MANIFEST_VERSION: u32 = 1;
pub const EXAMPLE_ID: &str = "github-explorer";
const EXAMPLE_MANIFEST: &str = include_str!("../../../extensions/github-explorer/manifest.json");
const KEY_DISABLED: &str = "extensions.disabled";
const MAX_PROVIDERS: usize = 10;
const MAX_COMMANDS: usize = 20;
const MAX_RESULTS_DEFAULT: u32 = 5;
const MAX_RESULTS_LIMIT: u32 = 10;
const MAX_TOTAL_RESULTS: usize = 12;
const MAX_RESPONSE_BYTES: usize = 1024 * 1024;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct LocalizedText {
    pub en: String,
    #[serde(default)]
    pub it: Option<String>,
    #[serde(default)]
    pub de: Option<String>,
}

impl LocalizedText {
    pub fn resolve(&self, lang: &str) -> &str {
        let pick = match lang {
            "it" => self.it.as_deref(),
            "de" => self.de.as_deref(),
            _ => None,
        };
        pick.filter(|text| !text.trim().is_empty())
            .unwrap_or(self.en.as_str())
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Compatibility {
    pub min_version: String,
    #[serde(default = "default_api_version")]
    pub api_version: u32,
}

fn default_api_version() -> u32 {
    API_VERSION
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SearchProvider {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub trigger: Option<String>,
    pub url: String,
    #[serde(default)]
    pub headers: HashMap<String, String>,
    pub results_path: String,
    pub title_path: String,
    pub url_path: String,
    #[serde(default)]
    pub snippet_path: Option<String>,
    #[serde(default)]
    pub meta_path: Option<String>,
    #[serde(default)]
    pub max_results: Option<u32>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CommandAction {
    #[serde(rename = "type")]
    pub action_type: String,
    pub url: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExtensionCommand {
    pub id: String,
    pub trigger: String,
    pub title: LocalizedText,
    #[serde(default)]
    pub description: LocalizedText,
    pub action: CommandAction,
}

impl Default for LocalizedText {
    fn default() -> Self {
        Self {
            en: String::new(),
            it: None,
            de: None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExtensionManifest {
    pub manifest_version: u32,
    pub id: String,
    pub name: String,
    pub version: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub author: String,
    pub lumen: Compatibility,
    pub permissions: Vec<String>,
    #[serde(default)]
    pub search_providers: Vec<SearchProvider>,
    #[serde(default)]
    pub commands: Vec<ExtensionCommand>,
}

// ----------------------------------------------------------- permissions ----

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Permission {
    SearchProvide,
    Commands,
    Network(String),
    Links(String),
}

fn valid_hostname(host: &str) -> bool {
    if host.is_empty() || host.len() > 253 || !host.contains('.') {
        return false;
    }
    if host.starts_with('.') || host.ends_with('.') || host.contains("..") {
        return false;
    }
    let labels_ok = host.split('.').all(|label| {
        !label.is_empty()
            && label.len() <= 63
            && !label.starts_with('-')
            && !label.ends_with('-')
            && label
                .chars()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
    });
    let tld_alpha = host
        .rsplit('.')
        .next()
        .map(|tld| tld.chars().any(|c| c.is_ascii_alphabetic()))
        .unwrap_or(false);
    labels_ok && tld_alpha
}

fn parse_permission(raw: &str) -> Result<Permission, String> {
    match raw {
        "search:provide" => Ok(Permission::SearchProvide),
        "commands" => Ok(Permission::Commands),
        other => {
            if let Some(host) = other.strip_prefix("network:") {
                if !valid_hostname(host) {
                    return Err(format!(
                        "Permission “{other}” must name a lowercase HTTPS host, for example network:api.example.com."
                    ));
                }
                Ok(Permission::Network(host.to_string()))
            } else if let Some(host) = other.strip_prefix("links:") {
                if !valid_hostname(host) {
                    return Err(format!(
                        "Permission “{other}” must name a lowercase host, for example links:example.com."
                    ));
                }
                Ok(Permission::Links(host.to_string()))
            } else {
                Err(format!(
                    "Unknown permission “{other}”. Allowed permissions: search:provide, commands, network:<host>, links:<host>."
                ))
            }
        }
    }
}

fn https_host(url: &str) -> Option<String> {
    let rest = url.strip_prefix("https://")?;
    let authority = rest
        .split(['/', '?', '#'])
        .next()
        .unwrap_or("");
    if authority.is_empty() || authority.contains('@') || authority.contains(':') {
        return None;
    }
    let host = authority.to_lowercase();
    if valid_hostname(&host) {
        Some(host)
    } else {
        None
    }
}

fn valid_relative_id(id: &str, max_len: usize) -> bool {
    let mut chars = id.chars();
    match chars.next() {
        Some(first) if first.is_ascii_lowercase() || first.is_ascii_digit() => {}
        _ => return false,
    }
    id.len() <= max_len
        && !id.ends_with('-')
        && id
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
}

fn valid_version(version: &str) -> bool {
    let core = version.split(['-', '+']).next().unwrap_or("");
    let parts: Vec<&str> = core.split('.').collect();
    (2..=3).contains(&parts.len())
        && parts
            .iter()
            .all(|part| !part.is_empty() && part.chars().all(|c| c.is_ascii_digit()))
}

fn version_parts(version: &str) -> [u64; 3] {
    let core = version.trim().trim_start_matches('v');
    let core = core.split(['-', '+']).next().unwrap_or(core);
    let mut out = [0u64; 3];
    for (index, part) in core.split('.').take(3).enumerate() {
        out[index] = part.parse().unwrap_or(0);
    }
    out
}

fn version_at_least(current: &str, minimum: &str) -> bool {
    version_parts(current) >= version_parts(minimum)
}

fn valid_json_path(path: &str) -> bool {
    !path.is_empty()
        && path.len() <= 200
        && path.split('.').all(|segment| {
            !segment.is_empty()
                && segment.len() <= 64
                && segment
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
        })
}

fn normalize_trigger(text: &str) -> String {
    text.trim().to_lowercase().split_whitespace().collect::<Vec<_>>().join(" ")
}

fn valid_trigger(trigger: &str) -> bool {
    !trigger.is_empty()
        && trigger.len() <= 32
        && trigger
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == ' ' || c == '-' || c == '_')
}

fn validate_template(url: &str) -> Result<(), String> {
    if url.len() > 2000 {
        return Err("Provider URL is too long.".into());
    }
    if !url.contains("{query}") {
        return Err("Provider URL must contain the {query} placeholder.".into());
    }
    let remainder = url.replace("{query}", "q");
    if remainder.contains('{') || remainder.contains('}') {
        return Err("Provider URL may only use the {query} placeholder.".into());
    }
    if https_host(url).is_none() && https_host(&remainder).is_none() {
        return Err("Provider URL must be a valid https:// address.".into());
    }
    // Check host on the template prefix before any query string.
    let host = https_host(&format!("{}{}", url.split('?').next().unwrap_or(url), ""))
        .or_else(|| https_host(url))
        .ok_or_else(|| "Provider URL must be a valid https:// address.".to_string())?;
    if host.is_empty() {
        return Err("Provider URL must be a valid https:// address.".into());
    }
    Ok(())
}

// ------------------------------------------------------------ validation ----

/// Parse and validate a manifest. `app_version` is the running Lumen version.
pub fn parse_and_validate(json: &str, app_version: &str) -> Result<ExtensionManifest, String> {
    let manifest: ExtensionManifest = serde_json::from_str(json)
        .map_err(|error| format!("The manifest is not valid JSON in the expected format: {error}"))?;
    validate_manifest(&manifest, app_version)?;
    Ok(manifest)
}

pub fn validate_manifest(manifest: &ExtensionManifest, app_version: &str) -> Result<(), String> {
    if manifest.manifest_version != MANIFEST_VERSION {
        return Err(format!(
            "Unsupported manifestVersion {}. This version of Lumen supports manifestVersion {MANIFEST_VERSION}.",
            manifest.manifest_version
        ));
    }
    if !valid_relative_id(&manifest.id, 48) || manifest.id.len() < 2 {
        return Err(
            "The extension id must be 2–48 lowercase letters, digits or hyphens.".into(),
        );
    }
    let name = manifest.name.trim();
    if name.is_empty() || name.chars().count() > 60 {
        return Err("The extension name must be between 1 and 60 characters.".into());
    }
    if !valid_version(&manifest.version) {
        return Err("The extension version must look like 1.0.0.".into());
    }
    if manifest.description.chars().count() > 400 {
        return Err("The extension description is too long (max 400 characters).".into());
    }
    if manifest.lumen.api_version != API_VERSION {
        return Err(format!(
            "This extension needs extension API version {} but Lumen supports version {API_VERSION}.",
            manifest.lumen.api_version
        ));
    }
    if !valid_version(&manifest.lumen.min_version) {
        return Err("lumen.minVersion must look like 0.1.0.".into());
    }
    if !version_at_least(app_version, &manifest.lumen.min_version) {
        return Err(format!(
            "This extension needs Lumen {} or newer (installed: {app_version}).",
            manifest.lumen.min_version
        ));
    }

    let mut permissions: HashSet<Permission> = HashSet::new();
    for raw in &manifest.permissions {
        let permission = parse_permission(raw)
            .map_err(|error| format!("{error}"))?;
        if !permissions.insert(permission) {
            return Err(format!("Permission “{raw}” is listed more than once."));
        }
    }
    let network_hosts: HashSet<&str> = permissions
        .iter()
        .filter_map(|p| match p {
            Permission::Network(host) => Some(host.as_str()),
            _ => None,
        })
        .collect();
    let link_hosts: HashSet<&str> = permissions
        .iter()
        .filter_map(|p| match p {
            Permission::Links(host) => Some(host.as_str()),
            _ => None,
        })
        .collect();

    if manifest.search_providers.len() > MAX_PROVIDERS {
        return Err(format!(
            "An extension can declare at most {MAX_PROVIDERS} search providers."
        ));
    }
    if manifest.commands.len() > MAX_COMMANDS {
        return Err(format!(
            "An extension can declare at most {MAX_COMMANDS} commands."
        ));
    }
    if !manifest.search_providers.is_empty() && !permissions.contains(&Permission::SearchProvide) {
        return Err(
            "Search providers need the “search:provide” permission.".into(),
        );
    }
    if !manifest.commands.is_empty() && !permissions.contains(&Permission::Commands) {
        return Err("Commands need the “commands” permission.".into());
    }

    let mut ids: HashSet<&str> = HashSet::new();
    let mut triggers: HashSet<String> = HashSet::new();

    for provider in &manifest.search_providers {
        if !valid_relative_id(&provider.id, 40) {
            return Err(format!(
                "Provider id “{}” must use lowercase letters, digits or hyphens.",
                provider.id
            ));
        }
        if !ids.insert(provider.id.as_str()) {
            return Err(format!("Duplicate provider or command id “{}”.", provider.id));
        }
        if provider.name.trim().is_empty() || provider.name.chars().count() > 80 {
            return Err(format!(
                "Provider “{}” needs a name of 1–80 characters.",
                provider.id
            ));
        }
        if let Some(trigger) = &provider.trigger {
            let normalized = normalize_trigger(trigger);
            if !valid_trigger(&normalized) {
                return Err(format!(
                    "Provider trigger “{trigger}” is not valid. Use letters, digits, spaces or hyphens."
                ));
            }
            if !triggers.insert(format!("provider:{normalized}")) {
                return Err(format!("Duplicate trigger “{normalized}”."));
            }
        }
        validate_template(&provider.url)
            .map_err(|error| format!("Provider “{}”: {error}", provider.id))?;
        let rendered = provider.url.replace("{query}", "q");
        let host = https_host(&rendered)
            .ok_or_else(|| format!("Provider “{}”: URL must use https://.", provider.id))?;
        if !network_hosts.contains(host.as_str()) {
            return Err(format!(
                "Provider “{}” calls {host} but the manifest lacks the permission “network:{host}”.",
                provider.id
            ));
        }
        if provider.headers.len() > 8 {
            return Err(format!(
                "Provider “{}” declares too many headers (max 8).",
                provider.id
            ));
        }
        for (header, value) in &provider.headers {
            let lower = header.to_lowercase();
            if header.is_empty()
                || header.len() > 64
                || !header.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
                || matches!(
                    lower.as_str(),
                    "host" | "content-length" | "connection" | "transfer-encoding"
                )
            {
                return Err(format!(
                    "Provider “{}”: header “{header}” is not allowed.",
                    provider.id
                ));
            }
            if value.len() > 512
                || value
                    .chars()
                    .any(|c| c.is_control())
            {
                return Err(format!(
                    "Provider “{}”: the value of header “{header}” is not valid.",
                    provider.id
                ));
            }
        }
        for (label, path) in [
            ("resultsPath", Some(provider.results_path.as_str())),
            ("titlePath", Some(provider.title_path.as_str())),
            ("urlPath", Some(provider.url_path.as_str())),
            ("snippetPath", provider.snippet_path.as_deref()),
            ("metaPath", provider.meta_path.as_deref()),
        ] {
            if let Some(path) = path {
                if !valid_json_path(path) {
                    return Err(format!(
                        "Provider “{}”: {label} is not a valid JSON field path.",
                        provider.id
                    ));
                }
            }
        }
        if let Some(max) = provider.max_results {
            if max == 0 || max > MAX_RESULTS_LIMIT {
                return Err(format!(
                    "Provider “{}”: maxResults must be between 1 and {MAX_RESULTS_LIMIT}.",
                    provider.id
                ));
            }
        }
    }

    for command in &manifest.commands {
        if !valid_relative_id(&command.id, 40) {
            return Err(format!(
                "Command id “{}” must use lowercase letters, digits or hyphens.",
                command.id
            ));
        }
        if !ids.insert(command.id.as_str()) {
            return Err(format!("Duplicate provider or command id “{}”.", command.id));
        }
        let trigger = normalize_trigger(&command.trigger);
        if !valid_trigger(&trigger) {
            return Err(format!(
                "Command trigger “{}” is not valid. Use letters, digits, spaces or hyphens.",
                command.trigger
            ));
        }
        if !triggers.insert(format!("command:{trigger}")) {
            return Err(format!("Duplicate command trigger “{trigger}”."));
        }
        if command.title.en.trim().is_empty()
            || command.title.en.chars().count() > 80
            || command.description.en.chars().count() > 200
        {
            return Err(format!(
                "Command “{}” needs an English title (max 80 characters) and description (max 200 characters).",
                command.id
            ));
        }
        if command.action.action_type != "openUrl" {
            return Err(format!(
                "Command “{}” uses unsupported action type “{}”. Only openUrl is available.",
                command.id, command.action.action_type
            ));
        }
        let host = https_host(&command.action.url).ok_or_else(|| {
            format!(
                "Command “{}”: openUrl must be an https:// link.",
                command.id
            )
        })?;
        if !link_hosts.contains(host.as_str()) {
            return Err(format!(
                "Command “{}” opens {host} but the manifest lacks the permission “links:{host}”.",
                command.id
            ));
        }
    }
    Ok(())
}

// --------------------------------------------------------------- registry ----

#[derive(Debug, Clone)]
struct RegistryEntry {
    /// Folder name, also used as the display id for invalid manifests.
    folder_id: String,
    manifest: Option<ExtensionManifest>,
    error: Option<String>,
    bundled: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProviderInfo {
    pub id: String,
    pub name: String,
    pub description: String,
    pub trigger: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ExtensionCommandInfo {
    pub id: String,
    pub trigger: String,
    pub title: LocalizedText,
    pub description: LocalizedText,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ExtensionInfo {
    pub id: String,
    pub name: String,
    pub version: String,
    pub description: String,
    pub author: String,
    pub enabled: bool,
    pub valid: bool,
    pub error: Option<String>,
    pub permissions: Vec<String>,
    pub providers: Vec<ProviderInfo>,
    pub commands: Vec<ExtensionCommandInfo>,
    pub bundled: bool,
}

pub struct ExtensionsState {
    root: PathBuf,
    entries: Mutex<Vec<RegistryEntry>>,
}

fn disabled_ids(db: &Database) -> Vec<String> {
    let conn = db.reader();
    settings::get(&conn, KEY_DISABLED)
        .and_then(|raw| serde_json::from_str::<Vec<String>>(&raw).ok())
        .unwrap_or_default()
}

fn save_disabled(db: &Database, ids: &[String]) -> Result<(), String> {
    let conn = db.writer();
    let json = serde_json::to_string(ids).map_err(|e| e.to_string())?;
    settings::set(&conn, KEY_DISABLED, &json)
}

fn ensure_bundled_example(root: &Path) {
    let dir = root.join(EXAMPLE_ID);
    if fs::create_dir_all(&dir).is_err() {
        return;
    }
    let manifest = dir.join("manifest.json");
    if !manifest.exists() {
        let _ = fs::write(&manifest, EXAMPLE_MANIFEST);
    }
}

fn scan_root(root: &Path) -> Vec<RegistryEntry> {
    let mut entries = Vec::new();
    let Ok(read_dir) = fs::read_dir(root) else {
        return entries;
    };
    let app_version = env!("CARGO_PKG_VERSION");
    for item in read_dir.flatten() {
        let path = item.path();
        if !path.is_dir() {
            continue;
        }
        let folder_id = item.file_name().to_string_lossy().to_string();
        let manifest_path = path.join("manifest.json");
        if !manifest_path.is_file() {
            continue;
        }
        let bundled = folder_id == EXAMPLE_ID;
        let entry = match fs::read_to_string(&manifest_path) {
            Err(error) => RegistryEntry {
                folder_id,
                manifest: None,
                error: Some(format!("The manifest could not be read: {error}")),
                bundled,
            },
            Ok(text) => match parse_and_validate(&text, app_version) {
                Ok(manifest) if manifest.id != folder_id => RegistryEntry {
                    folder_id: folder_id.clone(),
                    manifest: None,
                    error: Some(format!(
                        "The manifest id “{}” does not match its folder name “{folder_id}”.",
                        manifest.id
                    )),
                    bundled,
                },
                Ok(manifest) => RegistryEntry {
                    folder_id,
                    manifest: Some(manifest),
                    error: None,
                    bundled,
                },
                Err(error) => RegistryEntry {
                    folder_id,
                    manifest: None,
                    error: Some(error),
                    bundled,
                },
            },
        };
        entries.push(entry);
    }
    entries.sort_by(|a, b| a.folder_id.cmp(&b.folder_id));
    entries
}

impl ExtensionsState {
    /// Prepare the extensions folder, install the bundled example on first
    /// run (never overwriting a user's copy) and load the registry.
    pub fn init(data_dir: &Path, db: &Database) -> std::sync::Arc<Self> {
        let root = data_dir.join("extensions");
        let _ = fs::create_dir_all(&root);
        ensure_bundled_example(&root);
        let state = std::sync::Arc::new(Self {
            root,
            entries: Mutex::new(Vec::new()),
        });
        state.reload(db);
        state
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    pub fn reload(&self, db: &Database) -> Vec<ExtensionInfo> {
        let entries = scan_root(&self.root);
        {
            let mut guard = self.entries.lock().unwrap_or_else(|e| e.into_inner());
            *guard = entries;
        }
        self.list(db)
    }

    pub fn list(&self, db: &Database) -> Vec<ExtensionInfo> {
        let disabled: HashSet<String> = disabled_ids(db).into_iter().collect();
        let guard = self.entries.lock().unwrap_or_else(|e| e.into_inner());
        guard
            .iter()
            .map(|entry| match &entry.manifest {
                Some(manifest) => ExtensionInfo {
                    id: manifest.id.clone(),
                    name: manifest.name.clone(),
                    version: manifest.version.clone(),
                    description: manifest.description.clone(),
                    author: manifest.author.clone(),
                    enabled: !disabled.contains(&manifest.id),
                    valid: true,
                    error: None,
                    permissions: manifest.permissions.clone(),
                    providers: manifest
                        .search_providers
                        .iter()
                        .map(|p| ProviderInfo {
                            id: p.id.clone(),
                            name: p.name.clone(),
                            description: p.description.clone(),
                            trigger: p.trigger.clone(),
                        })
                        .collect(),
                    commands: manifest
                        .commands
                        .iter()
                        .map(|c| ExtensionCommandInfo {
                            id: c.id.clone(),
                            trigger: c.trigger.clone(),
                            title: c.title.clone(),
                            description: c.description.clone(),
                        })
                        .collect(),
                    bundled: entry.bundled,
                },
                None => ExtensionInfo {
                    id: entry.folder_id.clone(),
                    name: entry.folder_id.clone(),
                    version: String::new(),
                    description: String::new(),
                    author: String::new(),
                    enabled: false,
                    valid: false,
                    error: entry.error.clone(),
                    permissions: Vec::new(),
                    providers: Vec::new(),
                    commands: Vec::new(),
                    bundled: entry.bundled,
                },
            })
            .collect()
    }

    pub fn set_enabled(
        &self,
        db: &Database,
        id: &str,
        enabled: bool,
    ) -> Result<Vec<ExtensionInfo>, String> {
        {
            let guard = self.entries.lock().unwrap_or_else(|e| e.into_inner());
            let known = guard
                .iter()
                .any(|entry| entry.manifest.as_ref().map(|m| m.id.as_str()) == Some(id));
            if !known {
                return Err("This extension is not installed.".into());
            }
        }
        let mut disabled = disabled_ids(db);
        disabled.retain(|existing| existing != id);
        if !enabled {
            disabled.push(id.to_string());
        }
        save_disabled(db, &disabled)?;
        Ok(self.list(db))
    }

    /// Snapshot of enabled, valid manifests.
    fn enabled_manifests(&self, db: &Database) -> Vec<ExtensionManifest> {
        let disabled: HashSet<String> = disabled_ids(db).into_iter().collect();
        let guard = self.entries.lock().unwrap_or_else(|e| e.into_inner());
        guard
            .iter()
            .filter_map(|entry| {
                let manifest = entry.manifest.as_ref()?;
                if disabled.contains(&manifest.id) {
                    None
                } else {
                    Some(manifest.clone())
                }
            })
            .collect()
    }
}

// ------------------------------------------------------- search providers ----

fn json_path<'a>(value: &'a Value, path: &str) -> Option<&'a Value> {
    let mut current = value;
    for segment in path.split('.') {
        if segment.is_empty() {
            return None;
        }
        if segment.chars().all(|c| c.is_ascii_digit()) {
            let index: usize = segment.parse().ok()?;
            current = current.as_array()?.get(index)?;
        } else {
            current = current.get(segment)?;
        }
    }
    Some(current)
}

fn scalar_string(value: &Value) -> Option<String> {
    match value {
        Value::String(text) => Some(text.clone()),
        Value::Number(number) => Some(number.to_string()),
        Value::Bool(flag) => Some(flag.to_string()),
        _ => None,
    }
}

fn clean_text(value: &str, max_chars: usize) -> String {
    let collapsed = value.split_whitespace().collect::<Vec<_>>().join(" ");
    if collapsed.chars().count() <= max_chars {
        collapsed
    } else {
        collapsed.chars().take(max_chars.saturating_sub(1)).collect::<String>() + "…"
    }
}

fn link_allowed(manifest: &ExtensionManifest, url: &str, host: &str) -> bool {
    let allowed: HashSet<&str> = manifest
        .permissions
        .iter()
        .filter_map(|raw| raw.strip_prefix("links:"))
        .collect();
    https_host(url).as_deref() == Some(host) && allowed.contains(host)
}

fn trigger_matches(query: &str, trigger: &str) -> Option<String> {
    let query = normalize_trigger(query);
    let trigger = normalize_trigger(trigger);
    if query == trigger {
        return Some(String::new());
    }
    let prefix = format!("{trigger} ");
    query
        .strip_prefix(&prefix)
        .map(|rest| rest.trim().to_string())
}

/// Run all enabled search providers whose trigger matches the query.
/// Failures are isolated per provider and never abort other results.
pub fn search(db: &Database, state: &ExtensionsState, query: &str, _lang: &str) -> Vec<WebResult> {
    let normalized = normalize_trigger(query);
    if normalized.is_empty() {
        return Vec::new();
    }
    let mut results: Vec<WebResult> = Vec::new();
    for manifest in state.enabled_manifests(db) {
        for provider in &manifest.search_providers {
            if results.len() >= MAX_TOTAL_RESULTS {
                return results;
            }
            let term = match &provider.trigger {
                Some(trigger) => match trigger_matches(&normalized, trigger) {
                    Some(rest) if !rest.is_empty() => rest,
                    _ => continue,
                },
                None => {
                    if normalized.chars().count() < 2 {
                        continue;
                    }
                    normalized.clone()
                }
            };
            let url = provider
                .url
                .replace("{query}", &crate::websearch::percent_encode(&term));
            let rendered = provider.url.replace("{query}", "q");
            let Some(host) = https_host(&rendered) else {
                continue;
            };
            let header_owned: Vec<(String, String)> = provider
                .headers
                .iter()
                .map(|(k, v)| (k.clone(), v.clone()))
                .collect();
            let headers: Vec<(&str, &str)> = header_owned
                .iter()
                .map(|(k, v)| (k.as_str(), v.as_str()))
                .collect();
            let response = match crate::system::http_get(&url, &headers, MAX_RESPONSE_BYTES) {
                Ok(response) => response,
                Err(error) => {
                    crate::elog!(
                        "lumen: extension {} provider {} failed: {error}",
                        manifest.id,
                        provider.id
                    );
                    continue;
                }
            };
            if response.status != 200 {
                crate::elog!(
                    "lumen: extension {} provider {} returned HTTP {}",
                    manifest.id,
                    provider.id,
                    response.status
                );
                continue;
            }
            let Ok(value) = serde_json::from_slice::<Value>(&response.body) else {
                crate::elog!(
                    "lumen: extension {} provider {} returned invalid JSON",
                    manifest.id,
                    provider.id
                );
                continue;
            };
            let Some(items) = json_path(&value, &provider.results_path).and_then(|v| v.as_array())
            else {
                continue;
            };
            let max_results = provider
                .max_results
                .unwrap_or(MAX_RESULTS_DEFAULT)
                .min(MAX_RESULTS_LIMIT) as usize;
            for (index, item) in items.iter().take(max_results).enumerate() {
                if results.len() >= MAX_TOTAL_RESULTS {
                    break;
                }
                let Some(url) = json_path(item, &provider.url_path).and_then(scalar_string) else {
                    continue;
                };
                let Some(link_host) = https_host(&url) else {
                    continue;
                };
                if !link_allowed(&manifest, &url, &link_host) {
                    continue;
                }
                // The declared network host must be the link host too unless
                // the extension explicitly lists the link host as a permission.
                if link_host != host && !manifest.permissions.contains(&format!("links:{link_host}")) {
                    continue;
                }
                let Some(title) = json_path(item, &provider.title_path).and_then(scalar_string) else {
                    continue;
                };
                let title = clean_text(&title, 100);
                if title.is_empty() {
                    continue;
                }
                let snippet = provider
                    .snippet_path
                    .as_deref()
                    .and_then(|path| json_path(item, path))
                    .and_then(scalar_string)
                    .unwrap_or_default();
                let meta = provider
                    .meta_path
                    .as_deref()
                    .and_then(|path| json_path(item, path))
                    .and_then(scalar_string)
                    .unwrap_or_default();
                let mut description = clean_text(&snippet, 160);
                if !meta.is_empty() {
                    if !description.is_empty() {
                        description.push_str(" · ");
                    }
                    description.push_str(&format!("★ {meta}"));
                }
                results.push(WebResult {
                    id: format!("ext-{}-{}-{index}", manifest.id, provider.id),
                    title,
                    url,
                    description,
                    domain: link_host,
                    favicon_url: None,
                    thumbnail_url: None,
                });
            }
        }
    }
    results
}

// -------------------------------------------------------------- commands ----

fn command_badge(lang: &str) -> String {
    match lang {
        "it" => "Comando estensione".into(),
        "de" => "Erweiterungsbefehl".into(),
        _ => "Extension command".into(),
    }
}

/// Extension commands whose trigger phrase matches the query exactly.
pub fn evaluate_commands(
    db: &Database,
    state: &ExtensionsState,
    query: &str,
    lang: &str,
) -> Vec<SmartResult> {
    let normalized = normalize_trigger(query);
    if normalized.is_empty() {
        return Vec::new();
    }
    let mut out = Vec::new();
    for manifest in state.enabled_manifests(db) {
        for command in &manifest.commands {
            if normalize_trigger(&command.trigger) != normalized {
                continue;
            }
            let title = command.title.resolve(lang).to_string();
            let description = command.description.resolve(lang).to_string();
            out.push(SmartResult {
                id: format!("extcmd-{}-{}", manifest.id, command.id),
                category: "command".into(),
                title,
                subtitle: if description.is_empty() {
                    manifest.name.clone()
                } else {
                    description
                },
                badge: command_badge(lang),
                copy_value: String::new(),
                status: None,
                status_label: None,
                detail: None,
                provider: None,
                rate_date: None,
                last_success_at: None,
                command: Some(crate::syscmd::CommandPayload {
                    id: format!("ext:{}:{}", manifest.id, command.id),
                    args: Default::default(),
                    icon: "extension".into(),
                    requires_confirmation: false,
                    severity: "normal".into(),
                }),
            });
        }
    }
    out
}

/// Run an extension command by its qualified id (`ext:<extension>:<command>`).
pub fn execute_command(
    db: &Database,
    state: &ExtensionsState,
    qualified_id: &str,
    lang: &str,
) -> Result<String, String> {
    let mut parts = qualified_id.splitn(3, ':');
    let prefix = parts.next().unwrap_or("");
    let extension_id = parts.next().unwrap_or("");
    let command_id = parts.next().unwrap_or("");
    if prefix != "ext" || extension_id.is_empty() || command_id.is_empty() {
        return Err("The extension command is not valid.".into());
    }
    let manifest = state
        .enabled_manifests(db)
        .into_iter()
        .find(|manifest| manifest.id == extension_id)
        .ok_or_else(|| {
            if lang == "it" {
                "L'estensione non è installata o è disattivata.".to_string()
            } else if lang == "de" {
                "Die Erweiterung ist nicht installiert oder deaktiviert.".to_string()
            } else {
                "The extension is not installed or is disabled.".to_string()
            }
        })?;
    let command = manifest
        .commands
        .iter()
        .find(|command| command.id == command_id)
        .ok_or_else(|| "The extension command is not available.".to_string())?;
    let url = command.action.url.as_str();
    let host = https_host(url).ok_or_else(|| "The extension link is not valid.".to_string())?;
    if command.action.action_type != "openUrl" || !link_allowed(&manifest, url, &host) {
        return Err("The extension link is not allowed by its permissions.".to_string());
    }
    crate::system::shell_open(url)?;
    let title = command.title.resolve(lang);
    Ok(match lang {
        "it" => format!("Apertura di {title}…"),
        "de" => format!("{title} wird geöffnet…"),
        _ => format!("Opening {title}…"),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bundled() -> ExtensionManifest {
        parse_and_validate(EXAMPLE_MANIFEST, "0.1.0").expect("bundled manifest is valid")
    }

    #[test]
    fn bundled_manifest_is_valid_and_versioned() {
        let manifest = bundled();
        assert_eq!(manifest.id, "github-explorer");
        assert_eq!(manifest.manifest_version, MANIFEST_VERSION);
        assert_eq!(manifest.lumen.api_version, API_VERSION);
        assert!(!manifest.search_providers.is_empty());
        assert!(!manifest.commands.is_empty());
        assert!(manifest.permissions.iter().any(|p| p == "network:api.github.com"));
        assert!(manifest.permissions.iter().any(|p| p == "links:github.com"));
        let json = serde_json::to_string(&manifest).unwrap();
        assert!(json.contains("search:provide"));
    }

    #[test]
    fn rejects_unknown_permissions_and_missing_host_permissions() {
        let mut manifest = bundled();
        manifest.permissions.push("filesystem:all".into());
        assert!(validate_manifest(&manifest, "0.1.0").is_err());

        let mut manifest = bundled();
        manifest
            .permissions
            .retain(|permission| permission != "network:api.github.com");
        let error = validate_manifest(&manifest, "0.1.0").unwrap_err();
        assert!(error.contains("network:api.github.com"), "{error}");

        let mut manifest = bundled();
        manifest
            .permissions
            .retain(|permission| permission != "links:github.com");
        assert!(validate_manifest(&manifest, "0.1.0").is_err());
    }

    #[test]
    fn rejects_unsafe_urls_paths_and_versions() {
        let mut manifest = bundled();
        manifest.search_providers[0].url = "http://api.github.com/search?q={query}".into();
        assert!(validate_manifest(&manifest, "0.1.0").is_err());

        let mut manifest = bundled();
        manifest.search_providers[0].url =
            "https://api.github.com/search?q={query}&x={other}".into();
        assert!(validate_manifest(&manifest, "0.1.0").is_err());

        let mut manifest = bundled();
        manifest.search_providers[0].url = "https://evil.example/search?q={query}".into();
        assert!(validate_manifest(&manifest, "0.1.0").is_err());

        let mut manifest = bundled();
        manifest.search_providers[0].title_path = "items..title".into();
        assert!(validate_manifest(&manifest, "0.1.0").is_err());

        let mut manifest = bundled();
        manifest.commands[0].action.url = "https://evil.example/".into();
        assert!(validate_manifest(&manifest, "0.1.0").is_err());

        let mut manifest = bundled();
        manifest.commands[0].action.action_type = "shell".into();
        assert!(validate_manifest(&manifest, "0.1.0").is_err());

        let mut manifest = bundled();
        manifest.lumen.min_version = "9.0.0".into();
        let error = validate_manifest(&manifest, "0.1.0").unwrap_err();
        assert!(error.contains("needs Lumen 9.0.0"), "{error}");

        let mut manifest = bundled();
        manifest.lumen.api_version = 99;
        assert!(validate_manifest(&manifest, "0.1.0").is_err());
    }

    #[test]
    fn validates_ids_triggers_and_duplicates() {
        let mut manifest = bundled();
        manifest.id = "Bad ID!".into();
        assert!(validate_manifest(&manifest, "0.1.0").is_err());

        let mut manifest = bundled();
        manifest.commands[0].trigger = "gh trending".into();
        manifest.commands.push(manifest.commands[0].clone());
        manifest.commands[1].id = "trending-two".into();
        assert!(validate_manifest(&manifest, "0.1.0").is_err());
    }

    #[test]
    fn extracts_json_paths_and_matches_triggers() {
        let sample: Value = serde_json::json!({
            "items": [{"full_name": "tauri-apps/tauri", "html_url": "https://github.com/tauri-apps/tauri", "stargazers_count": 12345}]
        });
        let items = json_path(&sample, "items").unwrap().as_array().unwrap();
        assert_eq!(
            json_path(&items[0], "full_name").and_then(scalar_string).as_deref(),
            Some("tauri-apps/tauri")
        );
        assert_eq!(json_path(&sample, "items.0.stargazers_count").and_then(scalar_string).as_deref(), Some("12345"));
        assert!(json_path(&sample, "missing").is_none());
        assert!(json_path(&sample, "items.9.full_name").is_none());

        assert_eq!(trigger_matches("gh tauri", "gh").as_deref(), Some("tauri"));
        assert_eq!(trigger_matches("GH   Tauri  App", "gh").as_deref(), Some("tauri app"));
        assert_eq!(trigger_matches("gh", "gh").as_deref(), Some(""));
        assert!(trigger_matches("github tauri", "gh").is_none());
        assert!(trigger_matches("ghost tauri", "gh").is_none());
    }

    #[test]
    fn localized_text_falls_back_to_english() {
        let text = LocalizedText {
            en: "Trending".into(),
            it: Some("Tendenze".into()),
            de: None,
        };
        assert_eq!(text.resolve("it"), "Tendenze");
        assert_eq!(text.resolve("de"), "Trending");
        assert_eq!(text.resolve("en"), "Trending");
        let empty = LocalizedText {
            en: "Trending".into(),
            it: Some("  ".into()),
            de: None,
        };
        assert_eq!(empty.resolve("it"), "Trending");
    }

    #[test]
    fn host_checks_reject_non_https_and_subdomain_tricks() {
        assert_eq!(https_host("https://api.github.com/search?q=x").as_deref(), Some("api.github.com"));
        assert!(https_host("http://api.github.com/search").is_none());
        assert!(https_host("https://api.github.com@evil.example/").is_none());
        assert!(https_host("https://evil.example/api.github.com").is_some());
        assert!(!valid_hostname("localhost"));
        assert!(!valid_hostname("127.0.0.1"));
        assert!(!valid_hostname("api.github.com:443"));
    }
}
