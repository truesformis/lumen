# Lumen Extensions

Extensions add search providers, commands and actions to Lumen without
modifying Lumen's source code. Since Milestone 9 the ecosystem supports
Manifest v2, local installation from a ZIP archive or folder, an extension
manager in **Settings → Extensions**, per-extension settings with DPAPI secret
storage, explicit permission approval on updates, and four bundled extensions.

> Security model: extensions are **declarative**. No JavaScript, executables,
> DLLs, scripts or shell commands are loaded or run from an extension folder.
> Commands can open HTTPS links or call a small set of audited built-in
> handlers. There is no arbitrary filesystem or process access.

## Using the Extension Manager

Open **Settings → Extensions**. For every installed extension Lumen shows the
name, description, version, author, status (Enabled, Disabled, Permissions
needed, Invalid), icon, permissions, commands, providers and errors.

- **Install ZIP**: choose a `.zip` archive. A single top-level folder inside
  the ZIP is supported.
- **Install folder**: choose a local folder that contains `manifest.json`.
- **Open folder**: opens `%APPDATA%\com.lumen.launcher\extensions`.
- **Reload**: re-scans the extensions folder and validates every manifest.
- **Enable switch**: enables or disables an extension without deleting it.
- **Configure**: shown when the manifest declares `configuration`.
- **Remove**: requires a second click on **Confirm removal**.
- **Approve new permissions**: shown when an update (by installer or manual
  folder edit) adds permissions that were not previously approved.

Installing over an existing ID asks for confirmation. An update that adds
permissions asks for confirmation and lists the new permissions. Until they
are approved, the extension is marked *Permissions needed* and is not active.

Extension data is kept in the app data directory, separate from the Lumen
installation:

```
%APPDATA%\com.lumen.launcher\extensions\<extension-id>\
```

The installer validates every archive before writing anything, blocks ZIP
path traversal and symbolic links, rejects executables/scripts and unknown
file types, and enforces size limits (8 MB total, 5 MB per file, 60 files,
120 ZIP entries). Only `json`, `png`, `svg`, `jpg`, `jpeg`, `webp`, `ico`,
`md` and `txt` files are accepted.

## Manifest v2

Manifest files live at the root of the extension folder. v1 manifests remain
compatible. Example (`extensions/example-hello/manifest.json`):

```json
{
  "manifestVersion": 2,
  "id": "example-hello",
  "name": "Example Hello",
  "version": "1.0.0",
  "description": "Minimal example extension.",
  "author": "Your Name",
  "icon": "icon.svg",
  "lumen": { "minVersion": "0.1.0", "apiVersion": 1 },
  "localization": {
    "defaultLanguage": "en",
    "languages": ["en", "it", "de"]
  },
  "permissions": ["commands", "links:example.com"],
  "commands": [
    {
      "id": "hello",
      "trigger": "hello example",
      "title": { "en": "Open example page", "it": "Apri pagina esempio", "de": "Beispielseite öffnen" },
      "description": { "en": "Opens https://example.com/" },
      "action": { "type": "openUrl", "url": "https://example.com/" }
    }
  ]
}
```

### Top-level fields

| Field | Required | Description |
| --- | --- | --- |
| `manifestVersion` | yes | `1` (legacy) or `2`. New extensions use `2`. |
| `id` | yes | 2–48 lowercase letters, digits or hyphens. Must match the folder name. |
| `name` | yes | 1–60 characters. |
| `version` | yes | `major.minor` or `major.minor.patch`, optional `-pre`/`+build`. |
| `description` | no | Up to 400 characters. |
| `author` | no | Up to 80 characters. |
| `icon` | no | Plain file name in the extension folder: `icon.svg`, `icon.png`, `icon.jpg`, `icon.jpeg`, `icon.webp` or `icon.ico`. Paths and other extensions are rejected. |
| `lumen` | yes | `minVersion` (minimum Lumen version) and `apiVersion` (currently `1`). |
| `permissions` | yes | List of permission strings (see below). Must include the permissions needed by providers/commands. |
| `searchProviders` | no | Up to 10 HTTPS JSON search providers. |
| `actions` | no | Up to 20 reusable actions (`id` + `type` + URL/handler). |
| `commands` | no | Up to 20 commands. |
| `configuration` | no | Optional settings schema (`fields` array, 1–20 fields). |
| `localization` | no | Optional metadata: `defaultLanguage` and `languages` (e.g. `en`, `it`, `de`, `pt-BR`). |

Commands must contain exactly one of `action` (inline action) or `actionId`
(reference to an entry in `actions`). `acceptsQuery: true` is valid only for
handler commands and passes the text after the trigger to the handler.

### Search providers

Each provider has `id`, `name`, `description`, optional `trigger`, HTTPS
`url` containing `{query}`, optional `headers`, JSON paths (`resultsPath`,
`titlePath`, `urlPath`, optional `snippetPath`, `metaPath`) and optional
`maxResults` (1–10). Example: `gh` triggers
`https://api.github.com/search/repositories?q={query}&per_page=5`. Results
open in the browser only when their HTTPS host is listed as `links:<host>`.
Extension results appear alongside native and web results; they never replace
or block them.

### Actions and handlers

Action types:

- `openUrl`: requires an HTTPS `url` whose host has `links:<host>`. Link
  commands match the exact trigger.
- `handler`: requires one of the audited handlers below and the
  `clipboard:write` permission. Text after the trigger is passed to the
  handler and the result is copied to the clipboard.

Allowed handlers:

| Handler | Description |
| --- | --- |
| `dev.uuid` | Generate a random UUID v4 (Windows CNG). |
| `dev.base64.encode` / `dev.base64.decode` | UTF-8 Base64 encode/decode. |
| `dev.url.encode` / `dev.url.decode` | Percent-encode/decode text. |
| `dev.sha256` | SHA-256 hex hash of the text (Windows CNG). |
| `dev.json.format` / `dev.json.validate` | Pretty-print or validate JSON locally. |
| `unit.convert` | Calls Lumen's existing unit conversion engine. |
| `translate` | Calls MyMemory over HTTPS (see Translator below). Requires at least one `network:<host>` permission and `clipboard:write`. |

### Configuration schema

```json
"configuration": {
  "fields": [
    { "key": "mode", "type": "select", "label": { "en": "Mode" }, "default": "fast",
      "options": [{ "value": "fast", "label": { "en": "Fast" } }] },
    { "key": "enabledFeature", "type": "boolean", "label": { "en": "Enable feature" }, "default": true },
    { "key": "endpoint", "type": "string", "label": { "en": "Endpoint" } },
    { "key": "apiKey", "type": "secret", "label": { "en": "API key" } }
  ]
}
```

Field types are `string`, `boolean`, `select` and `secret`. Keys start with a
lowercase letter and use letters, digits, `-` or `_`. Secret fields cannot
have a default value. In the interface a secret is never shown back: only
whether one is saved. Secrets are encrypted with Windows DPAPI
(`CryptProtectData`, current user) and stored in the local database as
`dpapi:<base64>`. They are decrypted only inside the backend when a handler
needs them and are never sent to the frontend.

## Permissions

| Permission | Meaning |
| --- | --- |
| `search:provide` | Needed when the manifest declares `searchProviders`. |
| `commands` | Needed when the manifest declares `commands`. |
| `network:<host>` | Allows HTTPS requests to that exact host (no wildcards, no HTTP). Each provider/handler host must be listed. |
| `links:<host>` | Allows opening HTTPS links on that exact host. |
| `clipboard:read` | Declarative permission for reading the clipboard (no handler currently uses it; documented for future audited handlers). |
| `clipboard:write` | Required for handler commands because their result is copied to the clipboard. |
| `files:read` | Declarative permission restricted to explicitly authorized indexed locations (no handler currently uses it; no unrestricted filesystem access exists). |

Permissions are validated (known names only, lowercase hostnames, no
duplicates) and shown as chips in the extension manager. Updates cannot gain
permissions silently: the new permissions are listed and the extension stays
inactive until the user approves them.

## Bundled extensions

Lumen seeds these extensions on first run of Milestone 9 (existing
`github-explorer` is upgraded to Manifest v2 if the seeding marker is not yet
present):

1. **GitHub Explorer** (`github-explorer`) — search public repositories (`gh <text>`),
   users (`gh user <text>`) and issues (`gh issue <text>`); command
   `gh trending` opens GitHub Trending. Uses `https://api.github.com` and
   `https://github.com`. GitHub's unauthenticated API has rate limits.
2. **Developer Tools** (`developer-tools`) — local commands: `uuid`,
   `base64 encode <text>`, `base64 decode <text>`, `url encode <text>`,
   `url decode <text>`, `sha256 <text>`, `json format <json>`,
   `json validate <json>`. Press Enter on the command result to compute and
   copy the output.
3. **Translator** (`translator`) — commands `translate <text>`,
   `traduci <text>`, `übersetzen <text>`. Uses the public **MyMemory**
   translation API at `https://api.mymemory.translated.net/get` over HTTPS.
   No API key is required. MyMemory is free with anonymous daily quota limits
   (an optional contact email in extension settings is sent as `de=` for a
   higher identified quota; paid plans and higher limits are available from
   MyMemory). Translation requires an internet connection: there is no offline
   translation. Settings: target language (`auto`, `en`, `it`, `de`),
   provider (`mymemory`) and optional secret email. To replace the provider,
   the manifest's network permission and the audited `translate` handler must
   be updated together in a Lumen release; arbitrary endpoints are not
   loaded from extensions.
4. **Unit Tools** (`unit-tools`) — commands `convert <expression>`,
   `converti <espressione>`, `umrechnen <ausdruck>` call the existing Lumen
   unit conversion engine (e.g. `convert 10 km to miles`).

## Developer guide

1. Copy `extensions/example-hello` into a new folder; keep the folder name
   equal to the manifest `id`.
2. Edit `manifest.json`: unique `id`, name, version, author, icon and only the
   permissions you need.
3. Add a search provider (HTTPS URL with `{query}`, JSON paths, trigger) or a
   command/action. Reuse `actions` with `actionId` if several commands open
   the same link.
4. Add `icon.svg` (or PNG/JPG/WEBP/ICO) and optional `README.md` / locales
   JSON. Do not add scripts or executables: installation rejects them.
5. Test locally with **Settings → Extensions → Install folder**. Update the
   manifest version and reinstall to test update confirmations.
6. Optionally build a ZIP containing the folder and its files for **Install
   ZIP** sharing.
7. Validate with **Reload**. Invalid manifests are isolated: the extension is
   listed as *Invalid* with the exact validation error and other extensions
   and search keep working.

Validation covers: JSON shape and size (max 256 KB), Manifest version, id,
folder/id match, name/version and minimum Lumen version, icon name, hostnames
(no ports, credentials, HTTP or localhost), duplicate ids/triggers, headers
(no `Host`, `Content-Length`, `Connection`, `Transfer-Encoding`), JSON paths,
configuration schema, localization metadata, permission requirements and
allowed actions/handlers.

## Troubleshooting

- **Invalid manifest**: read the red error under the extension. Common causes:
  `manifestVersion` not 1/2, unsupported permission name, missing
  `links:<host>` for an `openUrl` command, missing
  `network:<host>` for a provider, duplicate trigger or id, icon containing a
  path.
- **Permissions needed**: an update added permissions. Review the list and
  press **Approve new permissions**, or remove/reinstall the extension.
- **Install rejected**: only JSON, images and text docs are accepted; ZIP
  files with `..` paths, symlinks, executables, more than 60 files or more
  than 8 MB are blocked. A ZIP must have `manifest.json` at its root or inside
  one top-level folder.
- **Translation fails**: check internet connectivity, MyMemory quota messages
  and the optional email setting. No text is invented when the provider is
  unreachable.
- **GitHub search is empty**: GitHub's public search API may be rate-limited;
  results failing are isolated and logged in the local Lumen log.
- **Extension results and web results**: both are shown in the Web section;
  extension providers never suppress native file/app/smart results or web
  search results.

## Tests

`cargo test --lib extensions` covers manifest v1/v2 validation, built-in
manifests, permission rules, handlers, ZIP/folder installation (including
path traversal and executable rejection), update/permission confirmation,
DPAPI configuration storage and removal confirmation. `cargo test --lib
hashing` covers SHA-256 vectors and UUID generation.
