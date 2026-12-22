# Lumen automatic updates

Lumen uses the official Tauri updater (`tauri-plugin-updater`), not a custom
downloader. The plugin checks a signed JSON manifest, downloads the new
Windows bundle over HTTPS, verifies its signature with the configured public
key and then starts the NSIS installer.

## Current configuration

- Plugin registration: `tauri_plugin_updater` in `src-tauri/src/lib.rs`.
- Plugin config: `src-tauri/tauri.conf.json` → `plugins.updater`:
  - `pubkey`: the project's Ed25519 public signing key (safe to commit)
  - `endpoints`: `https://github.com/truesformis/lumen/releases/latest/download/latest.json`
  - `windows.installMode`: `"passive"` (the installer shows minimal progress)
- Runtime overrides for development builds:
  - `LUMEN_UPDATER_PUBKEY` — public signing key (Minisign text)
  - `LUMEN_UPDATER_ENDPOINTS` — comma-separated HTTPS URLs
- Release assets must be readable without authentication. The GitHub
  repository must therefore be public; draft and prerelease versions are
  ignored by `releases/latest`.

## Update behaviour

- **Startup check**: 12 seconds after start a silent check runs. If a newer
  version exists and was not postponed, the UI gets a notification with a
  Details action that opens Settings → System.
- **Manual check**: Settings → System → Check for updates, or the tray menu
  → Check for updates. Manual checks always show the result, including a
  version the user postponed.
- **Download and install**: Download and install streams the bundle, shows a
  progress bar and percentage, verifies the Ed25519 signature before any
  installer runs, then launches the NSIS installer in passive mode.
- **Interrupted downloads and failures**: failures surface as an `error`
  state in the tab; the partial download is discarded and can be retried.
  A bad signature surfaces as `signature_error` and nothing is installed.
- **Postpone**: Postpone stores `updates.postponed_version` in SQLite. Silent
  checks no longer notify for that exact version; a newer version notifies
  again. The setting is cleared by Reset settings, and a postponed version
  can still be installed manually.
- **User data**: the installer replaces application files only. Lumen keeps
  its database, logs and extensions in `%APPDATA%\com.lumen.launcher`, which
  the installer never touches.

## ARTIFACT FORMAT

A Windows release build with `bundle.createUpdaterArtifacts` enabled
(`src-tauri/tauri.release.conf.json`) produces:

| File | Purpose |
| --- | --- |
| `Lumen_<version>_x64-setup.exe` | NSIS installer for manual installation and the updater payload |
| `Lumen_<version>_x64-setup.exe.sig` | Ed25519 signature of the installer |
| `latest.json` | Update manifest served to installed apps |

## Update manifest format

Tauri v2 static JSON manifest (`latest.json`):

```json
{
  "version": "0.2.0",
  "notes": "What changed in this release.",
  "pub_date": "2026-12-21T12:00:00Z",
  "platforms": {
    "windows-x86_64": {
      "signature": "<contents of Lumen_0.2.0_x64-setup.nsis.zip.sig>",
      "url": "https://github.com/truesformis/lumen/releases/download/v0.2.0/Lumen_0.2.0_x64-setup.exe"
    }
  }
}
```

Host `latest.json` at an HTTPS URL and put that URL in
`plugins.updater.endpoints` (or `LUMEN_UPDATER_ENDPOINTS`). The URL must point
directly to the manifest; the plugin appends nothing.

### Release notes in the manifest

`notes` carries the release notes. The Release workflow reads
`docs/releases/<tag>.md` or, if that file is missing, lists the commit subjects
since the previous tag. It passes the text to `tauri-action` as `releaseBody`,
so the same notes go into the GitHub release body and into `notes` of
`latest.json`. The app shows this field in Settings → System under Release
notes (up to 4,000 characters).

Because the app displays `notes` as plain text, write the notes file in simple
Markdown: short paragraphs and `- ` bullets, without headings, bold, inline
code or links. See `docs/releases/README.md`.

## Signing configuration

1. Generate a key pair once (keep the private key out of the repository):

   ```powershell
   npx tauri signer generate -w $env:USERPROFILE\.tauri\lumen.key
   ```

   The command prints the public key and writes `<name>.key` (private) and
   `<name>.key.pub` (public). A password protects the private key.

2. Put the **public** key into `plugins.updater.pubkey` in
   `src-tauri/tauri.conf.json` (or into `src-tauri/tauri.release.conf.json`
   for release builds only). It is safe to commit.

3. Provide the private key to the build environment only:

   - `TAURI_SIGNING_PRIVATE_KEY` — full text of the private key file, or the
     path to it.
   - `TAURI_SIGNING_PRIVATE_KEY_PASSWORD` — the key password, if one was set.

   In GitHub Actions, store these as repository secrets
   `TAURI_SIGNING_PRIVATE_KEY` and `TAURI_SIGNING_PRIVATE_KEY_PASSWORD`.

4. Build with updater artifacts enabled:

   ```powershell
   npx tauri build --config src-tauri/tauri.release.conf.json
   ```

## Private signing key management

- Never commit the private key, its password, or a manifest that contains a
  signature made with a leaked key.
- Keep an offline backup of the private key and password. If the key is lost,
  installed copies cannot verify future updates until users reinstall
  manually.
- Rotate keys only together with a release signed by the old key that embeds
  the new public key in the next installer.
- Limit repository secret access to release maintainers; prefer protected
  tags and manual approval for the release environment.

## GitHub release workflow

`.github/workflows/release.yml` runs on `v*` tags (and manually) on
`windows-latest`:

1. Checks out the repository with full history and tags, installs Node.js 20
   and stable Rust (MSVC).
2. Runs `npm ci`, the frontend build and the Rust tests.
3. Runs `.github/scripts/release-notes.mjs`: it reads `docs/releases/<tag>.md`
   or, when that file is missing, lists the commit subjects since the previous
   tag, and exposes the text as the step output `body`.
4. Runs `tauri-apps/tauri-action@v0` with
   `--config src-tauri/tauri.release.conf.json` and passes the notes as
   `releaseBody`; the action builds the NSIS installer and updater artifacts,
   signs them with the repository secrets and publishes a GitHub release with
   `Lumen_<version>_x64-setup.exe`, its `.sig` file and `latest.json`. The
   action writes `releaseBody` into the release body and into `notes` of
   `latest.json`, so the app shows the notes under Release notes during an
   update.
5. `plugins.updater.endpoints` points to
   `https://github.com/truesformis/lumen/releases/latest/download/latest.json`,
   the `latest.json` asset of the latest published release.

Secrets required before the workflow can publish signed builds:

| Secret | Value |
| --- | --- |
| `TAURI_SIGNING_PRIVATE_KEY` | Private signing key text or path |
| `TAURI_SIGNING_PRIVATE_KEY_PASSWORD` | Password of the private key |

The workflow does not commit keys and fails clearly if the secrets are
missing. The public key and endpoint are configured in
`src-tauri/tauri.conf.json`; a build reports `not_configured` only when no key
or endpoint is set.

## Release checklist

- Signing key pair, stored outside the repository: `%USERPROFILE%\.tauri\lumen.key`
  (private), `lumen.key.pub` (public) and `lumen.key.password`. Back them up;
  updates cannot be signed without them.
- Repository secrets: `TAURI_SIGNING_PRIVATE_KEY` holds the private key and
  `TAURI_SIGNING_PRIVATE_KEY_PASSWORD` its password.
- The GitHub repository must be public, and the release must be published
  (not a draft) before installed apps can find it.
- Release notes: write `docs/releases/<tag>.md` (simple Markdown) and commit it
  before pushing the tag. The workflow uses it for the GitHub release body and
  for the `notes` field of `latest.json`, which the app shows during updates.
  If the file is missing, the workflow lists the commit subjects since the
  previous tag.
- Publish a release: push `main` and a tag such as `v0.1.3`. The Release
  workflow builds, signs and publishes the GitHub release with `latest.json`
  and its release notes.
