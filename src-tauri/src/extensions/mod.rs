//! Extension ecosystem: versioned declarative manifests (v1 and v2),
//! permission model, local registry, configuration with DPAPI secrets,
//! search providers and safe built-in handlers.
//!
//! Extensions never run code from the extension folder. A manifest describes
//! HTTPS search providers, link commands and a small set of audited built-in
//! handlers (Developer Tools, Translator, Unit Tools). Every network host and
//! link host must be listed in `permissions`.

mod builtin;
mod install;

pub use install::ExtensionInstallOutcome;

use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use base64::{engine::general_purpose::STANDARD, Engine as _};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::database::{settings, Database};
use crate::smart::SmartResult;
use crate::websearch::WebResult;

pub const API_VERSION: u32 = 1;
pub const MANIFEST_VERSION: u32 = 2;
pub const EXAMPLE_ID: &str = "github-explorer";
pub const MAX_MANIFEST_BYTES: usize = 256 * 1024;

const KEY_DISABLED: &str = "extensions.disabled";
const KEY_CONFIG_PREFIX: &str = "extensions.config.";
const KEY_SECRET_PREFIX: &str = "extensions.secret.";
const KEY_APPROVED_PREFIX: &str = "extensions.approved.";
const SEED_MARKER: &str = ".bundled-v2";

const MAX_PROVIDERS: usize = 10;
const MAX_COMMANDS: usize = 20;
const MAX_ACTIONS: usize = 20;
const MAX_CONFIG_FIELDS: usize = 20;
const MAX_RESULTS_DEFAULT: u32 = 5;
const MAX_RESULTS_LIMIT: u32 = 10;
const MAX_TOTAL_RESULTS: usize = 12;
const MAX_RESPONSE_BYTES: usize = 1024 * 1024;
const MAX_ICON_BYTES: usize = 256 * 1024;

struct BundledExtension {
    id: &'static str,
    manifest: &'static str,
    icon: &'static str,
}

const BUNDLED: &[BundledExtension] = &[
    BundledExtension {
        id: "github-explorer",
        manifest: include_str!("../../../extensions/github-explorer/manifest.json"),
        icon: include_str!("../../../extensions/github-explorer/icon.svg"),
    },
    BundledExtension {
        id: "developer-tools",
        manifest: include_str!("../../../extensions/developer-tools/manifest.json"),
        icon: include_str!("../../../extensions/developer-tools/icon.svg"),
    },
    BundledExtension {
        id: "translator",
        manifest: include_str!("../../../extensions/translator/manifest.json"),
        icon: include_str!("../../../extensions/translator/icon.svg"),
    },
    BundledExtension {
        id: "unit-tools",
        manifest: include_str!("../../../extensions/unit-tools/manifest.json"),
        icon: include_str!("../../../extensions/unit-tools/icon.svg"),
    },
];

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct LocalizedText {
    pub en: String,
    #[serde(default)]
    pub it: Option<String>,
    #[serde(default)]
    pub de: Option<String>,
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

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct CommandAction {
    #[serde(rename = "type")]
    pub action_type: String,
    #[serde(default)]
    pub url: String,
    #[serde(default)]
    pub handler: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ManifestAction {
    pub id: String,
    #[serde(flatten)]
    pub action: CommandAction,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExtensionCommand {
    pub id: String,
    pub trigger: String,
    pub title: LocalizedText,
    #[serde(default)]
    pub description: LocalizedText,
    #[serde(default)]
    pub action: Option<CommandAction>,
    #[serde(default)]
    pub action_id: Option<String>,
    #[serde(default)]
    pub accepts_query: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ConfigOption {
    pub value: String,
    pub label: LocalizedText,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ConfigField {
    pub key: String,
    #[serde(rename = "type")]
    pub field_type: String,
    pub label: LocalizedText,
    #[serde(default)]
    pub description: LocalizedText,
    #[serde(default)]
    pub default: Option<Value>,
    #[serde(default)]
    pub options: Vec<ConfigOption>,
    #[serde(default)]
    pub required: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct ConfigSchema {
    #[serde(default)]
    pub fields: Vec<ConfigField>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct LocalizationMeta {
    #[serde(default)]
    pub default_language: Option<String>,
    #[serde(default)]
    pub languages: Vec<String>,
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
    #[serde(default)]
    pub icon: Option<String>,
    pub lumen: Compatibility,
    #[serde(default)]
    pub permissions: Vec<String>,
    #[serde(default)]
    pub search_providers: Vec<SearchProvider>,
    #[serde(default)]
    pub actions: Vec<ManifestAction>,
    #[serde(default)]
    pub commands: Vec<ExtensionCommand>,
    #[serde(default)]
    pub configuration: Option<ConfigSchema>,
    #[serde(default)]
    pub localization: Option<LocalizationMeta>,
}

impl ExtensionManifest {
    pub fn effective_action<'a>(&'a self, command: &'a ExtensionCommand) -> Option<&'a CommandAction> {
        if let Some(action) = &command.action {
            return Some(action);
        }
        command.action_id.as_deref().and_then(|id| {
            self.actions
                .iter()
                .find(|action| action.id == id)
                .map(|action| &action.action)
        })
    }
}

// ----------------------------------------------------------- permissions ----

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Permission {
    SearchProvide,
    Commands,
    Network(String),
    Links(String),
    ClipboardRead,
    ClipboardWrite,
    FilesRead,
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
        "clipboard:read" => Ok(Permission::ClipboardRead),
        "clipboard:write" => Ok(Permission::ClipboardWrite),
        "files:read" => Ok(Permission::FilesRead),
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
                    "Unknown permission “{other}”. Allowed: search:provide, commands, network:<host>, links:<host>, clipboard:read, clipboard:write, files:read."
                ))
            }
        }
    }
}

fn https_host(url: &str) -> Option<String> {
    let rest = url.strip_prefix("https://")?;
    let authority = rest.split(['/', '?', '#']).next().unwrap_or("");
    if authority.is_empty() || authority.contains('@') || authority.contains([':', '[', ']']) {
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

fn valid_config_key(key: &str) -> bool {
    let mut chars = key.chars();
    match chars.next() {
        Some(first) if first.is_ascii_lowercase() => {}
        _ => return false,
    }
    key.len() <= 48
        && key
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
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
    text.trim()
        .to_lowercase()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

fn valid_trigger(trigger: &str) -> bool {
    !trigger.is_empty()
        && trigger.chars().count() <= 40
        && trigger
            .chars()
            .all(|c| c.is_alphanumeric() || c == ' ' || c == '-' || c == '_')
}

fn valid_icon_name(name: &str) -> bool {
    if name.is_empty() || name.len() > 64 || name.contains(['/', '\\']) || name.starts_with('.') {
        return false;
    }
    let Some((stem, ext)) = name.rsplit_once('.') else {
        return false;
    };
    !stem.is_empty()
        && stem
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
        && matches!(
            ext.to_ascii_lowercase().as_str(),
            "png" | "svg" | "jpg" | "jpeg" | "webp" | "ico"
        )
}

fn valid_language_code(code: &str) -> bool {
    let mut parts = code.split('-');
    let Some(base) = parts.next() else {
        return false;
    };
    if base.len() != 2 || !base.chars().all(|c| c.is_ascii_lowercase()) {
        return false;
    }
    match parts.next() {
        None => parts.next().is_none(),
        Some(region) => {
            (2..=3).contains(&region.len())
                && region.chars().all(|c| c.is_ascii_alphanumeric())
                && parts.next().is_none()
        }
    }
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
    if https_host(&remainder).is_none() {
        return Err("Provider URL must be a valid https:// address.".into());
    }
    Ok(())
}

// ------------------------------------------------------------ validation ----

/// Parse and validate a manifest. `app_version` is the running Lumen version.
pub fn parse_and_validate(json: &str, app_version: &str) -> Result<ExtensionManifest, String> {
    if json.len() > MAX_MANIFEST_BYTES {
        return Err("The manifest is too large (max 256 KB).".into());
    }
    let manifest: ExtensionManifest = serde_json::from_str(json)
        .map_err(|error| format!("The manifest is not valid JSON in the expected format: {error}"))?;
    validate_manifest(&manifest, app_version)?;
    Ok(manifest)
}

fn validate_action(
    action: &CommandAction,
    label: &str,
    link_hosts: &HashSet<&str>,
    permissions: &HashSet<Permission>,
) -> Result<(), String> {
    match action.action_type.as_str() {
        "openUrl" => {
            if action.handler.is_some() {
                return Err(format!("{label}: openUrl actions cannot declare a handler."));
            }
            let host = https_host(&action.url)
                .ok_or_else(|| format!("{label}: openUrl must be an https:// link."))?;
            if !link_hosts.contains(host.as_str()) {
                return Err(format!(
                    "{label} opens {host} but the manifest lacks the permission “links:{host}”."
                ));
            }
        }
        "handler" => {
            let handler = action
                .handler
                .as_deref()
                .ok_or_else(|| format!("{label}: handler actions need a handler name."))?;
            if !builtin::ALLOWED_HANDLERS.contains(&handler) {
                return Err(format!(
                    "{label}: unsupported handler “{handler}”. Allowed: {}.",
                    builtin::ALLOWED_HANDLERS.join(", ")
                ));
            }
            if !permissions.contains(&Permission::ClipboardWrite) {
                return Err(format!(
                    "{label}: handler “{handler}” copies its result and needs the “clipboard:write” permission."
                ));
            }
            if handler == "translate"
                && !permissions
                    .iter()
                    .any(|permission| matches!(permission, Permission::Network(_)))
            {
                return Err(format!(
                    "{label}: the translate handler needs a “network:<host>” permission."
                ));
            }
        }
        other => {
            return Err(format!(
                "{label}: unsupported action type “{other}”. Allowed: openUrl, handler."
            ));
        }
    }
    Ok(())
}

fn validate_configuration(config: &ConfigSchema) -> Result<(), String> {
    if config.fields.is_empty() || config.fields.len() > MAX_CONFIG_FIELDS {
        return Err(format!(
            "configuration.fields must contain between 1 and {MAX_CONFIG_FIELDS} fields."
        ));
    }
    let mut keys: HashSet<&str> = HashSet::new();
    for field in &config.fields {
        if !valid_config_key(&field.key) {
            return Err(format!(
                "Configuration key “{}” must start with a lowercase letter and use only letters, digits, “-” or “_”.",
                field.key
            ));
        }
        if !keys.insert(field.key.as_str()) {
            return Err(format!("Duplicate configuration field “{}”.", field.key));
        }
        if field.label.en.trim().is_empty() || field.label.en.chars().count() > 80 {
            return Err(format!(
                "Configuration field “{}” needs an English label (max 80 characters).",
                field.key
            ));
        }
        if field.description.en.chars().count() > 300 {
            return Err(format!(
                "Configuration field “{}” description is too long (max 300 characters).",
                field.key
            ));
        }
        match field.field_type.as_str() {
            "string" | "secret" => {
                if !field.options.is_empty() && field.field_type == "string" {
                    return Err(format!(
                        "Configuration field “{}”: only select fields may declare options.",
                        field.key
                    ));
                }
                if field.field_type == "secret" {
                    if field.default.is_some() {
                        return Err(format!(
                            "Configuration field “{}”: secret fields cannot have a default value.",
                            field.key
                        ));
                    }
                } else if let Some(default) = &field.default {
                    match default.as_str() {
                        Some(text) if text.chars().count() <= 500 => {}
                        _ => {
                            return Err(format!(
                                "Configuration field “{}”: default must be a string (max 500 characters).",
                                field.key
                            ))
                        }
                    }
                }
            }
            "boolean" => {
                if let Some(default) = &field.default {
                    if !default.is_boolean() {
                        return Err(format!(
                            "Configuration field “{}”: default must be true or false.",
                            field.key
                        ));
                    }
                }
            }
            "select" => {
                if field.options.is_empty() || field.options.len() > 20 {
                    return Err(format!(
                        "Configuration field “{}”: select fields need 1–20 options.",
                        field.key
                    ));
                }
                let mut values: HashSet<&str> = HashSet::new();
                for option in &field.options {
                    if option.value.is_empty() || option.value.chars().count() > 80 {
                        return Err(format!(
                            "Configuration field “{}”: option values must be 1–80 characters.",
                            field.key
                        ));
                    }
                    if !values.insert(option.value.as_str()) {
                        return Err(format!(
                            "Configuration field “{}”: duplicate option “{}”.",
                            field.key, option.value
                        ));
                    }
                    if option.label.en.trim().is_empty()
                        || option.label.en.chars().count() > 80
                    {
                        return Err(format!(
                            "Configuration field “{}”: every option needs an English label.",
                            field.key
                        ));
                    }
                }
                if let Some(default) = &field.default {
                    let value = default.as_str().ok_or_else(|| {
                        format!(
                            "Configuration field “{}”: select default must be a string.",
                            field.key
                        )
                    })?;
                    if !values.contains(value) {
                        return Err(format!(
                            "Configuration field “{}”: default “{value}” is not one of the options.",
                            field.key
                        ));
                    }
                }
            }
            other => {
                return Err(format!(
                    "Configuration field “{}”: unsupported type “{other}”. Allowed: string, boolean, select, secret.",
                    field.key
                ));
            }
        }
    }
    Ok(())
}

fn validate_localization(meta: &LocalizationMeta) -> Result<(), String> {
    if meta.languages.len() > 12 {
        return Err("localization.languages can list at most 12 languages.".into());
    }
    let mut seen: HashSet<&str> = HashSet::new();
    for language in &meta.languages {
        if !valid_language_code(language) {
            return Err(format!(
                "localization.languages entry “{language}” must look like en, it, de or pt-BR."
            ));
        }
        if !seen.insert(language.as_str()) {
            return Err(format!(
                "localization.languages lists “{language}” more than once."
            ));
        }
    }
    if let Some(default) = &meta.default_language {
        if !valid_language_code(default) {
            return Err(
                "localization.defaultLanguage must look like en, it or de.".into(),
            );
        }
        if !meta.languages.is_empty() && !seen.contains(default.as_str()) {
            return Err(
                "localization.defaultLanguage must be listed in localization.languages.".into(),
            );
        }
    }
    Ok(())
}

pub fn validate_manifest(manifest: &ExtensionManifest, app_version: &str) -> Result<(), String> {
    if manifest.manifest_version != 1 && manifest.manifest_version != MANIFEST_VERSION {
        return Err(format!(
            "Unsupported manifestVersion {}. This version of Lumen supports manifestVersion 1 and {MANIFEST_VERSION}.",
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
    if manifest.author.chars().count() > 80 {
        return Err("The extension author is too long (max 80 characters).".into());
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
    if let Some(icon) = &manifest.icon {
        if !valid_icon_name(icon) {
            return Err(
                "icon must be a plain file name such as icon.svg or icon.png in the extension folder."
                    .into(),
            );
        }
    }
    if let Some(meta) = &manifest.localization {
        validate_localization(meta)?;
    }
    if let Some(config) = &manifest.configuration {
        validate_configuration(config)?;
    }

    let mut permissions: HashSet<Permission> = HashSet::new();
    for raw in &manifest.permissions {
        let permission = parse_permission(raw)?;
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
    if manifest.actions.len() > MAX_ACTIONS {
        return Err(format!(
            "An extension can declare at most {MAX_ACTIONS} actions."
        ));
    }
    if !manifest.search_providers.is_empty()
        && !permissions.contains(&Permission::SearchProvide)
    {
        return Err("Search providers need the “search:provide” permission.".into());
    }
    if !manifest.commands.is_empty() && !permissions.contains(&Permission::Commands) {
        return Err("Commands need the “commands” permission.".into());
    }

    let mut ids: HashSet<&str> = HashSet::new();
    let mut triggers: HashSet<String> = HashSet::new();

    let mut action_ids: HashSet<&str> = HashSet::new();
    for action in &manifest.actions {
        if !valid_relative_id(&action.id, 40) {
            return Err(format!(
                "Action id “{}” must use lowercase letters, digits or hyphens.",
                action.id
            ));
        }
        if !action_ids.insert(action.id.as_str()) {
            return Err(format!("Duplicate action id “{}”.", action.id));
        }
        validate_action(
            &action.action,
            &format!("Action “{}”", action.id),
            &link_hosts,
            &permissions,
        )?;
    }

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
            if value.len() > 512 || value.chars().any(|c| c.is_control()) {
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
        if command.action.is_some() == command.action_id.is_some() {
            return Err(format!(
                "Command “{}” must declare exactly one of action or actionId.",
                command.id
            ));
        }
        if let Some(action_id) = &command.action_id {
            if !action_ids.contains(action_id.as_str()) {
                return Err(format!(
                    "Command “{}” references unknown actionId “{action_id}”.",
                    command.id
                ));
            }
        }
        if let Some(action) = command.action.as_ref() {
            validate_action(
                action,
                &format!("Command “{}”", command.id),
                &link_hosts,
                &permissions,
            )?;
        }
        let effective = manifest.effective_action(command);
        if command.accepts_query
            && effective.map(|action| action.action_type.as_str()) != Some("handler")
        {
            return Err(format!(
                "Command “{}”: acceptsQuery is only valid for handler actions.",
                command.id
            ));
        }
    }
    Ok(())
}

// --------------------------------------------------------------- registry ----

#[derive(Debug, Clone)]
struct RegistryEntry {
    folder_id: String,
    manifest: Option<ExtensionManifest>,
    error: Option<String>,
    bundled: bool,
    pending_permissions: Vec<String>,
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
    pub accepts_query: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ExtensionActionInfo {
    pub id: String,
    pub action_type: String,
    pub url: Option<String>,
    pub handler: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ExtensionInfo {
    pub id: String,
    pub name: String,
    pub version: String,
    pub description: String,
    pub author: String,
    pub manifest_version: u32,
    pub icon: Option<String>,
    pub enabled: bool,
    pub valid: bool,
    pub status: String,
    pub error: Option<String>,
    pub pending_permissions: Vec<String>,
    pub permissions: Vec<String>,
    pub providers: Vec<ProviderInfo>,
    pub commands: Vec<ExtensionCommandInfo>,
    pub actions: Vec<ExtensionActionInfo>,
    pub has_configuration: bool,
    pub bundled: bool,
}

pub struct ExtensionsState {
    root: PathBuf,
    entries: Mutex<Vec<RegistryEntry>>,
}

fn approved_key(id: &str) -> String {
    format!("{KEY_APPROVED_PREFIX}{id}")
}

fn config_key(id: &str) -> String {
    format!("{KEY_CONFIG_PREFIX}{id}")
}

fn secret_key(id: &str, field: &str) -> String {
    format!("{KEY_SECRET_PREFIX}{id}.{field}")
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

fn seed_bundled(root: &Path) {
    let marker = root.join(SEED_MARKER);
    if marker.exists() {
        return;
    }
    for bundled in BUNDLED {
        let dir = root.join(bundled.id);
        if fs::create_dir_all(&dir).is_err() {
            continue;
        }
        let _ = fs::write(dir.join("manifest.json"), bundled.manifest);
        let _ = fs::write(dir.join("icon.svg"), bundled.icon);
    }
    let _ = fs::write(&marker, env!("CARGO_PKG_VERSION"));
}

fn scan_root(root: &Path, db: &Database) -> Vec<RegistryEntry> {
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
        if folder_id.starts_with('.') {
            continue;
        }
        let manifest_path = path.join("manifest.json");
        if !manifest_path.is_file() {
            continue;
        }
        let bundled = BUNDLED.iter().any(|entry| entry.id == folder_id);
        let entry = match fs::read_to_string(&manifest_path) {
            Err(error) => RegistryEntry {
                folder_id,
                manifest: None,
                error: Some(format!("The manifest could not be read: {error}")),
                bundled,
                pending_permissions: Vec::new(),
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
                    pending_permissions: Vec::new(),
                },
                Ok(manifest) => {
                    let key = approved_key(&manifest.id);
                    let previous = {
                        let conn = db.reader();
                        settings::get(&conn, &key)
                            .and_then(|raw| serde_json::from_str::<Vec<String>>(&raw).ok())
                    };
                    match previous {
                        None => {
                            if let Ok(json) = serde_json::to_string(&manifest.permissions) {
                                let conn = db.writer();
                                let _ = settings::set(&conn, &key, &json);
                            }
                            RegistryEntry {
                                folder_id,
                                manifest: Some(manifest),
                                error: None,
                                bundled,
                                pending_permissions: Vec::new(),
                            }
                        }
                        Some(approved) => {
                            let extras: Vec<String> = manifest
                                .permissions
                                .iter()
                                .filter(|permission| !approved.contains(permission))
                                .cloned()
                                .collect();
                            if extras.is_empty() {
                                RegistryEntry {
                                    folder_id,
                                    manifest: Some(manifest),
                                    error: None,
                                    bundled,
                                    pending_permissions: Vec::new(),
                                }
                            } else {
                                RegistryEntry {
                                    error: Some(format!(
                                        "This update requests new permissions: {}.",
                                        extras.join(", ")
                                    )),
                                    folder_id,
                                    manifest: Some(manifest),
                                    bundled,
                                    pending_permissions: extras,
                                }
                            }
                        }
                    }
                }
                Err(error) => RegistryEntry {
                    folder_id,
                    manifest: None,
                    error: Some(error),
                    bundled,
                    pending_permissions: Vec::new(),
                },
            },
        };
        entries.push(entry);
    }
    entries.sort_by(|a, b| a.folder_id.cmp(&b.folder_id));
    entries
}

fn icon_data_url(root: &Path, folder_id: &str, icon: Option<&str>) -> Option<String> {
    let name = icon?;
    if !valid_icon_name(name) {
        return None;
    }
    let path = root.join(folder_id).join(name);
    let meta = fs::metadata(&path).ok()?;
    if !meta.is_file() || meta.len() as usize > MAX_ICON_BYTES {
        return None;
    }
    let bytes = fs::read(&path).ok()?;
    let mime = match name.rsplit_once('.').map(|(_, ext)| ext.to_ascii_lowercase()) {
        Some(ext) if ext == "svg" => "image/svg+xml",
        Some(ext) if ext == "png" => "image/png",
        Some(ext) if ext == "jpg" || ext == "jpeg" => "image/jpeg",
        Some(ext) if ext == "webp" => "image/webp",
        Some(ext) if ext == "ico" => "image/x-icon",
        _ => return None,
    };
    Some(format!("data:{mime};base64,{}", STANDARD.encode(bytes)))
}

impl ExtensionsState {
    /// Prepare the extensions folder, seed bundled extensions once and load
    /// the registry. Invalid manifests are isolated as entries with an error.
    pub fn init(data_dir: &Path, db: &Database) -> std::sync::Arc<Self> {
        let root = data_dir.join("extensions");
        let _ = fs::create_dir_all(&root);
        seed_bundled(&root);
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
        let entries = scan_root(&self.root, db);
        {
            let mut guard = self.entries.lock().unwrap_or_else(|e| e.into_inner());
            *guard = entries;
        }
        self.list(db)
    }

    fn entry_to_info(&self, entry: &RegistryEntry, disabled: &HashSet<String>) -> ExtensionInfo {
        match &entry.manifest {
            Some(manifest) => {
                let pending = !entry.pending_permissions.is_empty();
                let is_disabled = disabled.contains(&manifest.id);
                let status = if pending {
                    "permissions"
                } else if is_disabled {
                    "disabled"
                } else {
                    "enabled"
                };
                ExtensionInfo {
                    id: manifest.id.clone(),
                    name: manifest.name.clone(),
                    version: manifest.version.clone(),
                    description: manifest.description.clone(),
                    author: manifest.author.clone(),
                    manifest_version: manifest.manifest_version,
                    icon: icon_data_url(&self.root, &entry.folder_id, manifest.icon.as_deref()),
                    enabled: !pending && !is_disabled,
                    valid: true,
                    status: status.into(),
                    error: entry.error.clone(),
                    pending_permissions: entry.pending_permissions.clone(),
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
                            accepts_query: c.accepts_query,
                        })
                        .collect(),
                    actions: manifest
                        .actions
                        .iter()
                        .map(|a| ExtensionActionInfo {
                            id: a.id.clone(),
                            action_type: a.action.action_type.clone(),
                            url: if a.action.url.is_empty() {
                                None
                            } else {
                                Some(a.action.url.clone())
                            },
                            handler: a.action.handler.clone(),
                        })
                        .collect(),
                    has_configuration: manifest.configuration.is_some(),
                    bundled: entry.bundled,
                }
            }
            None => ExtensionInfo {
                id: entry.folder_id.clone(),
                name: entry.folder_id.clone(),
                version: String::new(),
                description: String::new(),
                author: String::new(),
                manifest_version: 0,
                icon: None,
                enabled: false,
                valid: false,
                status: "invalid".into(),
                error: entry.error.clone(),
                pending_permissions: Vec::new(),
                permissions: Vec::new(),
                providers: Vec::new(),
                commands: Vec::new(),
                actions: Vec::new(),
                has_configuration: false,
                bundled: entry.bundled,
            },
        }
    }

    pub fn list(&self, db: &Database) -> Vec<ExtensionInfo> {
        let disabled: HashSet<String> = disabled_ids(db).into_iter().collect();
        let guard = self.entries.lock().unwrap_or_else(|e| e.into_inner());
        guard
            .iter()
            .map(|entry| self.entry_to_info(entry, &disabled))
            .collect()
    }

    pub fn info(&self, db: &Database, id: &str) -> Option<ExtensionInfo> {
        self.list(db).into_iter().find(|entry| entry.id == id)
    }

    pub fn set_enabled(
        &self,
        db: &Database,
        id: &str,
        enabled: bool,
    ) -> Result<Vec<ExtensionInfo>, String> {
        {
            let guard = self.entries.lock().unwrap_or_else(|e| e.into_inner());
            let entry = guard.iter().find(|entry| {
                entry.manifest.as_ref().map(|m| m.id.as_str()) == Some(id)
                    || entry.folder_id == id
            });
            let Some(entry) = entry else {
                return Err("This extension is not installed.".into());
            };
            if entry.manifest.is_none() {
                return Err("This extension has an invalid manifest.".into());
            }
            if !entry.pending_permissions.is_empty() {
                return Err("Approve the new permissions before enabling this extension.".into());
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

    /// Snapshot of enabled, valid manifests without pending permission review.
    fn enabled_manifests(&self, db: &Database) -> Vec<ExtensionManifest> {
        let disabled: HashSet<String> = disabled_ids(db).into_iter().collect();
        let guard = self.entries.lock().unwrap_or_else(|e| e.into_inner());
        guard
            .iter()
            .filter_map(|entry| {
                if !entry.pending_permissions.is_empty() || entry.error.is_some() {
                    return None;
                }
                let manifest = entry.manifest.as_ref()?;
                if disabled.contains(&manifest.id) {
                    None
                } else {
                    Some(manifest.clone())
                }
            })
            .collect()
    }

    fn manifest_by_id(&self, db: &Database, id: &str) -> Option<ExtensionManifest> {
        self.enabled_manifests(db)
            .into_iter()
            .find(|manifest| manifest.id == id)
    }
}

// -------------------------------------------------------------- config ------

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ConfigOptionView {
    pub value: String,
    pub label: LocalizedText,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ConfigFieldView {
    pub key: String,
    #[serde(rename = "type")]
    pub field_type: String,
    pub label: LocalizedText,
    pub description: LocalizedText,
    pub required: bool,
    pub options: Vec<ConfigOptionView>,
    pub value: Option<Value>,
    pub has_value: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ExtensionConfigView {
    pub extension_id: String,
    pub fields: Vec<ConfigFieldView>,
}

#[derive(Debug, Clone, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct ConfigUpdate {
    #[serde(default)]
    pub values: serde_json::Map<String, Value>,
    #[serde(default)]
    pub secrets: HashMap<String, String>,
    #[serde(default)]
    pub clear_secrets: Vec<String>,
}

fn stored_config(db: &Database, id: &str) -> serde_json::Map<String, Value> {
    let conn = db.reader();
    settings::get(&conn, &config_key(id))
        .and_then(|raw| serde_json::from_str::<serde_json::Map<String, Value>>(&raw).ok())
        .unwrap_or_default()
}

fn build_config_view(db: &Database, manifest: &ExtensionManifest) -> ExtensionConfigView {
    let stored = stored_config(db, &manifest.id);
    let conn = db.reader();
    let fields = manifest
        .configuration
        .as_ref()
        .map(|config| {
            config
                .fields
                .iter()
                .map(|field| {
                    if field.field_type == "secret" {
                        ConfigFieldView {
                            key: field.key.clone(),
                            field_type: field.field_type.clone(),
                            label: field.label.clone(),
                            description: field.description.clone(),
                            required: field.required,
                            options: Vec::new(),
                            value: None,
                            has_value: settings::get(&conn, &secret_key(&manifest.id, &field.key))
                                .is_some(),
                        }
                    } else {
                        ConfigFieldView {
                            key: field.key.clone(),
                            field_type: field.field_type.clone(),
                            label: field.label.clone(),
                            description: field.description.clone(),
                            required: field.required,
                            options: field
                                .options
                                .iter()
                                .map(|option| ConfigOptionView {
                                    value: option.value.clone(),
                                    label: option.label.clone(),
                                })
                                .collect(),
                            value: stored
                                .get(&field.key)
                                .cloned()
                                .or_else(|| field.default.clone()),
                            has_value: false,
                        }
                    }
                })
                .collect()
        })
        .unwrap_or_default();
    ExtensionConfigView {
        extension_id: manifest.id.clone(),
        fields,
    }
}

pub fn get_config(db: &Database, state: &ExtensionsState, id: &str) -> Result<ExtensionConfigView, String> {
    let guard = state.entries.lock().unwrap_or_else(|e| e.into_inner());
    let entry = guard
        .iter()
        .find(|entry| entry.manifest.as_ref().map(|m| m.id.as_str()) == Some(id))
        .ok_or_else(|| "This extension is not installed.".to_string())?;
    if !entry.pending_permissions.is_empty() {
        return Err("Approve the new permissions before configuring this extension.".into());
    }
    let manifest = entry
        .manifest
        .clone()
        .ok_or_else(|| "This extension has an invalid manifest.".to_string())?;
    drop(guard);
    Ok(build_config_view(db, &manifest))
}

pub fn update_config(
    db: &Database,
    state: &ExtensionsState,
    id: &str,
    update: ConfigUpdate,
) -> Result<ExtensionConfigView, String> {
    let manifest = {
        let guard = state.entries.lock().unwrap_or_else(|e| e.into_inner());
        let entry = guard
            .iter()
            .find(|entry| entry.manifest.as_ref().map(|m| m.id.as_str()) == Some(id))
            .ok_or_else(|| "This extension is not installed.".to_string())?;
        if !entry.pending_permissions.is_empty() {
            return Err("Approve the new permissions before configuring this extension.".into());
        }
        entry
            .manifest
            .clone()
            .ok_or_else(|| "This extension has an invalid manifest.".to_string())?
    };
    let Some(config) = &manifest.configuration else {
        return Err("This extension has no settings.".into());
    };
    let mut known: HashMap<&str, &ConfigField> = HashMap::new();
    for field in &config.fields {
        known.insert(field.key.as_str(), field);
    }
    let mut stored = stored_config(db, id);
    for (key, value) in &update.values {
        let field = known
            .get(key.as_str())
            .ok_or_else(|| format!("Unknown setting “{key}”."))?;
        match field.field_type.as_str() {
            "string" => {
                let Some(text) = value.as_str() else {
                    return Err(format!("Setting “{key}” must be text."));
                };
                if text.chars().count() > 2000 {
                    return Err(format!("Setting “{key}” is too long (max 2000 characters)."));
                }
                stored.insert(key.clone(), Value::String(text.to_string()));
            }
            "boolean" => {
                if !value.is_boolean() {
                    return Err(format!("Setting “{key}” must be true or false."));
                }
                stored.insert(key.clone(), value.clone());
            }
            "select" => {
                let Some(text) = value.as_str() else {
                    return Err(format!("Setting “{key}” must be one of the listed options."));
                };
                if !field.options.iter().any(|option| option.value == text) {
                    return Err(format!("Setting “{key}” is not one of the listed options."));
                }
                stored.insert(key.clone(), Value::String(text.to_string()));
            }
            "secret" => {
                return Err(format!(
                    "Setting “{key}” is a secret and must be sent in the secrets map."
                ));
            }
            _ => {}
        }
    }
    for key in update.secrets.keys() {
        let Some(field) = known.get(key.as_str()) else {
            return Err(format!("Unknown secret setting “{key}”."));
        };
        if field.field_type != "secret" {
            return Err(format!("Setting “{key}” is not a secret field."));
        }
    }
    for key in &update.clear_secrets {
        let Some(field) = known.get(key.as_str()) else {
            return Err(format!("Unknown secret setting “{key}”."));
        };
        if field.field_type != "secret" {
            return Err(format!("Setting “{key}” is not a secret field."));
        }
    }
    {
        let conn = db.writer();
        let json = serde_json::to_string(&stored).map_err(|e| e.to_string())?;
        settings::set(&conn, &config_key(id), &json)?;
        for key in &update.clear_secrets {
            settings::delete(&conn, &secret_key(id, key))?;
        }
        for (key, value) in &update.secrets {
            let trimmed = value.trim();
            if trimmed.is_empty() {
                continue;
            }
            if trimmed.chars().count() > 2000 {
                return Err(format!("Secret “{key}” is too long (max 2000 characters)."));
            }
            let protected = crate::system::secret::protect(trimmed)?;
            settings::set(&conn, &secret_key(id, key), &protected)?;
        }
    }
    Ok(build_config_view(db, &manifest))
}

/// Read a configured value for an internal handler. Secrets are decrypted
/// inside the backend and are never returned to the interface.
pub(crate) fn config_string(
    db: &Database,
    state: &ExtensionsState,
    id: &str,
    key: &str,
) -> Option<String> {
    let manifest = {
        let guard = state.entries.lock().unwrap_or_else(|e| e.into_inner());
        guard
            .iter()
            .find(|entry| entry.manifest.as_ref().map(|m| m.id.as_str()) == Some(id))
            .and_then(|entry| entry.manifest.clone())?
    };
    let field = manifest
        .configuration
        .as_ref()?
        .fields
        .iter()
        .find(|field| field.key == key)?;
    if field.field_type == "secret" {
        let conn = db.reader();
        let protected = settings::get(&conn, &secret_key(id, key))?;
        return crate::system::secret::unprotect(&protected).ok();
    }
    let stored = stored_config(db, id);
    if let Some(Value::String(text)) = stored.get(key) {
        return Some(text.clone());
    }
    match field.default.as_ref()? {
        Value::String(text) => Some(text.clone()),
        other => Some(other.to_string()),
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
        collapsed
            .chars()
            .take(max_chars.saturating_sub(1))
            .collect::<String>()
            + "…"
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

/// Like `trigger_matches`, but keeps the original case and spacing of the
/// text after the trigger (needed for Base64, JSON and translation input).
fn trigger_remainder_original(query: &str, trigger: &str) -> Option<String> {
    let wanted: Vec<String> = trigger
        .split_whitespace()
        .map(|word| word.to_lowercase())
        .collect();
    if wanted.is_empty() {
        return None;
    }
    let mut rest = query.trim_start();
    for word in &wanted {
        let current = rest.trim_start();
        let end = current
            .find(char::is_whitespace)
            .unwrap_or(current.len());
        if current[..end].to_lowercase() != *word {
            return None;
        }
        rest = &current[end..];
    }
    Some(rest.trim().to_string())
}

/// Run all enabled search providers whose trigger matches the query.
/// Failures are isolated per provider and never abort other results.
pub fn search(db: &Database, state: &ExtensionsState, query: &str, _lang: &str) -> Vec<WebResult> {
    let normalized = normalize_trigger(query);
    if normalized.is_empty() || crate::websearch::looks_sensitive(query) {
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
                if link_host != host && !manifest.permissions.contains(&format!("links:{link_host}"))
                {
                    continue;
                }
                let Some(title) = json_path(item, &provider.title_path).and_then(scalar_string)
                else {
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

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ExtensionCommandOutcome {
    pub ok: bool,
    pub message: String,
    pub copy_value: Option<String>,
    pub close: bool,
}

fn command_badge(lang: &str) -> String {
    match lang {
        "it" => "Comando estensione".into(),
        "de" => "Erweiterungsbefehl".into(),
        _ => "Extension command".into(),
    }
}

/// Extension commands whose trigger matches the query. Link commands match
/// only the exact trigger; handler commands can accept trailing text.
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
            let Some(rest) = trigger_matches(&normalized, &command.trigger) else {
                continue;
            };
            if !command.accepts_query && !rest.is_empty() {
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

fn localized_error(lang: &str, en: &str, it: &str, de: &str) -> String {
    match lang {
        "it" => it.to_string(),
        "de" => de.to_string(),
        _ => en.to_string(),
    }
}

/// Run an extension command by its qualified id (`ext:<extension>:<command>`).
pub fn execute_command(
    db: &Database,
    state: &ExtensionsState,
    qualified_id: &str,
    lang: &str,
    query: Option<&str>,
) -> Result<ExtensionCommandOutcome, String> {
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
            localized_error(
                lang,
                "The extension is not installed or is disabled.",
                "L'estensione non è installata o è disattivata.",
                "Die Erweiterung ist nicht installiert oder deaktiviert.",
            )
        })?;
    let command = manifest
        .commands
        .iter()
        .find(|command| command.id == command_id)
        .ok_or_else(|| "The extension command is not available.".to_string())?;
    let action = manifest
        .effective_action(command)
        .cloned()
        .ok_or_else(|| "The extension command action is not valid.".to_string())?;
    match action.action_type.as_str() {
        "openUrl" => {
            let url = action.url.as_str();
            let host = https_host(url)
                .ok_or_else(|| "The extension link is not valid.".to_string())?;
            if !link_allowed(&manifest, url, &host) {
                return Err("The extension link is not allowed by its permissions.".into());
            }
            crate::system::shell_open(url)?;
            let title = command.title.resolve(lang);
            let message = match lang {
                "it" => format!("Apertura di {title}…"),
                "de" => format!("{title} wird geöffnet…"),
                _ => format!("Opening {title}…"),
            };
            Ok(ExtensionCommandOutcome {
                ok: true,
                message,
                copy_value: None,
                close: true,
            })
        }
        "handler" => {
            let rest = if command.accepts_query {
                query
                    .and_then(|text| trigger_remainder_original(text, &command.trigger))
                    .unwrap_or_default()
            } else {
                String::new()
            };
            let value = builtin::execute(db, state, &manifest, &action, &rest, lang)?;
            Ok(ExtensionCommandOutcome {
                ok: true,
                message: localized_error(
                    lang,
                    "Result ready.",
                    "Risultato pronto.",
                    "Ergebnis bereit.",
                ),
                copy_value: Some(value),
                close: true,
            })
        }
        _ => Err("The extension command action is not supported.".into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bundled() -> ExtensionManifest {
        parse_and_validate(BUNDLED[0].manifest, "0.1.0").expect("bundled manifest is valid")
    }

    #[test]
    fn bundled_manifests_are_valid_and_versioned() {
        for entry in BUNDLED {
            let manifest = parse_and_validate(entry.manifest, "0.1.0")
                .unwrap_or_else(|error| panic!("{}: {error}", entry.id));
            assert_eq!(manifest.id, entry.id);
            assert_eq!(manifest.manifest_version, MANIFEST_VERSION);
            assert_eq!(manifest.lumen.api_version, API_VERSION);
            assert!(manifest.icon.is_some());
        }
        let github = bundled();
        assert_eq!(github.search_providers.len(), 3);
        assert!(!github.commands.is_empty());
        assert!(github.permissions.iter().any(|p| p == "network:api.github.com"));
        assert!(github.permissions.iter().any(|p| p == "links:github.com"));
        let json = serde_json::to_string(&github).unwrap();
        assert!(json.contains("search:provide"));
    }

    #[test]
    fn manifest_v1_remains_compatible() {
        let v1 = r#"{
          "manifestVersion": 1,
          "id": "legacy-example",
          "name": "Legacy Example",
          "version": "1.0.0",
          "description": "v1 manifest",
          "author": "Tester",
          "lumen": { "minVersion": "0.1.0", "apiVersion": 1 },
          "permissions": ["commands", "links:example.com"],
          "commands": [{
            "id": "open",
            "trigger": "legacy open",
            "title": { "en": "Open legacy" },
            "action": { "type": "openUrl", "url": "https://example.com/" }
          }]
        }"#;
        let manifest = parse_and_validate(v1, "0.1.0").unwrap();
        assert_eq!(manifest.manifest_version, 1);
        assert_eq!(manifest.commands.len(), 1);
    }

    #[test]
    fn accepts_new_permissions_and_rejects_unknown_ones() {
        for raw in [
            "clipboard:read",
            "clipboard:write",
            "files:read",
            "network:api.example.com",
            "links:example.com",
        ] {
            assert!(parse_permission(raw).is_ok(), "{raw}");
        }
        let mut manifest = bundled();
        manifest.permissions.push("filesystem:all".into());
        assert!(validate_manifest(&manifest, "0.1.0").is_err());
        assert!(parse_permission("files:*").is_err());
        assert!(parse_permission("network:http://example.com").is_err());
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
        manifest.commands[0].action_id = Some("missing".into());
        manifest.commands[0].action = None;
        assert!(validate_manifest(&manifest, "0.1.0").is_err());

        let mut manifest = bundled();
        manifest.actions[0].action.action_type = "shell".into();
        assert!(validate_manifest(&manifest, "0.1.0").is_err());

        let mut manifest = bundled();
        manifest.icon = Some("../evil.svg".into());
        assert!(validate_manifest(&manifest, "0.1.0").is_err());
        manifest.icon = Some("icon.exe".into());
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
        manifest.commands[0].trigger = "gh@trending".into();
        assert!(validate_manifest(&manifest, "0.1.0").is_err());

        let mut manifest = bundled();
        manifest.commands.push(manifest.commands[0].clone());
        manifest.commands[1].id = "trending-two".into();
        assert!(validate_manifest(&manifest, "0.1.0").is_err());
    }

    #[test]
    fn validates_handlers_permissions_and_configuration() {
        let tools = parse_and_validate(BUNDLED[1].manifest, "0.1.0").unwrap();
        assert!(tools.commands.iter().any(|c| c.id == "uuid"));

        let mut manifest = tools.clone();
        manifest.permissions.retain(|p| p != "clipboard:write");
        let error = validate_manifest(&manifest, "0.1.0").unwrap_err();
        assert!(error.contains("clipboard:write"), "{error}");

        let mut manifest = tools.clone();
        manifest.commands[0].action = Some(CommandAction {
            action_type: "handler".into(),
            url: String::new(),
            handler: Some("shell.exec".into()),
        });
        assert!(validate_manifest(&manifest, "0.1.0").is_err());

        let translator = parse_and_validate(BUNDLED[2].manifest, "0.1.0").unwrap();
        let config = translator.configuration.as_ref().unwrap();
        assert!(config.fields.iter().any(|f| f.field_type == "secret"));

        let mut bad = translator.clone();
        bad.configuration.as_mut().unwrap().fields[2].default = Some(Value::String("x".into()));
        assert!(validate_manifest(&bad, "0.1.0").is_err());

        let mut bad = translator;
        bad.permissions.retain(|p| p != "network:api.mymemory.translated.net");
        assert!(validate_manifest(&bad, "0.1.0").is_err());

        let mut bad = tools;
        bad.configuration = Some(ConfigSchema {
            fields: vec![
                ConfigField {
                    key: "a".into(),
                    field_type: "select".into(),
                    label: LocalizedText {
                        en: "A".into(),
                        it: None,
                        de: None,
                    },
                    description: LocalizedText::default(),
                    default: Some(Value::String("missing".into())),
                    options: vec![ConfigOption {
                        value: "x".into(),
                        label: LocalizedText {
                            en: "X".into(),
                            it: None,
                            de: None,
                        },
                    }],
                    required: false,
                },
            ],
        });
        assert!(validate_manifest(&bad, "0.1.0").is_err());
    }

    #[test]
    fn extracts_json_paths_and_matches_triggers() {
        let sample: Value = serde_json::json!({
            "items": [{"full_name": "tauri-apps/tauri", "html_url": "https://github.com/tauri-apps/tauri", "stargazers_count": 12345}]
        });
        let items = json_path(&sample, "items").unwrap().as_array().unwrap();
        assert_eq!(
            json_path(&items[0], "full_name")
                .and_then(scalar_string)
                .as_deref(),
            Some("tauri-apps/tauri")
        );
        assert_eq!(
            json_path(&sample, "items.0.stargazers_count")
                .and_then(scalar_string)
                .as_deref(),
            Some("12345")
        );
        assert!(json_path(&sample, "missing").is_none());
        assert!(json_path(&sample, "items.9.full_name").is_none());

        assert_eq!(trigger_matches("gh tauri", "gh").as_deref(), Some("tauri"));
        assert_eq!(
            trigger_matches("GH   Tauri  App", "gh").as_deref(),
            Some("tauri app")
        );
        assert_eq!(trigger_matches("gh", "gh").as_deref(), Some(""));
        assert!(trigger_matches("github tauri", "gh").is_none());
        assert!(trigger_matches("ghost tauri", "gh").is_none());
        assert_eq!(
            trigger_matches("übersetzen Hallo Welt", "übersetzen").as_deref(),
            Some("hallo welt")
        );
        assert_eq!(
            trigger_remainder_original("Base64 Decode aGVsbG8=", "base64 decode").as_deref(),
            Some("aGVsbG8=")
        );
        assert_eq!(
            trigger_remainder_original("translate  Hello   World", "translate").as_deref(),
            Some("Hello   World")
        );
        assert_eq!(trigger_remainder_original("uuid", "uuid").as_deref(), Some(""));
        assert!(trigger_remainder_original("uuidx foo", "uuid").is_none());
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
        assert_eq!(
            https_host("https://api.github.com/search?q=x").as_deref(),
            Some("api.github.com")
        );
        assert!(https_host("http://api.github.com/search").is_none());
        assert!(https_host("https://api.github.com@evil.example/").is_none());
        assert!(https_host("https://evil.example/api.github.com").is_some());
        assert!(!valid_hostname("localhost"));
        assert!(!valid_hostname("127.0.0.1"));
        assert!(!valid_hostname("api.github.com:443"));
    }
}
