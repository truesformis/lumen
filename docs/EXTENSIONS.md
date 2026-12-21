# Lumen extensions

Lumen extensions are **declarative manifests**. An extension is a folder
inside `%APPDATA%\com.lumen.launcher\extensions\` that contains a
`manifest.json` file. Lumen validates the manifest, checks its compatibility
and permissions, and offers the declared search providers and commands to the
search bar. No extension code is downloaded or executed, and no shell,
filesystem or arbitrary network access is exposed.

This milestone provides the foundation (manifest, registry, permissions,
lifecycle, error isolation and one bundled example), not a public marketplace.

## Folder layout and lifecycle

- Extensions live in `%APPDATA%\com.lumen.launcher\extensions\<folder>\manifest.json`.
- On first run Lumen copies the bundled example from the application's
  `extensions/github-explorer` folder into that directory.
- Settings → System → Extensions lists every extension found on disk with its
  validation error, permissions, commands and an enable/disable switch.
- Enabled state is stored per extension (`extensions.<id>.enabled`).
- **Reload** rescans the folder. **Open folder** opens the extensions
  directory in File Explorer.
- If a manifest is invalid, only that extension is marked invalid with the
  reason; other extensions and the core app keep working.
- Lifecycle: install (copy folder) → validate on load/reload → enable/disable
  → contribute results/commands while enabled → remove folder → reload.

## Manifest format (manifestVersion 1)

See `extensions/github-explorer/manifest.json` for a complete working
example.

```json
{
  "manifestVersion": 1,
  "id": "github-explorer",
  "name": "GitHub Explorer",
  "version": "1.0.0",
  "description": "Search public GitHub repositories and open GitHub Trending from Lumen.",
  "author": "Lumen",
  "lumen": { "minVersion": "0.1.0", "apiVersion": 1 },
  "permissions": ["search:provide", "commands", "network:api.github.com", "links:github.com"],
  "searchProviders": [
    {
      "id": "repositories",
      "name": "GitHub repositories",
      "description": "Search public repositories on GitHub",
      "trigger": "gh",
      "url": "https://api.github.com/search/repositories?q={query}&per_page=5",
      "headers": { "Accept": "application/vnd.github+json" },
      "resultsPath": "items",
      "titlePath": "full_name",
      "urlPath": "html_url",
      "snippetPath": "description",
      "metaPath": "stargazers_count",
      "maxResults": 5
    }
  ],
  "commands": [
    {
      "id": "trending",
      "trigger": "gh trending",
      "title": { "en": "GitHub Trending", "it": "Tendenze GitHub", "de": "GitHub-Trends" },
      "description": {
        "en": "Open today's trending repositories on GitHub",
        "it": "Apri i repository di tendenza di oggi su GitHub",
        "de": "Heutige Trend-Repositories auf GitHub öffnen"
      },
      "action": { "type": "openUrl", "url": "https://github.com/trending" }
    }
  ]
}
```

### Identity, version and compatibility

- `manifestVersion` must be `1`; other values are rejected.
- `id`: lowercase letters, digits and hyphens, must match the folder name and
  be unique across installed extensions.
- `name`, `version` (`1.2.3`-style), `description`, `author` are required.
- `lumen.apiVersion` must equal the host API version (`1`).
- `lumen.minVersion` must be a valid version and no newer than the running
  Lumen version.
- Duplicate provider ids, command ids, command triggers or provider triggers
  across all extensions are rejected.

### Permissions

Permissions are explicit and narrow. Every declared item needs a matching
permission or the manifest is rejected:

| Permission | Allows |
| --- | --- |
| `search:provide` | Declaring search providers |
| `commands` | Declaring commands |
| `network:<host>` | HTTPS `GET` requests to that exact host (no ports, no IP addresses, no localhost) |
| `links:<host>` | Commands that open `https://` links on that exact host |

Unknown permissions (for example `filesystem:all`) are rejected. There is no
permission for shell execution, file access or arbitrary code.

### Search providers

- `trigger` (required for provider results): letters, digits, spaces and
  hyphens, 1–32 characters. A provider answers queries that equal the trigger
  or start with `<trigger> `; the remaining text is the search term.
- `url`: HTTPS URL template; `{query}` is replaced with the URL-encoded term
  and `{lang}` with the interface language. The host must be covered by a
  `network:<host>` permission.
- `headers`: up to 8 static request headers (no user credentials).
- `resultsPath`: dot path to the JSON array in the response (empty = root).
- `titlePath`, `urlPath`, `snippetPath`, `metaPath`: dot paths inside each
  result object. `urlPath` must resolve to an `https://` URL; results pointing
  elsewhere are dropped.
- `maxResults`: 1–10.
- Results are merged into the Web section and opened in the default browser.

### Commands

- Trigger is a phrase (same character rules as provider triggers). Typing the
  trigger in the search bar shows the command in a Command section with a
  description and icon. Enter runs it after the standard confirmation rules.
- Supported action: `{ "type": "openUrl", "url": "https://..." }`. The host
  must be listed in `links:<host>`.
- Command ids are qualified internally as `ext:<extension>:<command>`.

## Error isolation

- Manifest validation errors are stored per extension and shown in Settings.
- Network errors, timeouts, oversized responses (1 MB limit), invalid JSON
  and bad result paths from one provider return no results for that provider
  and never crash or block other providers, local search or commands.
- Disabled extensions are skipped entirely.

## Registration APIs (internal)

Rust (`src-tauri/src/extensions/mod.rs`):

- `ExtensionsState::init(data_dir, db)` — create folder, seed bundled
  example, scan registry.
- `ExtensionsState::list(&db)` — extension info for Settings.
- `ExtensionsState::set_enabled(&db, id, enabled)` — persist toggle.
- `ExtensionsState::reload(&db)` — rescan manifests.
- `search(&db, state, query, lang)` — query matching enabled providers.
- `command_results(&db, state, query, lang)` — commands matching the query.
- `execute_command(&db, state, qualified_id, lang)` — validated link open.

Tauri commands: `extensions_list`, `extensions_set_enabled`,
`extensions_reload`, `extensions_open_folder`, `extensions_search`,
`extension_command_execute`.

Communication between the UI and extensions goes only through these typed
commands; extensions never receive IPC access themselves.

## Development workflow

1. Copy `extensions/github-explorer/` to
   `%APPDATA%\com.lumen.launcher\extensions\<your-id>\` and edit
   `manifest.json` (folder name must equal `id`).
2. Keep `id` unique and permissions minimal for the hosts you call.
3. In Lumen open Settings → System → Extensions, press **Reload** and check
   for validation errors.
4. Type the trigger in the search bar (for the example: `gh tauri` for
   repositories or `gh trending` for the command).
5. Use **Open folder** to find the extension directory for edits.
6. Run Rust tests for manifest validation:
   `cargo test --lib --manifest-path src-tauri/Cargo.toml extensions`.

## Security model and limits

- No JavaScript, WebAssembly, executables or remote code are loaded.
- No filesystem or shell API is exposed.
- Only HTTPS GET requests to hosts named in `network:<host>` with static
  headers; no user secrets are forwarded.
- Link opening is limited to `https://` and hosts named in `links:<host>`.
- Manifests have size and count limits and are validated completely before
  use.
- Limitation: there is no signing or marketplace yet; trust is local folder
  placement. Future versions can add signed packages and more action types
  behind API versioning.
