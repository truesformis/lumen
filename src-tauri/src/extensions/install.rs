//! Safe local extension installation (folder or ZIP) and removal.
//!
//! Archives are validated before anything is written: path traversal is
//! rejected, only data files (JSON, images, text) are allowed, no executable
//! or script can be installed, and replacing an existing extension or
//! granting new permissions always requires explicit confirmation.

use std::collections::HashSet;
use std::fs::{self, File};
use std::io::{Read, Write};
use std::path::{Component, Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::Serialize;
use serde_json::Value;

use super::{
    approved_key, config_key, disabled_ids, parse_and_validate, save_disabled, secret_key,
    ConfigUpdate, ExtensionInfo, ExtensionsState, LocalizedText, MAX_MANIFEST_BYTES,
};
use crate::database::{settings, Database};

const ALLOWED_EXTENSIONS: &[&str] = &[
    "json", "png", "svg", "jpg", "jpeg", "webp", "ico", "md", "txt",
];
const MAX_INSTALL_FILES: usize = 60;
const MAX_INSTALL_FILE_BYTES: u64 = 5 * 1024 * 1024;
const MAX_INSTALL_TOTAL_BYTES: u64 = 8 * 1024 * 1024;
const MAX_ZIP_ENTRIES: usize = 120;
const MAX_INSTALL_DEPTH: usize = 4;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ExtensionInstallOutcome {
    pub needs_confirmation: bool,
    pub reason: Option<String>,
    pub new_permissions: Vec<String>,
    pub replacing: bool,
    pub installed: bool,
    pub extension: Option<ExtensionInfo>,
    pub message: Option<String>,
}

fn nonce() -> u128 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_nanos())
        .unwrap_or(0)
        ^ ((std::process::id() as u128) << 32)
}

fn extension_allowed(path: &Path) -> bool {
    let Some(ext) = path.extension().and_then(|value| value.to_str()) else {
        return false;
    };
    ALLOWED_EXTENSIONS.contains(&ext.to_ascii_lowercase().as_str())
}

fn source_file_allowed(relative: &Path) -> bool {
    relative
        .components()
        .all(|component| matches!(component, Component::Normal(_)))
}

fn collect_source_files(
    root: &Path,
    dir: &Path,
    depth: usize,
    out: &mut Vec<(PathBuf, PathBuf)>,
    total: &mut u64,
) -> Result<(), String> {
    if depth > MAX_INSTALL_DEPTH {
        return Err("The extension folder is nested too deeply.".into());
    }
    let read_dir = fs::read_dir(dir)
        .map_err(|error| format!("Could not read the extension folder: {error}"))?;
    for item in read_dir.flatten() {
        let path = item.path();
        let name = item.file_name().to_string_lossy().to_string();
        let meta = fs::symlink_metadata(&path)
            .map_err(|error| format!("Could not inspect “{name}”: {error}"))?;
        if meta.file_type().is_symlink() {
            return Err(format!("The extension contains a symbolic link “{name}”, which is not allowed."));
        }
        if meta.is_dir() {
            if name.starts_with('.') || name.eq_ignore_ascii_case("node_modules") {
                continue;
            }
            let next_depth = depth + 1;
            if next_depth > MAX_INSTALL_DEPTH {
                return Err("The extension folder is nested too deeply.".into());
            }
            collect_source_files(root, &path, next_depth, out, total)?;
            continue;
        }
        if !meta.is_file() {
            return Err(format!("The extension contains an unsupported file “{name}”."));
        }
        let relative = path
            .strip_prefix(root)
            .map_err(|_| "Invalid extension path.".to_string())?
            .to_path_buf();
        if !source_file_allowed(&relative) {
            return Err(format!("The extension contains an unsafe path “{}”.", relative.display()));
        }
        if relative
            .components()
            .any(|component| match component {
                Component::Normal(part) => part.to_string_lossy().starts_with('.'),
                _ => true,
            })
        {
            continue;
        }
        if !extension_allowed(&relative) {
            return Err(format!(
                "The extension contains “{}”, which is not an allowed extension file. Only JSON, images and text documentation are allowed (no scripts or executables).",
                relative.display()
            ));
        }
        if meta.len() > MAX_INSTALL_FILE_BYTES {
            return Err(format!("File “{}” is too large (max 5 MB).", relative.display()));
        }
        *total += meta.len();
        if *total > MAX_INSTALL_TOTAL_BYTES {
            return Err("The extension is too large (max 8 MB in total).".into());
        }
        out.push((relative, path));
        if out.len() > MAX_INSTALL_FILES {
            return Err(format!("The extension has too many files (max {MAX_INSTALL_FILES})."));
        }
    }
    Ok(())
}

fn previous_permissions(db: &Database, id: &str, folder: &Path) -> Option<Vec<String>> {
    if let Ok(text) = fs::read_to_string(folder.join("manifest.json")) {
        if let Ok(manifest) = parse_and_validate(&text, env!("CARGO_PKG_VERSION")) {
            if manifest.id == id {
                return Some(manifest.permissions);
            }
        }
    }
    let conn = db.reader();
    settings::get(&conn, &approved_key(id))
        .and_then(|raw| serde_json::from_str::<Vec<String>>(&raw).ok())
}

fn remove_extension_settings(db: &Database, id: &str, secret_fields: &[String]) {
    let conn = db.writer();
    let _ = settings::delete(&conn, &approved_key(id));
    let _ = settings::delete(&conn, &config_key(id));
    for field in secret_fields {
        let _ = settings::delete(&conn, &secret_key(id, field));
    }
    drop(conn);
    let mut disabled = disabled_ids(db);
    let before = disabled.len();
    disabled.retain(|existing| existing != id);
    if disabled.len() != before {
        let _ = save_disabled(db, &disabled);
    }
}

impl ExtensionsState {
    /// Install or update from a validated local folder.
    pub fn install_from_folder(
        &self,
        db: &Database,
        source: &Path,
        confirm_replace: bool,
        accept_new_permissions: bool,
    ) -> Result<ExtensionInstallOutcome, String> {
        let source = source
            .canonicalize()
            .map_err(|error| format!("Could not open the extension source: {error}"))?;
        if !source.is_dir() {
            return Err("The extension source must be a folder.".into());
        }
        let manifest_path = source.join("manifest.json");
        if !manifest_path.is_file() {
            return Err("The source folder has no manifest.json at its root.".into());
        }
        let meta = fs::metadata(&manifest_path)
            .map_err(|error| format!("Could not read manifest.json: {error}"))?;
        if meta.len() as usize > MAX_MANIFEST_BYTES {
            return Err("The manifest is too large (max 256 KB).".into());
        }
        let text = fs::read_to_string(&manifest_path)
            .map_err(|error| format!("Could not read manifest.json: {error}"))?;
        let manifest = parse_and_validate(&text, env!("CARGO_PKG_VERSION"))?;

        let mut files = Vec::new();
        let mut total = 0u64;
        collect_source_files(&source, &source, 0, &mut files, &mut total)?;

        let root = self.root.clone();
        fs::create_dir_all(&root)
            .map_err(|error| format!("Could not create the extensions folder: {error}"))?;
        let target = root.join(&manifest.id);
        if target.parent() != Some(root.as_path()) {
            return Err("Invalid extension id for installation.".into());
        }
        let replacing = target.exists();
        let previous = previous_permissions(db, &manifest.id, &target);
        let extras: Vec<String> = if replacing {
            let baseline = previous.unwrap_or_default();
            manifest
                .permissions
                .iter()
                .filter(|permission| !baseline.contains(permission))
                .cloned()
                .collect()
        } else {
            match previous {
                Some(baseline) => manifest
                    .permissions
                    .iter()
                    .filter(|permission| !baseline.contains(permission))
                    .cloned()
                    .collect(),
                None => Vec::new(),
            }
        };

        let needs_replace = replacing && !confirm_replace;
        let needs_permissions = !extras.is_empty() && !accept_new_permissions;
        if needs_replace || needs_permissions {
            let reason = if needs_replace && !extras.is_empty() {
                "replaceAndNewPermissions"
            } else if needs_replace {
                "replace"
            } else {
                "newPermissions"
            };
            return Ok(ExtensionInstallOutcome {
                needs_confirmation: true,
                reason: Some(reason.into()),
                new_permissions: extras,
                replacing,
                installed: false,
                extension: None,
                message: None,
            });
        }

        let temp = root.join(format!(".tmp-{}-{}", manifest.id, nonce()));
        let copy_result = (|| -> Result<(), String> {
            fs::create_dir_all(&temp)
                .map_err(|error| format!("Could not prepare the extension folder: {error}"))?;
            for (relative, absolute) in &files {
                let destination = temp.join(relative);
                if let Some(parent) = destination.parent() {
                    fs::create_dir_all(parent)
                        .map_err(|error| format!("Could not create folder: {error}"))?;
                }
                let bytes = fs::read(absolute)
                    .map_err(|error| format!("Could not read “{}”: {error}", relative.display()))?;
                fs::write(&destination, bytes)
                    .map_err(|error| format!("Could not write “{}”: {error}", relative.display()))?;
            }
            if target.exists() {
                fs::remove_dir_all(&target)
                    .map_err(|error| format!("Could not replace the existing extension: {error}"))?;
            }
            fs::rename(&temp, &target)
                .map_err(|error| format!("Could not install the extension: {error}"))?;
            Ok(())
        })();
        if let Err(error) = copy_result {
            let _ = fs::remove_dir_all(&temp);
            return Err(error);
        }

        {
            let conn = db.writer();
            let json = serde_json::to_string(&manifest.permissions).map_err(|e| e.to_string())?;
            settings::set(&conn, &approved_key(&manifest.id), &json)?;
        }
        let list = self.reload(db);
        let extension = list.into_iter().find(|entry| entry.id == manifest.id);
        Ok(ExtensionInstallOutcome {
            needs_confirmation: false,
            reason: None,
            new_permissions: Vec::new(),
            replacing,
            installed: true,
            extension,
            message: None,
        })
    }

    /// Install or update from a local ZIP archive.
    pub fn install_from_zip(
        &self,
        db: &Database,
        zip_path: &Path,
        confirm_replace: bool,
        accept_new_permissions: bool,
    ) -> Result<ExtensionInstallOutcome, String> {
        let file = File::open(zip_path)
            .map_err(|error| format!("Could not open the ZIP archive: {error}"))?;
        let mut archive = zip::ZipArchive::new(std::io::BufReader::new(file))
            .map_err(|error| format!("The file is not a valid ZIP archive: {error}"))?;
        if archive.len() > MAX_ZIP_ENTRIES {
            return Err(format!(
                "The ZIP archive has too many entries (max {MAX_ZIP_ENTRIES})."
            ));
        }
        let temp = std::env::temp_dir().join(format!("lumen-ext-zip-{}", nonce()));
        fs::create_dir_all(&temp)
            .map_err(|error| format!("Could not prepare ZIP extraction: {error}"))?;
        let result = (|| -> Result<ExtensionInstallOutcome, String> {
            let mut total = 0u64;
            for index in 0..archive.len() {
                let mut entry = archive
                    .by_index(index)
                    .map_err(|error| format!("Could not read ZIP entry: {error}"))?;
                let enclosed = entry
                    .enclosed_name()
                    .map(|path| path.to_path_buf())
                    .ok_or_else(|| {
                        "The ZIP archive contains an unsafe path (path traversal is blocked)."
                            .to_string()
                    })?;
                if enclosed
                    .components()
                    .any(|component| !matches!(component, Component::Normal(_) | Component::CurDir))
                {
                    return Err("The ZIP archive contains an unsafe path.".into());
                }
                if let Some(mode) = entry.unix_mode() {
                    if (mode & 0o170000) == 0o120000 {
                        return Err("The ZIP archive contains a symbolic link, which is not allowed.".into());
                    }
                }
                let is_dir = entry.is_dir();
                let destination = temp.join(&enclosed);
                if is_dir {
                    fs::create_dir_all(&destination)
                        .map_err(|error| format!("Could not create ZIP folder: {error}"))?;
                    continue;
                }
                if !extension_allowed(&enclosed) {
                    return Err(format!(
                        "The ZIP archive contains “{}”, which is not an allowed extension file. Only JSON, images and text documentation are allowed (no scripts or executables).",
                        enclosed.display()
                    ));
                }
                let declared = entry.size();
                if declared > MAX_INSTALL_FILE_BYTES {
                    return Err(format!("ZIP entry “{}” is too large (max 5 MB).", enclosed.display()));
                }
                if let Some(parent) = destination.parent() {
                    fs::create_dir_all(parent)
                        .map_err(|error| format!("Could not create ZIP folder: {error}"))?;
                }
                let mut bytes = Vec::new();
                let mut limited = (&mut entry).take(MAX_INSTALL_FILE_BYTES + 1);
                limited
                    .read_to_end(&mut bytes)
                    .map_err(|error| format!("Could not extract ZIP entry: {error}"))?;
                if bytes.len() as u64 > MAX_INSTALL_FILE_BYTES {
                    return Err(format!("ZIP entry “{}” is too large (max 5 MB).", enclosed.display()));
                }
                total += bytes.len() as u64;
                if total > MAX_INSTALL_TOTAL_BYTES {
                    return Err("The ZIP archive is too large when extracted (max 8 MB).".into());
                }
                let mut output = File::create(&destination)
                    .map_err(|error| format!("Could not write extracted file: {error}"))?;
                output
                    .write_all(&bytes)
                    .map_err(|error| format!("Could not write extracted file: {error}"))?;
            }
            let source = if temp.join("manifest.json").is_file() {
                temp.clone()
            } else {
                let mut directories: Vec<PathBuf> = fs::read_dir(&temp)
                    .map_err(|error| format!("Could not inspect ZIP contents: {error}"))?
                    .flatten()
                    .map(|item| item.path())
                    .filter(|path| path.is_dir())
                    .collect();
                if directories.len() == 1 && directories[0].join("manifest.json").is_file() {
                    directories.remove(0)
                } else {
                    return Err(
                        "The ZIP archive must contain manifest.json at its root or inside a single top-level folder."
                            .into(),
                    );
                }
            };
            self.install_from_folder(db, &source, confirm_replace, accept_new_permissions)
        })();
        let _ = fs::remove_dir_all(&temp);
        result
    }

    /// Remove an installed extension. Requires explicit UI confirmation.
    pub fn remove(
        &self,
        db: &Database,
        id: &str,
        confirmed: bool,
    ) -> Result<Vec<ExtensionInfo>, String> {
        if !confirmed {
            return Err("Removal requires explicit confirmation.".into());
        }
        if !super::valid_relative_id(id, 48) || id.len() < 2 {
            return Err("The extension id is not valid.".into());
        }
        let root = self.root.clone();
        let target = root.join(id);
        if target.parent() != Some(root.as_path()) || !target.is_dir() {
            return Err("This extension folder is not installed.".into());
        }
        let secret_fields: Vec<String> = {
            let guard = self.entries.lock().unwrap_or_else(|e| e.into_inner());
            guard
                .iter()
                .find(|entry| entry.folder_id == id || entry.manifest.as_ref().map(|m| m.id.as_str()) == Some(id))
                .and_then(|entry| entry.manifest.as_ref())
                .and_then(|manifest| manifest.configuration.as_ref())
                .map(|config| {
                    config
                        .fields
                        .iter()
                        .filter(|field| field.field_type == "secret")
                        .map(|field| field.key.clone())
                        .collect()
                })
                .unwrap_or_default()
        };
        let folder_name = target
            .file_name()
            .map(|name| name.to_string_lossy().to_string())
            .unwrap_or_else(|| id.to_string());
        fs::remove_dir_all(&target)
            .map_err(|error| format!("Could not remove the extension: {error}"))?;
        remove_extension_settings(db, &folder_name, &secret_fields);
        remove_extension_settings(db, id, &secret_fields);
        Ok(self.reload(db))
    }

    /// Accept the permissions of an updated extension explicitly.
    pub fn approve_permissions(
        &self,
        db: &Database,
        id: &str,
    ) -> Result<Vec<ExtensionInfo>, String> {
        let permissions = {
            let guard = self.entries.lock().unwrap_or_else(|e| e.into_inner());
            let entry = guard
                .iter()
                .find(|entry| entry.manifest.as_ref().map(|m| m.id.as_str()) == Some(id))
                .ok_or_else(|| "This extension is not installed.".to_string())?;
            entry
                .manifest
                .as_ref()
                .map(|manifest| manifest.permissions.clone())
                .ok_or_else(|| "This extension has an invalid manifest.".to_string())?
        };
        {
            let conn = db.writer();
            let json = serde_json::to_string(&permissions).map_err(|e| e.to_string())?;
            settings::set(&conn, &approved_key(id), &json)?;
        }
        Ok(self.reload(db))
    }
}

/// Keep helper types referenced so the config API stays in the parent module.
#[allow(dead_code)]
fn _type_anchors(_: Option<LocalizedText>, _: Option<ConfigUpdate>, _: Option<Value>) {}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::extensions::ExtensionsState;

    fn temp_root(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("lumen-ext-test-{tag}-{}", nonce()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn write_manifest(dir: &Path, permissions: &[&str]) {
        fs::create_dir_all(dir).unwrap();
        let perms: Vec<String> = permissions.iter().map(|p| format!("\"{p}\"")).collect();
        let manifest = format!(
            r#"{{
              "manifestVersion": 2,
              "id": "test-ext",
              "name": "Test Extension",
              "version": "1.0.0",
              "description": "Test",
              "author": "Tester",
              "icon": "icon.svg",
              "lumen": {{ "minVersion": "0.1.0", "apiVersion": 1 }},
              "permissions": [{}],
              "commands": [{{
                "id": "hello", "trigger": "test hello",
                "title": {{ "en": "Hello" }},
                "action": {{ "type": "openUrl", "url": "https://example.com/" }}
              }}]
            }}"#,
            perms.join(",")
        );
        fs::write(dir.join("manifest.json"), manifest).unwrap();
        fs::write(dir.join("icon.svg"), "<svg xmlns=\"http://www.w3.org/2000/svg\"/>").unwrap();
    }

    #[test]
    fn installs_confirms_replaces_and_removes() {
        let root = temp_root("install");
        let data = root.join("data");
        let db = Database::open(&root.join("lumen.db")).unwrap();
        let state = ExtensionsState::init(&data, &db);
        assert!(state.list(&db).iter().any(|e| e.id == "developer-tools"));
        assert!(state.list(&db).iter().any(|e| e.id == "translator"));

        let source = root.join("source");
        write_manifest(&source, &["commands", "links:example.com"]);
        let outcome = state
            .install_from_folder(&db, &source, false, false)
            .unwrap();
        assert!(outcome.installed && !outcome.needs_confirmation);
        let info = state.info(&db, "test-ext").unwrap();
        assert_eq!(info.status, "enabled");
        assert!(info.icon.is_some());

        // Replacing without confirmation is blocked.
        let outcome = state
            .install_from_folder(&db, &source, false, false)
            .unwrap();
        assert!(outcome.needs_confirmation);
        assert_eq!(outcome.reason.as_deref(), Some("replace"));
        assert!(!outcome.installed);

        // Confirm replacing.
        let outcome = state
            .install_from_folder(&db, &source, true, false)
            .unwrap();
        assert!(outcome.installed && outcome.replacing);

        // An update that adds network permission needs explicit approval.
        write_manifest(
            &source,
            &["commands", "links:example.com", "network:api.example.com"],
        );
        let outcome = state
            .install_from_folder(&db, &source, true, false)
            .unwrap();
        assert!(outcome.needs_confirmation);
        assert_eq!(outcome.reason.as_deref(), Some("newPermissions"));
        assert_eq!(outcome.new_permissions, vec!["network:api.example.com"]);
        let outcome = state
            .install_from_folder(&db, &source, true, true)
            .unwrap();
        assert!(outcome.installed);

        // Manual manifest edit adding a permission marks the extension pending.
        let installed_manifest = data.join("extensions").join("test-ext").join("manifest.json");
        let edited = fs::read_to_string(&installed_manifest)
            .unwrap()
            .replace(
                "\"permissions\": [\"commands\"",
                "\"permissions\": [\"clipboard:read\", \"commands\"",
            );
        fs::write(&installed_manifest, edited).unwrap();
        let list = state.reload(&db);
        let pending = list.iter().find(|e| e.id == "test-ext").unwrap();
        assert_eq!(pending.status, "permissions");
        assert!(!pending.enabled);
        assert_eq!(pending.pending_permissions, vec!["clipboard:read"]);
        assert!(state.set_enabled(&db, "test-ext", true).is_err());
        let after = state.approve_permissions(&db, "test-ext").unwrap();
        assert!(after.iter().find(|e| e.id == "test-ext").unwrap().enabled);

        // Removal requires confirmation.
        assert!(state.remove(&db, "test-ext", false).is_err());
        let after = state.remove(&db, "test-ext", true).unwrap();
        assert!(!after.iter().any(|e| e.id == "test-ext"));
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn rejects_executables_and_extracts_valid_zips_safely() {
        let root = temp_root("zip");
        let db = Database::open(&root.join("lumen.db")).unwrap();
        let state = ExtensionsState::init(&root.join("data"), &db);

        // Executable file in a folder is rejected.
        let bad_source = root.join("bad");
        write_manifest(&bad_source, &["commands", "links:example.com"]);
        fs::write(bad_source.join("payload.exe"), b"MZ").unwrap();
        let error = state
            .install_from_folder(&db, &bad_source, false, false)
            .unwrap_err();
        assert!(error.contains("not an allowed"), "{error}");

        // Path traversal inside a ZIP is rejected.
        let evil_zip = root.join("evil.zip");
        {
            let file = File::create(&evil_zip).unwrap();
            let mut writer = zip::ZipWriter::new(file);
            let options = zip::write::SimpleFileOptions::default();
            writer.start_file("../evil.txt", options).unwrap();
            writer.write_all(b"escape").unwrap();
            writer.finish().unwrap();
        }
        let error = state
            .install_from_zip(&db, &evil_zip, false, false)
            .unwrap_err();
        assert!(
            error.to_ascii_lowercase().contains("unsafe") || error.to_ascii_lowercase().contains("invalid"),
            "{error}"
        );
        assert!(!root.join("evil.txt").exists());

        // Valid ZIP with one top-level folder installs.
        let good_zip = root.join("good.zip");
        {
            let file = File::create(&good_zip).unwrap();
            let mut writer = zip::ZipWriter::new(file);
            let options = zip::write::SimpleFileOptions::default();
            writer.start_file("test-ext/manifest.json", options).unwrap();
            write_manifest_into(&mut writer);
            writer.start_file("test-ext/icon.svg", options).unwrap();
            writer.write_all(b"<svg xmlns=\"http://www.w3.org/2000/svg\"/>").unwrap();
            writer.finish().unwrap();
        }
        let outcome = state
            .install_from_zip(&db, &good_zip, false, false)
            .unwrap();
        assert!(outcome.installed, "{:?}", outcome.message);
        assert!(state.info(&db, "test-ext").is_some());
        let _ = fs::remove_dir_all(&root);
    }

    fn write_manifest_into(writer: &mut zip::ZipWriter<File>) {
        let manifest = r#"{
          "manifestVersion": 2,
          "id": "test-ext",
          "name": "Test Extension",
          "version": "1.0.0",
          "description": "Test",
          "author": "Tester",
          "icon": "icon.svg",
          "lumen": { "minVersion": "0.1.0", "apiVersion": 1 },
          "permissions": ["commands", "links:example.com"],
          "commands": [{
            "id": "hello", "trigger": "test hello",
            "title": { "en": "Hello" },
            "action": { "type": "openUrl", "url": "https://example.com/" }
          }]
        }"#;
        writer.write_all(manifest.as_bytes()).unwrap();
    }

    #[test]
    fn config_persists_values_and_hides_dpapi_secrets() {
        let root = temp_root("config");
        let db = Database::open(&root.join("lumen.db")).unwrap();
        let state = ExtensionsState::init(&root.join("data"), &db);
        let view = crate::extensions::get_config(&db, &state, "translator").unwrap();
        assert!(view.fields.iter().any(|f| f.key == "targetLanguage"));
        let mut update = ConfigUpdate::default();
        update
            .values
            .insert("targetLanguage".into(), Value::String("de".into()));
        let mut secrets = std::collections::HashMap::new();
        secrets.insert("email".into(), "user@example.com".into());
        update.secrets = secrets;
        let view = crate::extensions::update_config(&db, &state, "translator", update).unwrap();
        let email = view.fields.iter().find(|f| f.key == "email").unwrap();
        assert!(email.has_value);
        assert!(email.value.is_none());
        assert_eq!(
            crate::extensions::config_string(&db, &state, "translator", "targetLanguage").as_deref(),
            Some("de")
        );
        assert_eq!(
            crate::extensions::config_string(&db, &state, "translator", "email").as_deref(),
            Some("user@example.com")
        );

        let raw = {
            let conn = db.reader();
            settings::get(&conn, &secret_key("translator", "email")).unwrap()
        };
        assert!(raw.starts_with("dpapi:"));
        assert!(!raw.contains("user@example.com"));

        let mut clear = ConfigUpdate::default();
        clear.clear_secrets.push("email".into());
        let view = crate::extensions::update_config(&db, &state, "translator", clear).unwrap();
        assert!(!view.fields.iter().find(|f| f.key == "email").unwrap().has_value);

        let mut invalid = ConfigUpdate::default();
        invalid
            .values
            .insert("targetLanguage".into(), Value::String("fr".into()));
        assert!(crate::extensions::update_config(&db, &state, "translator", invalid).is_err());
        let mut unknown = ConfigUpdate::default();
        unknown
            .values
            .insert("missing".into(), Value::Bool(true));
        assert!(crate::extensions::update_config(&db, &state, "translator", unknown).is_err());
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn unused_imports_are_used() {
        let _: HashSet<&str> = HashSet::new();
    }
}
