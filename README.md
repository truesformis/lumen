# Lumen

A native Windows desktop launcher inspired by macOS Spotlight.

Lumen opens from a global keyboard shortcut, searches installed applications and an indexed set of local files and folders, and acts on the selected result without leaving the keyboard. Everything runs locally on the PC.

![Lumen demo: type budget to find files, type 125 * 34 to get 4,250, then type 10 km to miles to get 6.213712 miles](site/public/assets/lumen-demo.gif)

![Lumen — Your whole PC, one shortcut away](docs/community/lumen-card.jpg)

![Lumen search panel with the search field and the Quick Look hint](site/public/assets/panel.png)

- **Website:** [lumen-4windows.freebuff.site](https://lumen-4windows.freebuff.site)
- **Download:** [GitHub Releases](https://github.com/truesformis/lumen/releases/latest) — latest Windows 11 installer
- **Community:** [Lumen on Freebuff Community](https://freebuff.com/community/p/lumen-windows-11-search-bar)

## Features

- **Configurable global shortcuts** — `Alt+Space` shows or hides Lumen from any application by default. The main shortcut can be changed in Settings → General. Two optional shortcuts open Clipboard History or toggle Lumen. Recording a shortcut takes the next key combination; conflicts with another application show a clear error and keep the previous shortcut active; shortcuts reserved by Windows (Windows key, Alt+Tab, Alt+F4, Ctrl+Shift+Esc, Ctrl+Alt+Delete) are rejected. Shortcuts work while another application is in the foreground.
- **Clean floating panel** — frameless, always-on-top window with rounded corners. A rounded native window region clips the panel to its client area so no native frame strip shows around it. The surface is opaque and follows the active theme, so contrast stays readable on any wallpaper in dark and light themes.
- **Close when focus is lost** — Lumen hides when the native Windows window loses focus, for example after a click on the desktop or in another app. Clicks inside Lumen's own panels (Settings, Clipboard History, Quick Look, dialogs, context menu) do not close it. A 450 ms grace period after showing and a modal counter prevent accidental closing during window transitions. Verified on an unlocked Windows 11 desktop.
- **Windows startup and system tray** — Lumen can start with Windows (current-user `Run` registry entry, starts hidden in the tray) and allows only one running instance. Left click on the tray icon opens Lumen. The tray menu offers Open Lumen, Open Clipboard History, Settings, Check for Updates and Exit, in the interface language. Closing the window hides it by default; General settings can make close quit instead. Exit stops clipboard monitoring, unregisters global shortcuts and removes the tray icon.
- **Native Windows commands** — type commands such as `system info`, `battery`, `volume 50`, `mute`, `shutdown`, `restart`, `sleep`, `lock`, `empty recycle bin`, `task manager` or `open settings` in English, Italian or German. Commands use an allowlist of typed Windows APIs, validate numeric arguments and never call a shell. Shutdown, restart and other disruptive commands open a confirmation dialog focused on Cancel; the backend also refuses them without explicit confirmation.
- **Extension ecosystem** — Manifest v2 (v1 compatible), dedicated Settings → Extensions manager, local install from ZIP or folder with validation and explicit replacement/permission confirmations, enable/disable/reload/remove, permission inspection, configuration with Windows DPAPI secrets, and isolated invalid manifests. Bundled extensions: GitHub Explorer (repositories, users, issues, trending), Developer Tools (UUID, Base64, URL, SHA-256, JSON locally), Translator (MyMemory HTTPS, network required) and Unit Tools (existing conversion engine). No extension code, shell or arbitrary filesystem access is executed. See `docs/EXTENSIONS.md`.
- **Automatic updates** — official Tauri updater architecture: status, signed update check, download with progress and signature verification, restart to install, postpone, and manual check in Settings → System and the tray menu; user data is kept. Updates are checked from the signed `latest.json` manifest of the latest GitHub release of this repository. See `docs/UPDATES.md`, `src-tauri/tauri.release.conf.json` and `.github/workflows/release.yml`.
- **Unified application search** — discovers installed applications from Start Menu shortcuts (current user and all users), Windows registry entries (Uninstall and App Paths) and packaged Microsoft Store apps through Windows package APIs, without scanning the full disk. Duplicate launcher entries are merged by stable identity keys, while genuinely different launch options (same executable, different arguments) stay separate. Each app keeps display name, launch target, arguments, working directory, publisher, install location, app identifier, discovery source, launch kind and aliases.
- **Application aliases and ranking** — a maintainable alias table and stored localized names map common queries to the right app (`vs code` or `vscode` → Visual Studio Code, `chrome` → Google Chrome, `edge` → Microsoft Edge, `unity` → Unity Hub, `Blocco note` → Notepad, `Calcolatrice` → Calculator, `Terminale` → Windows Terminal). Strong application name matches rank above files and document contents; application tiers are exact, prefix, partial, word/token, alias and publisher. Filename and full-text ranking are unchanged.
- **Cached native icons** — application icons are extracted from the Windows shell by a background worker and cached in SQLite. Search never extracts icons. Packaged apps use the shell AppsFolder source, and a consistent fallback icon is shown while an icon is pending or unavailable.
- **Safe native launching** — `Enter` or double-click launches the selected app. Start Menu shortcuts are resolved; arguments and working directories are preserved; packaged apps use the Windows activation manager and executables use `CreateProcessW` without shell string concatenation. Missing, invalid or unsupported targets return a clear error message.
- **File and folder indexing** — indexes Desktop, Documents, Downloads, Pictures, Music and Videos, plus folders you add.
- **SQLite FTS5 search** — persistent SQLite index with an FTS5 trigram index on file names and an FTS5 full-text index on document contents.
- **Full-text content search** — finds words and phrases inside TXT, Markdown, LOG, CSV, JSON, XML, YAML, Word (`.docx`) and PDF documents. Content hits appear in their own **In Documents** section with a short excerpt, highlighted matching words and a `Content` badge, while filename matches stay first.
- **Fuzzy matching** — tolerates typos and abbreviations (for example `notpad` finds Notepad).
- **Intelligent ranking** — exact, prefix, partial and fuzzy matches, with usage frequency and recency boosts. Results are grouped into **Applications**, **Files** and **In Documents** sections (folders appear with files).
- **Query filters** — `pdf biology`, `jpg island`, `type:image`, `ext:docx`, `folder:downloads`, `recent:apps`, `recent:files`, `recent:modified`. Filters apply to filename and content matches alike.
- **Quick Look previews** — press `Ctrl+Space` on a selected file or folder to preview it in place. Images, PDF first pages (with zoom), video thumbnails with duration and resolution, audio cards with tags and cover art, text files, Word documents (`.docx`) and folder contents are supported. Press `Esc` to return to the results and `Enter` to open the item normally. Other file types show a clear fallback card with Open and Show in folder. Plain `Space` always types a space in the search field, so multi-word queries work normally. `Ctrl+Space` never opens Quick Look for applications; quick actions for packaged apps hide Show in folder when no real file exists.
- **Smart actions** — right-click any file, folder or application result for a polished, theme-aware context menu with icons, separators, disabled states and full keyboard navigation. Files and folders support Open, Open with… (native Windows picker), Show in folder, Open containing folder, Open terminal in the containing folder, Copy, Cut, Paste, Duplicate, Rename, Create shortcut, Compress to ZIP, Extract ZIP, Copy full path, Copy filename, Properties, Delete to Recycle Bin and Delete permanently. Applications support Launch, Open file location, Copy executable path, Properties and Run as administrator; file actions appear only when the app has a real filesystem target.
- **Keyboard shortcuts** — `Enter` opens or launches, `F2` renames, `Ctrl+C` / `Ctrl+X` / `Ctrl+V` copy, cut and paste selected items, `Delete` moves to the Recycle Bin, `Shift+Delete` permanently deletes after a separate confirmation, `Ctrl+Shift+C` copies the full path, and `Alt+Enter` / `Ctrl+Shift+P` opens properties. Text editing in the search field stays native: `Ctrl+C/X` with a text selection and `Ctrl+V` without files on the clipboard are never intercepted, and `Delete` edits the query unless the caret is at the end. The action bar keeps the common actions one click away, with **More** for the complete menu.
- **Safe file operations** — every action runs in Rust, validates the indexed item and canonical path, restricts destructive changes to indexed roots, protects root folders and never overwrites silently. Rename validates Windows names, keeps the extension by default, supports Unicode and case-only names, and reports collisions. Copy collisions get a unique ` - Copy` name while move collisions fail safely. Deletes always require an explicit dialog that names the item and clearly distinguishes Recycle Bin from permanent deletion; folders require a recursive warning. The SQLite index and filesystem watcher update after each change, and the UI shows progress, success/error toasts and Undo after rename.
- **Native clipboard** — file references use `CF_HDROP` with Explorer's Preferred DropEffect, so items copied or cut in Lumen paste into File Explorer and the other way around; copied paths and filenames use the text clipboard separately. Clipboard History reads these formats without changing them, so file copy, cut and paste keep working.
- **Clipboard History** — open it from the clipboard icon in the search bar, next to Settings, or with its optional global shortcut. It keeps copied text, images and file references, with search, preview, copy back, pin, delete, clear all and persistence across restarts. Monitoring can be disabled, retention is configurable, applications can be excluded and common password managers are excluded by default. Data stays on the PC and is never uploaded.
- **Calculator** — type an expression directly in the search bar: `125 * 34`, `sqrt(144)`, `15% of 240`, `(25 + 15) / 2`, `2^10`, `sin(30)`, `log(100)`, `calcola 125 per 34`, `quanto fanno 15 percento di 240`, `berechne 125 mal 34` or `calculate 125 times 34`. A local parser handles precedence, parentheses, decimals and common functions without `eval`. Invalid input gets a clear message, and `Enter` copies the result.
- **Unit converter** — 10 categories (length, mass, temperature, speed, area, volume, time, data storage, energy, pressure) with natural-language requests such as `10 km to miles`, `180 cm to feet`, `100 Fahrenheit to Celsius`, `5 kg to pounds`, `2 GB to MB`, `60 mph to km/h`, `converti 10 chilometri in miglia` and `wandle 10 kilometer in meilen um`.
- **Currency converter** — `25 EUR to USD` shows the converted amount, the exchange rate, the rate date, the last update time and the provider. Rates come from the European Central Bank through Frankfurter, refresh once a day and are cached locally for offline use. The status is always visible: **Current rates**, **Cached rates** or **Refresh failed — showing cached rates**. Rates are never invented.
- **Multilingual input** — calculator, unit and currency parsing accept English, Italian and German words and localized decimal separators (comma or dot). The original query is kept as typed.
- **Integrated web search** — real results inside Lumen with title, snippet, domain, favicon, destination URL and an optional thumbnail. Results appear in their own **Web** section, separate from local files and applications. Arrow keys select a result, `Enter` opens it in the default browser and `Esc` closes Lumen. The provider is shown in the section header.
- **Localized interface** — English, Italian and German for the interface, all seven settings tabs, system command recognition and results, tray menu, extensions metadata and notices. The language is chosen in Settings → General.
- **Local usage history** — launch counts improve ranking and can be cleared in the settings panel.
- **Dark and light themes** — dark, light and follow-system appearance. The theme button cycles Dark → Follow system → Light.
- **Settings panel** — seven tabs: General (Windows startup, start minimized, global shortcuts with recorder, theme, language, close behavior, clear query on open), Search (index status, reindex, rebuild, indexed folders, excluded folder names, result limit, excluded file types, usage and recency ranking, fuzzy matching, duplicate file finder with exclusions and size cap, usage history), Clipboard (monitoring, retention, excluded applications, clear history), Web Search (enable switch, provider, API key, language, cache size and Clear cache), Extensions (install ZIP/folder, status, errors, permissions, configuration, enable/disable, reload, remove, open folder), Currency (status, last update, provider, automatic refresh, Refresh now) and System (version, updates, privacy — opens `PRIVACY.md` on GitHub — logs folder, reset to defaults with a second confirmation, Exit). The empty panel shows the single footer hint `CTRL + SPACE Preview`.

## Technology Stack

- Tauri 2
- Rust
- React
- TypeScript
- Tailwind CSS
- SQLite (bundled `rusqlite`, FTS5)
- Vite, Framer Motion

## Requirements

Lumen targets Windows 11 (x64). Building it requires:

- Rust (stable) with the MSVC toolchain (`rustup default stable-msvc`).
- Visual Studio 2022 Build Tools with the **Desktop development with C++** workload (MSVC and Windows SDK).
- Node.js 20.19 or newer with npm.
- Microsoft Edge WebView2 Runtime (included in Windows 11).
- Git, to clone the repository.

## Installation

Prebuilt installers are available on [GitHub Releases](https://github.com/truesformis/lumen/releases/latest). The current release is **v0.1.2** (`Lumen_0.1.2_x64-setup.exe`).

From the repository folder in PowerShell:

```powershell
npm install
npx tauri build --no-bundle
.\src-tauri\target\release\lumen.exe
```

`npx tauri build --no-bundle` creates `src-tauri\target\release\lumen.exe` without an installer. Run `npx tauri build` to also create the NSIS installer `src-tauri\target\release\bundle\nsis\Lumen_<version>_x64-setup.exe`.

Lumen starts hidden in the background. Press `Alt+Space` to open it. On first launch it builds the local index in the background, and search works while indexing continues.

## Development

```powershell
npm install                                                # install frontend dependencies
npx tauri dev                                              # run the native app with hot reload
npm run build                                              # type-check and build the frontend (tsc + Vite)
cargo test --lib --manifest-path src-tauri/Cargo.toml      # Rust unit and integration tests
npm run dev                                                # browser-only UI preview (no native features)
```

Lumen stores its index, usage history, settings, extension enable state and encrypted Brave key at `%APPDATA%\com.lumen.launcher\lumen.db`. Logs are written to `%APPDATA%\com.lumen.launcher\logs`, and extension manifests are read from `%APPDATA%\com.lumen.launcher\extensions`. These files are local machine data and are never part of the repository.

## Website

The presentation page is a static site in `site/public/` (HTML, CSS, JavaScript and images). `site/worker.js` is a small Worker that serves those files, and `deploy.json` in the repository root is the manifest Freebuff Sites uses to deploy Preview and Production. `site/site.manifest.json` is the same manifest with paths relative to `site/`, and `site/SITE_ID.txt` records the Freebuff Sites site id.

- **Live site:** [lumen-4windows.freebuff.site](https://lumen-4windows.freebuff.site)
- **Community listing:** [Lumen — Windows 11 search bar](https://freebuff.com/community/p/lumen-windows-11-search-bar)

## Architecture

### Frontend (`src/`)

React and TypeScript UI. `App.tsx` coordinates the search bar, grouped results, action bar, dialogs, toasts, the Settings panel, the Clipboard History panel, the system-command confirmation dialog, extension results and update notices. Local results are grouped into **Applications**, **Files** (files matched by name and folders) and **In Documents** (document body matches). Applications show the original cached icon, publisher and discovery source, an `APP` badge and a distinct style; single click selects an app and double-click launches it, while files keep single-click open and `Ctrl+Space` Quick Look. Search execution is debounced by 900 ms on the frontend: typing stays immediate, intermediate searches are cancelled, and the window is resized only after the debounced search completes. `features/search/` holds local search, highlighting and loading/empty states; `features/smart/` holds the calculator, unit and currency hook (`useSmartSearch`), its display model and system-command results; `features/web/` holds debounced web search (`useWebSearch`); `features/clipboard/` holds the Clipboard History panel; `features/actions/` holds the context-aware action model, icon set, context menu, quick action bar, rename and delete dialogs; `hooks/useActionShortcuts.ts` maps context-aware keyboard shortcuts without stealing text editing; `features/settings/` holds the seven-tab Settings panel (General, Search, Clipboard, Web Search, Extensions, Currency, System) and `ShortcutRecorder.tsx`; `features/extensions/useExtensionSearch.ts` merges enabled extension search results; `components/CommandConfirmDialog.tsx` guards disruptive system commands; `features/quicklook/` holds the Quick Look panel, the preview component for each file type and its loading logic; `i18n/` holds the English, Italian and German dictionary and the `I18nProvider` / `useI18n` helpers. `services/` wraps Tauri commands and events, including live refresh when the app catalog, icon cache, clipboard history, currency rates, preferences or update state change. Results appear progressively: smart results and web rows render while local rows come from SQLite.

### Rust backend (`src-tauri/src/`)

- `lib.rs`, `window/`, `hotkeys/`, `tray/` — app bootstrap, frameless floating window (focus loss hides with a 450 ms show grace period and a modal counter; a rounded native window region clips the panel), configurable global shortcuts with conflict detection and rollback, single-instance behaviour, Windows tray icon with localized menu, and exit handling.
- `commands/` — typed Tauri commands for search, indexing, applications, file actions, Quick Look previews, clipboard history, calculator/conversions, web search, settings, system commands, extensions and updates.
- `preferences/` — typed settings model for general, search, clipboard and currency/web preferences, with validation, persistence in `app_settings` and reset to defaults.
- `syscmd/` — allowlisted Windows system commands with multilingual recognition, typed arguments, numeric validation, localized outcomes and confirmation requirements; no shell, PowerShell or admin elevation.
- `extensions/` — manifest v1/v2 validation, registry, lifecycle, local ZIP/folder installation with security checks, permission approval, DPAPI-backed configuration, isolated errors, search providers, audited built-in handlers (Developer Tools, Translator, Unit Tools), and `hashing.rs` Windows CNG helpers (SHA-256, UUID v4).
- `updater/` — official Tauri updater wrapper: configuration status, check, download/install with signature verification and progress events, postpone and error mapping.
- `logging.rs` — local file logger in `%APPDATA%\com.lumen.launcher\logs`; secrets are never logged.
- `smart/` — deterministic input parsing and evaluation: calculator parser and evaluator (no `eval`), unit converter with categories, multilingual keywords and number formats, currency converter with local rate cache and background refresh. `smart/mod.rs` routes a query to currency, units or calculator in that order.
- `clipboard/` — clipboard history store: capture loop, dedupe, retention purge, search, pin, delete, clear, settings and application exclusion.
- `websearch/` — web search providers (Wikipedia REST default, Brave Search API optional), language detection, result parsing, request throttling and caching.
- `fileops/` — dedicated safe file-operation module: index-root validation, rename, copy/cut/paste, duplicate, shortcut, ZIP compress/extract, Recycle Bin and permanent delete, shell reveal/open-with/terminal/properties and clipboard file references, plus index/watcher synchronization.
- `search/` — query parser (terms, quoted phrases and filters), candidate retrieval from SQLite FTS5 for names and contents, excerpt generation, the pure ranking module and fuzzy matching, application scoring and the static alias table (`search/aliases.rs`), kept separate from SQLite.
- `database/` — SQLite schema, migrations and repository helpers, including the content rows and FTS5 triggers.
- `indexing/` — background index worker, directory scanner, filesystem watcher (`notify`, debounced), application discovery and the asynchronous content extraction worker (`indexing/content.rs`). `indexing/applications/` holds Start Menu shortcut discovery, registry discovery, packaged app enumeration, built-in Windows tools, merge/deduplication rules and the background icon worker.
- `quicklook/` — Quick Look preview builders for images, PDF, video, audio, text, DOCX and folders, with a bounded in-memory cache, request cancellation and Windows shell thumbnail extraction. Quick Look accepts only files and folders that are already in the index. Content extraction reuses its text decoder, DOCX paragraph parser and canonical-path root checks.
- `system/` — Windows shell helpers: native application launching (`app_support.rs`: `.lnk` reading and creation, target validation, `CreateProcessW`, packaged activation, validated `ms-*` protocols), `CF_HDROP` file clipboard and text clipboard, clipboard capture (`clipboard_history.rs`: text, DIB-to-PNG images, file lists, owner process name, sensitive-format detection), a small WinHTTP GET client (`http.rs`), properties dialog, Open With, terminal, Recycle Bin, folder picker, shell icon extraction, window styling/rounded region, and `secret.rs` with Windows DPAPI protect/unprotect for the Brave API key.

### Database

SQLite in WAL mode with two connections (reader and writer). Tables: `meta`, `apps`, `roots`, `root_state`, `exclusions`, `files`, `files_fts` (FTS5 trigram on file names, kept in sync by triggers), `file_content` (bounded plain text per file id with status, size, modification time and character count), `content_fts` (FTS5 `unicode61` index over `file_content.body`, external content, kept in sync by triggers) and `usage`. A trigger on `files` deletes the matching `file_content` row whenever a file row is deleted, so the content index follows deletes, root removals and rebuilds. Schema version 3 adds the content tables additively. Schema version 4 extends the existing `apps` table additively with `discovery_source`, `publisher`, `install_location`, `app_identifier`, `launch_kind`, `aliases` (JSON), `icon_source`, `icon_checked_at` and `last_discovered_at`; existing rows are preserved and backfilled, and the file and content indexes are untouched. Schema version 5 adds four tables: `clipboard_entries` (kind, text, file paths, PNG image, dimensions, preview, byte size, content hash, source app, pinned flag, timestamps), `app_settings` (key/value settings for general, search, clipboard, currency, web search and extensions), `currency_rates` (quote, rate, rate date; base EUR) and `web_search_cache` (cache key, provider, language, query, results JSON, fetch time). Milestone 8 keeps the same schema and stores preferences as additional `app_settings` rows (`general.*`, `search.*`, `web.*`, `extensions.*`); the Brave key moves from plaintext `web.brave_api_key` to DPAPI-protected `web.brave_api_key_protected`. These migrations are additive: files, content, application catalog, usage history, roots and exclusions are kept. Existing databases keep their files, index and usage history, and missing content is backfilled in the background after upgrade. The database is created at runtime and is not committed.

### Indexing

The background worker scans only the configured roots (default: Desktop, Documents, Downloads, Pictures, Music, Videos) and skips system and build folders such as `Windows`, `Program Files`, `AppData`, `node_modules`, `.git` and `target`. Live changes are captured by the filesystem watcher. A background reconciliation at startup catches changes made while Lumen was closed. Scans run at below-normal priority and can be cancelled, re-run or rebuilt from the settings panel. Renames keep the database row and usage history; deletes remove the item from the index.

Content extraction runs on its own worker thread (`indexing/content.rs`), never during a search and never on the UI thread. TXT, MD, LOG, CSV, JSON, XML and YAML are decoded as plain text; DOCX reads `word/document.xml` through the same parser as Quick Look; PDF text is extracted with the existing `hayro` interpreter (first 200 pages). Only files already in the index whose canonical path is inside a configured root are extracted. A document is skipped when its size and modification time match the stored content row, so unchanged files are not read again; renames and moves keep the content because rows are keyed by file id. Limits: plain text 8 MB, PDF 40 MB and 200 pages, DOCX XML 8 MB and 20,000 paragraphs, and 512K characters stored per document (longer text is truncated). Empty, encrypted, corrupt, oversized and unreadable documents store a status and are not retried until the file changes. There is no OCR, and unsupported formats keep filename-only search.

### Full-text search

Interactive search never opens document files: it queries SQLite only. Each word uses FTS5 prefix matching (`"climate"*`) and every word must match; quoted phrases (`"climate change"`) require the words next to each other, in order. Content candidates are ranked by BM25 with a small exact-phrase bonus plus usage and recency boosts, and only the best four are shown. Even the strongest content score stays below the weakest filename tier, so filename matches rank first, and a file that already matched by name is not repeated as a content hit. Excerpts come from the FTS5 `snippet()` around the best match, are collapsed to plain text and capped at 240 characters, so full documents never reach the frontend. Results from document contents appear in the **In Documents** section with a `Content` badge; Quick Look, keyboard navigation and themes work on them like on any other file result.

## Application discovery and launching

Discovery runs on a background worker at startup, every five minutes and when the user triggers Reindex or Rebuild. It never runs during search. Start Menu `.lnk` files are read through the native `IShellLinkW` interface for the current user and all users. Registry discovery reads Uninstall entries and App Paths; a curated built-in list supplies canonical English names for essential Windows tools and prevents localized Store names from hiding the common ones. Packaged Store apps are enumerated for the current user with the Windows package/application APIs. The catalog is merged and deduplicated by an `app_key`: `aumid:<id>` for packaged apps, `protocol:<target>` for protocol handlers and `exe:<target>|<arguments>` for executables, so identical launchers combine sources while different launch options stay separate. Each refresh adds new apps, updates changed metadata, removes apps that are no longer installed and keeps stable row IDs and cached icons when the icon source is unchanged. Application discovery never scans the full disk.

Search scores app names with the existing fuzzy matcher and adds alias matches (static table and stored aliases) and publisher matches below direct name tiers. Exact matches beat prefix, partial and word/token matches; alias matches stay below direct name matches, and every application result ranks above file results when the app name is a strong match. File and content scoring are unchanged. Application results are loaded from SQLite only; icons come from the `icon_png` cache, filled asynchronously by the icon worker. When the catalog or icons change, the backend emits `lumen://apps-updated` and the visible query refreshes.

Launching validates the stored launch kind before any Windows call. Executables must exist and use an allowed executable extension; arguments from a shortcut are passed as separate command-line data to `CreateProcessW` with the resolved working directory (no shell and no string concatenation), and `runas` is offered only when the backend permits elevation. Packaged apps must have a valid `PackageFamilyName!ApplicationId` and start through `IApplicationActivationManager`. Only known `ms-*` protocol handlers are opened through the shell. Missing files, invalid targets and unsupported launch types produce a specific error in the action bar.

## Smart actions

Lumen keeps filesystem work out of the interface. `src-tauri/src/fileops/` resolves the requested path through the SQLite index, checks that the canonical item is inside a configured root, rejects root folders for rename/cut/delete, and performs each operation on a blocking worker (`spawn_blocking`) so the window never freezes. Open, Open with…, Show in folder, containing folder, terminal, properties and Run as administrator are handed to native Windows shell APIs (`ShellExecuteExW`, `explorer.exe`, Windows Terminal with PowerShell fallback, `OpenWith.exe`, `IShellLinkW` for shortcuts, `SHFileOperationW` with `FOF_ALLOWUNDO` for the Recycle Bin). Permanent deletion uses direct filesystem removal only after a distinct confirmation; recursive folders show an additional warning. ZIP creation and extraction use the `zip` crate with entry limits, canonical path checks and rejection of traversal entries; extraction creates a uniquely named sibling folder and cleans partial output on error. File references on the clipboard use `CF_HDROP` plus Preferred DropEffect so Explorer pastes copies and moves correctly.

After rename, move, copy, delete, duplicate, shortcut creation, compression and extraction, Lumen updates SQLite immediately (`rename_file_path`, prefix delete or `apply_live_path`) and notifies the index manager so the filesystem watcher stays synchronized. Long operations show a spinner and label in the action bar; success and error messages appear as toasts; rename offers **Undo**. Rename checks invalid Windows characters, trailing dots or spaces and reserved names in the dialog and again in Rust.

## Clipboard history

The clipboard icon in the search bar (left of the Settings gear) opens the Clipboard History panel. History is never opened by typing a command.

- **Captured content** — plain text, images (decoded from DIB/DIBV5 and stored as PNG, scaled down to at most 1280 px on the long edge when larger) and file references from `CF_HDROP` (up to 200 paths per copy, 4 MB cap).
- **Panel** — entries show kind icon, source application when known, preview and relative time. The search box filters entries; selecting an entry shows a full preview (text, image or file list). From the panel an entry can be copied back to the clipboard, pinned or unpinned, deleted individually, or all history can be cleared with a two-step confirmation.
- **Persistence** — entries live in SQLite (`clipboard_entries`), keyed by a content hash. Copying the same content again updates its time and moves it to the top instead of creating a duplicate. At most 500 entries are kept. History survives restarts.
- **Privacy** — the clipboard is read only by Lumen, stored locally and never uploaded. Monitoring can be switched off in `Settings → Clipboard`; new copies are ignored while it is off. Retention is configurable from 1 to 3,650 days (options 1, 7, 30, 90, 365; default 30) and expired entries are purged periodically; pinned entries are never removed automatically. Excluded applications (executable names such as `keepass.exe`) are skipped and 13 common password managers are excluded by default.
- **Sensitive content** — entries that carry the Windows opt-out formats `ExcludeClipboardContentFromMonitorProcessing`, `Clipboard Viewer Ignore` or `CanIncludeInClipboardHistory = 0` are never stored. Empty text is ignored. The source application is the process that owns the clipboard when Windows reports it; some tools do not leave an owner, so the source is shown as unknown.
- **Limits** — text is capped at 1 MB per entry, images at 40 megapixels and 160 MB of DIB data, and the entry list returns at most 300 rows with long text truncated for display. Copying back an image writes PNG and DIB formats.
- **File copy compatibility** — the monitor polls the clipboard sequence number every 350 ms and reads `CF_HDROP` in place without modifying it. Files copied or cut in Lumen (`Ctrl+C` / `Ctrl+X`) keep Explorer's Preferred DropEffect and still paste in File Explorer; copying a file entry back from history restores the file list.

## Web search

Web results appear in a **Web** section below local results for ordinary search queries; calculator, unit and currency inputs and some file-like queries do not send a web request. Each row shows a favicon (or a `W` tile), title, snippet, domain, destination URL and, when the provider returns one, a thumbnail. Arrow keys move through all results; `Enter` on a web result opens the destination URL in the default browser and hides Lumen. Web rows are never treated as file paths.

### Providers

| Provider | Cost | API key | Notes |
| --- | --- | --- | --- |
| Wikipedia (default) | Free | Not needed | Official MediaWiki REST search API (`/w/rest.php/v1/search/page`). Searches the Wikipedia edition for the query language (automatic detection for English, Italian and German, or the language chosen in settings). |
| Brave Search (optional) | Paid plan: **$5 per 1,000 requests**. Every plan includes **$5 of free credit each month** (about 1,000 searches). A credit card is required to activate the plan. | Required (encrypted with Windows DPAPI) | Official Brave Search API (`api.search.brave.com/res/v1/web/search`), returns title, snippet, domain, favicon and thumbnail when available. |

Wikipedia needs no account, key or payment. Brave is optional and the default provider is Wikipedia. To use Brave: create an account and subscribe to a plan at `https://api-dashboard.search.brave.com/register` (credit card required), copy the API key, then open `Settings → Web Search`, choose **Brave Search**, paste the key and press **Save key**. The key is stored locally in `app_settings` under `web.brave_api_key_protected` as a Windows DPAPI blob for the current user (`dpapi:` prefix), never enters the repository or logs, and is never sent back to the interface; the settings tab only shows that a key is saved. On startup a legacy plaintext key (`web.brave_api_key`) is migrated to DPAPI and the plaintext row is removed. **Remove key** deletes it. **Clear cache** removes cached web results. If Brave is selected without a key, a notice with an **Open web settings** button is shown and no request is made. The same notice pattern appears when web search is off or when the provider request fails. With a stored key, the unprotected value is sent to Brave in the `X-Subscription-Token` header on each search request. Brave live results were not tested because no real API key was available; DPAPI migration, save, status and remove were tested live with a synthetic key.

### Caching and rate limits

- The frontend waits 480 ms after the last keystroke before requesting web results, so typing does not send a request per character.
- The backend caches results in `web_search_cache` for 10 minutes per provider, language and normalized query; a repeat query shows **Wikipedia · cached** (or **Brave Search · cached**) and makes no network request. When a refresh fails, a cached copy up to 7 days old is still shown and marked as cached. Settings → Web Search shows the cached query count and **Clear cache** removes the cache.
- Requests to the same provider are spaced at least 650 ms apart, at most 6 results are requested, and no HTML scraping is used. Results are never fabricated.

The section header shows the provider name and `cached` when the result came from cache. Queries are not translated; when language is set to Automatic, common words in English, Italian and German pick the Wikipedia edition.

## Multilingual input and interface language

The deterministic parsers accept English, Italian and German. Language tables live in `src-tauri/src/smart/languages.rs`:

- Calculator words: prefixes `calculate`, `calcola`, `berechne`, `rechne`, `quanto fa` / `quanto fanno`, `what is`, `how much is`, `was ist`; spoken operators `plus`, `minus`, `times`, `divided by`, `per`, `diviso per`, `mal`, `geteilt durch`, `hoch`; percent phrases `percent of`, `percento di`, `prozent von` and `% of` forms.
- Conversion words: verbs `convert`, `converti`, `convertire`, `wandle`, `rechne`, `konvertiere`, `umrechnen`, `how many`, `quanti`, connectors `to`, `in`, `into`, `as`, `a`, the trailing German `um`, and unit names in all three languages (`km` / `kilometers` / `kilometer` / `chilometri`, `miles` / `meilen` / `miglia`, `pounds` / `pfund` / `libbre`, `Fahrenheit`, `Celsius`, and so on).
- Currency words use the same connectors with currency names and ISO codes in all three languages (`euro`, `dollari`, `US-Dollar`, `sterline`, `yen`).
- The original query is always preserved in the search field and shown as typed. Result rows show the normalized expression on their second line.
- Adding a language or unit means adding table entries (`languages.rs`, `units.rs`, `currency.rs`, `websearch/mod.rs` Wikipedia host) plus tests; the parsers do not change. For web search, automatic detection uses the word tables in `languages.rs` for English, Italian and German.

The interface uses a dictionary in `src/i18n/index.tsx` with `en`, `it` and `de` tables. `I18nProvider` wraps the app in `main.tsx`; `useI18n()` exposes `t(key, vars)` and the selected locale. The language is set in `Settings → General`, stored in the app settings database and mirrored to `localStorage` under `lumen.locale` for browser preview. All six settings tabs, panels, toolbar tooltips, empty footer, currency status chips, smart hints, web notices, system command titles, extension metadata and toasts are translated. To add a language, copy the `en` table and translate the values; missing keys fall back to English.

## Calculator, units and currency

Smart results come from deterministic local modules in `src-tauri/src/smart/`; no AI model and no `eval` are used. A query is tried as currency conversion, then unit conversion, then a calculator expression, so a conversion request is never captured by the calculator. Smart results appear in the same list as local results with their own badge and footer hint; `Enter` copies the result to the clipboard.

- **Calculator** — recursive-descent parser with operator precedence, unary signs, parentheses, decimals, `%` (modulo and "percent of"), powers (`^`), constants `pi`, `e`, `tau` and functions `sqrt`, `cbrt`, `abs`, `sin`, `cos`, `tan`, `asin`, `acos`, `atan`, `log`, `ln`, `log2`, `exp`, `round`, `floor`, `ceil`. Trigonometry uses degrees for plain numbers. Division by zero and incomplete input return clear messages such as "Division by zero." or "Incomplete expression."
- **Units** — length, mass, temperature, speed, area, volume, time, data storage, energy and pressure, with SI prefixes, imperial and US units. Temperature uses offsets; other categories use linear factors. Data storage uses decimal KB/MB/GB/TB and binary KiB/MiB/GiB/TiB.
- **Currency** — rates are daily European Central Bank reference rates from Frankfurter v2 (`https://api.frankfurter.dev/v2/rates?base=EUR&providers=ecb`), stored in `currency_rates` with the rate date. Conversions cross-convert through EUR. Rates refresh in the background when the cached copy is older than 24 hours; a failed refresh is retried after 1 hour. Rates older than 36 hours are marked stale. The result and provider line show one of three states: **Current rates**, **Cached rates** (older than 36 hours, or automatic refresh is off) or **Refresh failed — showing cached rates** (with the error text). Offline conversion uses the stored rates. When no stored rate exists for a currency pair, Lumen says so and does not invent a value. The currency result shows the converted amount, the exchange rate, the rate date, the last successful update time and the provider. Settings show status, last update, provider link, an automatic refresh switch and **Refresh now**.
- **Number formats** — `src-tauri/src/smart/numbers.rs` accepts dot and comma decimals and both thousands styles (`1,234.56` and `1.234,56`), and keeps the original query unchanged.

## Startup, tray and global shortcuts

- **Start with Windows** — Settings → General writes or removes the current-user value `Lumen` under `HKCU\Software\Microsoft\Windows\CurrentVersion\Run`, with the quoted executable path and `--autostart`. Launching with `--autostart` always starts hidden in the tray, even when **Start minimized** is off. **Start minimized** also applies to normal launches.
- **Single instance** — a second launch detects the running Lumen, shows the existing window and exits, so shortcuts and the tray icon stay unique.
- **Tray menu** — the tray icon has tooltip `Lumen`; left click opens Lumen. The menu is localized (English, Italian, German) and offers Open Lumen, Open Clipboard History, Settings, Check for Updates and Exit. It is rebuilt when the interface language changes.
- **Shortcuts** — Settings → General records the main shortcut (default `Alt+Space`), an optional Clipboard History shortcut and an optional second toggle shortcut. Registration is all-or-nothing: old shortcuts are unregistered first, a failed registration restores the previous set and returns a clear conflict error. Windows-key combinations and reserved shortcuts (`Alt+Tab`, `Alt+Esc`, `Alt+F4`, `Ctrl+Esc`, `Ctrl+Shift+Esc`, `Ctrl+Alt+Delete`) are rejected; a shortcut needs at least one modifier and one other key. Duplicate Lumen shortcuts are rejected. The clipboard shortcut opens Lumen with Clipboard History; the second toggle shortcut shows or hides Lumen. Shortcuts are persisted and restored on launch, and work while another application is in the foreground.
- **Close and exit** — closing the window (for example `Alt+F4`) hides Lumen by default; General settings can switch **When closing Lumen** to quit. Exit (tray menu or Settings → System → Exit) stops clipboard monitoring, unregisters global shortcuts and removes the tray icon before the process ends.

## System commands

Lumen recognizes system commands in the search bar in English, Italian and German and shows them as a command result with a localized title, description and key hint. Commands use an allowlist and typed Windows APIs; there is no shell, no PowerShell, no arbitrary command execution and no administrator elevation.

| Command | Example queries | Notes |
| --- | --- | --- |
| System information | `system info`, `info sistema`, `systeminfo` | Shows OS, computer name, architecture, CPU count and memory; Enter copies the details. |
| Battery, memory, disk, CPU | `battery`, `memory`, `disk`, `cpu` and localized forms | Read-only information; never opens a terminal. |
| Volume | `volume 50`, `volume up`, `volume down`, `mute`, `unmute` and localized forms | Numeric level must be 0–100; invalid values return a clear message. |
| Power and session | `shutdown`, `restart`, `sleep`, `lock` | Shutdown, restart and sleep open a confirmation dialog focused on Cancel; the backend refuses them without `confirmed = true`. Lock runs without a dialog. |
| Windows tools | `open settings`, `task manager`, `empty recycle bin` and localized forms | Settings and Task Manager open the native Windows apps; Empty Recycle Bin asks for confirmation first. |

Unknown commands, unknown command ids and invalid arguments are rejected by the backend. Destructive commands are never run by typing alone: Enter opens a dialog that names the action and waits for an explicit confirmation.

## Smart Search 2.0

Search understands deterministic natural-language queries in English, Italian and German (for example `PDFs modified yesterday`, `Immagini più grandi di 10 MB`, `Dokumente der letzten Woche`, `Documenti che contengono la parola biodiversità`) and combinable structured filters (`ext:`, `type:`, `size:`, `modified:`, `created:`, `before:`, `after:`, `folder:`, `name:`, `content:`, `hidden:`, `sort:`). Dates use the Windows local timezone; ambiguous numeric dates stay as search terms. Results show compact file metadata (type, size, last modified, location, excerpt, match reason) and can be sorted by relevance, name, date modified or size. Schema version 6 adds `files.created`, `files.hidden`, `files_created_idx`, `files_size_idx` and `file_hashes` additively. The duplicate finder in Settings → Search hashes indexed candidates with SHA-256 asynchronously, caches hashes and invalidates them when content changes, skips configured folders and oversized files, and only offers Open location (never automatic deletion). Full syntax, examples, limits and known limitations are in `docs/SMART_SEARCH.md`.

## Extensions

Extensions are declarative manifests stored in `%APPDATA%\com.lumen.launcher\extensions\<id>\manifest.json`. On first run Lumen copies the bundled example from `extensions/github-explorer` into that folder. A manifest declares identity, version, compatibility (`manifestVersion`, `lumen.minVersion`, `lumen.apiVersion`), explicit narrow permissions (`search:provide`, `commands`, `network:<host>`, `links:<host>`) and contributions (`searchProviders`, `commands`). Lumen validates manifests, rejects unknown permissions and duplicates, and isolates invalid extensions with a visible error while other extensions and the app keep working.

Settings → Extensions lists every extension with icon, name, version, author, status, errors, permissions, commands and providers. Users can install from a local ZIP or folder (path traversal, scripts and executables are blocked), enable, disable, reload, remove with confirmation, approve new permissions after updates, and edit per-extension settings; secrets are stored with Windows DPAPI and never returned to the interface. Bundled extensions include GitHub Explorer (repositories `gh <query>`, users `gh user <query>`, issues `gh issue <query>`, `gh trending`), Developer Tools (`uuid`, `base64 encode/decode`, `url encode/decode`, `sha256`, `json format/validate`), Translator (`translate`/`traduci`/`übersetzen` via MyMemory HTTPS) and Unit Tools (`convert`/`converti`/`umrechnen`). Enabled search providers coexist with native and web results in the Web section; handler results are copied with Enter. No extension code is downloaded or executed. Manifest v2 specification, permissions, developer guide and troubleshooting are in `docs/EXTENSIONS.md`.

## Automatic updates

Lumen uses the official Tauri updater plugin (`tauri-plugin-updater`). Settings → System shows the current version and updater state, checks manually, downloads with progress, verifies the signature and starts the passive NSIS installer; a newer version can be postponed. The tray menu offers Check for Updates. User data stays in `%APPDATA%\com.lumen.launcher` and is preserved by the installer.

The updater is configured in `src-tauri/tauri.conf.json`: it embeds the project's Ed25519 public signing key and reads `https://github.com/truesformis/lumen/releases/latest/download/latest.json`. The private signing key and its password are stored only as GitHub Actions repository secrets (`TAURI_SIGNING_PRIVATE_KEY`, `TAURI_SIGNING_PRIVATE_KEY_PASSWORD`) and are never committed. On each `v*` tag, `.github/workflows/release.yml` runs the frontend build and Rust tests, builds the NSIS installer with `src-tauri/tauri.release.conf.json`, signs the installer, and publishes the GitHub release with the installer, its `.sig` file and `latest.json`. Releases v0.1.0, v0.1.1 and v0.1.2 are published; `latest.json` currently serves version 0.1.2. The backend still reports `not_configured` when no public key or endpoint is configured. Release notes come from `docs/releases/<tag>.md` (simple Markdown): the workflow puts them in the GitHub release body and in the `notes` field of `latest.json`, which Settings → System shows under Release notes. Key management, the manifest format and the release checklist are documented in `docs/UPDATES.md`.

## Privacy

Lumen keeps its file index, clipboard history, usage history and settings on the PC. Data goes online only for web searches, exchange rates, update checks and enabled network extensions. The full policy is in [`PRIVACY.md`](PRIVACY.md) (English, Italian, German).

## License

Lumen is released under the [MIT License](LICENSE). © 2026 Andrea Formisano.

## Roadmap

The following items are planned and are **not implemented yet**:

- Performance improvements.
- More web search providers.
- Extension signing and a marketplace.

## Project Status

Milestone 9 is complete: extension ecosystem with Manifest v2, dedicated Extensions manager, local ZIP/folder installation with security checks and confirmations, extended permissions, DPAPI-backed extension configuration, four bundled extensions (GitHub Explorer, Developer Tools, Translator, Unit Tools), documentation and tests. Milestone 10 is complete: deterministic natural-language search (EN/IT/DE), structured size/date/folder/name/content/hidden filters, localized dates and sizes, metadata and match-reason presentation, sorting, deterministic ranking signals, parsed-query cache and the SHA-256 duplicate finder with cached hashes. All previous features remain in place.

- **Automated checks** — 148 Rust tests pass (`cargo test --lib`), the frontend build (`npm run build`) passes (Vite reports only its chunk-size warning), and `npm run tauri build` produces `src-tauri/target/release/lumen.exe` and the NSIS installer `src-tauri/target/release/bundle/nsis/Lumen_0.1.2_x64-setup.exe` (8,127,859 bytes, about 7.75 MiB). The project has no frontend test runner, and none was added.
- **Live production tests** (release build driven through the WebView2 debugging port, with native Windows window, keyboard, clipboard, registry, DPAPI and process checks, and screen captures on an unlocked Windows 11 desktop):
  - Settings: Windows startup toggle wrote and removed the `HKCU\...\Run` value; theme cycle Dark → Follow system → Light with persistence; interface language Italian, German and English with translated tabs and placeholders; close behavior hide vs quit; reset query on open; result limit; excluded file types (files hidden and restored); fuzzy toggle; usage history; web cache count and Clear cache; version, updater state and extensions; two-step Reset settings restored defaults, removed the startup entry, re-registered `Alt+Space` and applied theme and language.
  - Hotkeys: main shortcut changed to `Ctrl+Alt+L` and displayed in friendly form; old shortcut released and the new shortcut toggled Lumen while another application was in the foreground; `Alt+Space` recorded again through the native capture path (Chromium does not forward Alt+Space to the page), and the Windows window menu no longer opens over the panel; conflict with another process showed a clear error and kept the previous shortcut active; optional Clipboard History and second toggle shortcuts persisted and triggered with another app in the foreground; shortcut state restored after restart; optional shortcut cleared with the Remove button; Windows-key and reserved combinations rejected by validation tests.
  - Startup, close and exit: `--autostart` launched hidden even with Start minimized off; launching a second instance kept one process and showed the existing window; `Alt+F4` quit when close behavior was quit and hid when it was hide; Exit stopped the process cleanly.
  - Tray: the tray helper window is present for the Lumen process and the menu is built in Rust with localized labels; live clicking of the tray icon and menu items was not exercised (see limitations).
  - System commands: English, Italian and German forms recognized with localized titles, badges and hints; invalid volume values rejected (`volume 150`, `volume abc`); backend refused unconfirmed shutdown/restart/sleep/empty recycle bin and unknown ids; volume set/up/down/mute/unmute worked; system info copied to the clipboard; shutdown opened the confirmation dialog focused on Cancel, and Escape and Cancel closed it without executing. Destructive commands were not executed.
  - Extensions: `github-explorer` valid and enabled; `gh tauri` returned live GitHub results merged into the Web section; `gh trending` appeared as an extension command and opened GitHub Trending in the browser; an invalid manifest with `filesystem:all` showed a validation error while the valid extension kept working; disable/enable toggled its results; reload worked after removing the invalid folder.
  - Updates: the System tab shows the current version and updater state; manual update checks report their result; postponing an unknown version returns a clear error.
  - DPAPI: legacy `web.brave_api_key` inserted as plaintext was migrated on launch to `web.brave_api_key_protected` (`dpapi:` blob, plaintext row removed); Windows `ProtectedData.Unprotect` returned the original synthetic key; Remove key deleted it.
  - Persistence: non-default theme, language, close behavior, query behavior, optional shortcuts, result limit, excluded types and ranking settings survived a restart; query retention across hide/show worked.
  - Milestone 7 regressions: a click on the desktop outside Lumen hid it and focus returned to the desktop; clicks inside the empty panel, Settings panel and Clipboard History kept it open; Quick Look opened with Space and closed with Escape; calculator (`125 * 34` → 4250), unit conversion (`10 km to miles` → 6.213712 mi) and live ECB currency (`25 EUR to USD`, current rates) worked; Wikipedia search returned live results; clipboard exclusion skipped copies from an excluded `powershell` owner and captured them after removing the exclusion; startup retention purge removed an expired unpinned entry and kept an expired pinned entry; dark and light screenshots showed the rounded panel with no native white frame after the rounded window region was applied.
- **Known limitations** — Brave live results were not tested because no real API key was available; the DPAPI migration, save, status and remove paths were tested with a synthetic key. A full in-app update install (download, signature verification in the app and passive installer) was not exercised in automated tests; the updater configuration, the published `latest.json` manifest (0.1.2) and the signed release assets were verified. Destructive system commands (shutdown, restart, sleep, lock, empty recycle bin) were tested only for recognition, confirmation/cancel and backend refusal, not executed; Open Settings and Task Manager were not launched live. Live clicking of the tray icon and tray menu items was not exercised; the tray helper window, Rust menu construction and the exit path it calls were verified. The sensitive clipboard format filter is covered by Rust tests only; no real password manager was installed to test exclusion live. The source application is empty when Windows does not report a clipboard owner. Offline currency failure was not re-tested in this milestone.
