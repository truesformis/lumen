# Lumen

A native Windows desktop launcher inspired by macOS Spotlight.

Lumen opens from a global keyboard shortcut, searches installed applications and an indexed set of local files and folders, and acts on the selected result without leaving the keyboard. Everything runs locally on the PC.

## Features

- **Global keyboard shortcut** — press `Alt+Space` to show or hide Lumen from any application.
- **Clean floating panel** — frameless, always-on-top window with rounded corners and a subtle shadow. The gray outer frame and the inset border are gone. The surface is opaque and follows the active theme, so contrast stays readable on any wallpaper in dark and light themes.
- **Close when focus is lost** — Lumen hides when the native Windows window loses focus, for example after a click on the desktop or in another app. Clicks inside Lumen's own panels (Settings, Clipboard History, Quick Look, dialogs, context menu) do not close it. A 450 ms grace period after showing and a modal counter prevent accidental closing during window transitions.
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
- **Quick Look previews** — press `Space` on a selected file or folder to preview it in place. Images, PDF first pages (with zoom), video thumbnails with duration and resolution, audio cards with tags and cover art, text files, Word documents (`.docx`) and folder contents are supported. Press `Esc` to return to the results and `Enter` to open the item normally. Other file types show a clear fallback card with Open and Show in folder. `Space` never opens Quick Look for applications; quick actions for packaged apps hide Show in folder when no real file exists.
- **Smart actions** — right-click any file, folder or application result for a polished, theme-aware context menu with icons, separators, disabled states and full keyboard navigation. Files and folders support Open, Open with… (native Windows picker), Show in folder, Open containing folder, Open terminal in the containing folder, Copy, Cut, Paste, Duplicate, Rename, Create shortcut, Compress to ZIP, Extract ZIP, Copy full path, Copy filename, Properties, Delete to Recycle Bin and Delete permanently. Applications support Launch, Open file location, Copy executable path, Properties and Run as administrator; file actions appear only when the app has a real filesystem target.
- **Keyboard shortcuts** — `Enter` opens or launches, `F2` renames, `Ctrl+C` / `Ctrl+X` / `Ctrl+V` copy, cut and paste selected items, `Delete` moves to the Recycle Bin, `Shift+Delete` permanently deletes after a separate confirmation, `Ctrl+Shift+C` copies the full path, and `Alt+Enter` / `Ctrl+Shift+P` opens properties. Text editing in the search field stays native: `Ctrl+C/X` with a text selection and `Ctrl+V` without files on the clipboard are never intercepted, and `Delete` edits the query unless the caret is at the end. The action bar keeps the common actions one click away, with **More** for the complete menu.
- **Safe file operations** — every action runs in Rust, validates the indexed item and canonical path, restricts destructive changes to indexed roots, protects root folders and never overwrites silently. Rename validates Windows names, keeps the extension by default, supports Unicode and case-only names, and reports collisions. Copy collisions get a unique ` - Copy` name while move collisions fail safely. Deletes always require an explicit dialog that names the item and clearly distinguishes Recycle Bin from permanent deletion; folders require a recursive warning. The SQLite index and filesystem watcher update after each change, and the UI shows progress, success/error toasts and Undo after rename.
- **Native clipboard** — file references use `CF_HDROP` with Explorer's Preferred DropEffect, so items copied or cut in Lumen paste into File Explorer and the other way around; copied paths and filenames use the text clipboard separately. Clipboard History reads these formats without changing them, so file copy, cut and paste keep working.
- **Clipboard History** — open it from the clipboard icon in the search bar, next to Settings. It keeps copied text, images and file references, with search, preview, copy back, pin, delete, clear all and persistence across restarts. Monitoring can be disabled, retention is configurable, applications can be excluded and common password managers are excluded by default. Data stays on the PC and is never uploaded.
- **Calculator** — type an expression directly in the search bar: `125 * 34`, `sqrt(144)`, `15% of 240`, `(25 + 15) / 2`, `2^10`, `sin(30)`, `log(100)`, `calcola 125 per 34`, `quanto fanno 15 percento di 240`, `berechne 125 mal 34` or `calculate 125 times 34`. A local parser handles precedence, parentheses, decimals and common functions without `eval`. Invalid input gets a clear message, and `Enter` copies the result.
- **Unit converter** — 10 categories (length, mass, temperature, speed, area, volume, time, data storage, energy, pressure) with natural-language requests such as `10 km to miles`, `180 cm to feet`, `100 Fahrenheit to Celsius`, `5 kg to pounds`, `2 GB to MB`, `60 mph to km/h`, `converti 10 chilometri in miglia` and `wandle 10 kilometer in meilen um`.
- **Currency converter** — `25 EUR to USD` shows the converted amount, the exchange rate, the rate date, the last update time and the provider. Rates come from the European Central Bank through Frankfurter, refresh once a day and are cached locally for offline use. The status is always visible: **Current rates**, **Cached rates** or **Refresh failed — showing cached rates**. Rates are never invented.
- **Multilingual input** — calculator, unit and currency parsing accept English, Italian and German words and localized decimal separators (comma or dot). The original query is kept as typed.
- **Integrated web search** — real results inside Lumen with title, snippet, domain, favicon, destination URL and an optional thumbnail. Results appear in their own **Web** section, separate from local files and applications. Arrow keys select a result, `Enter` opens it in the default browser and `Esc` closes Lumen. The provider is shown in the section header.
- **Localized interface** — English, Italian and German strings for the new panels, tooltips, footer and notices (`Settings → Search → Interface language`). Some older Search-tab labels are still in English.
- **Local usage history** — launch counts improve ranking and can be cleared in the settings panel.
- **Dark and light themes** — dark, light and follow-system appearance. The theme button cycles Dark → Follow system → Light.
- **Settings panel** — four tabs: Search (index status, reindex, rebuild, indexed folders, excluded folder names, usage history, interface language), Clipboard (monitoring, retention, excluded applications, clear history), Currency (status, last update, provider, automatic refresh, Refresh now) and Web Search (enable switch, provider, API key, language). The empty panel shows the single footer hint `SPACE Preview`.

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

From the repository folder in PowerShell:

```powershell
npm install
npx tauri build --no-bundle
.\src-tauri\target\release\lumen.exe
```

`npx tauri build --no-bundle` creates `src-tauri\target\release\lumen.exe` without an installer. Run `npx tauri build` to also create the NSIS installer.

Lumen starts hidden in the background. Press `Alt+Space` to open it. On first launch it builds the local index in the background, and search works while indexing continues.

## Development

```powershell
npm install                                                # install frontend dependencies
npx tauri dev                                              # run the native app with hot reload
npm run build                                              # type-check and build the frontend (tsc + Vite)
cargo test --lib --manifest-path src-tauri/Cargo.toml      # Rust unit and integration tests
npm run dev                                                # browser-only UI preview (no native features)
```

Lumen stores its index and usage history at `%APPDATA%\com.lumen.launcher\lumen.db`. This file is local machine data and is never part of the repository.

## Architecture

### Frontend (`src/`)

React and TypeScript UI. `App.tsx` coordinates the search bar, grouped results, action bar, dialogs, toasts, the Settings panel and the Clipboard History panel. Local results are grouped into **Applications**, **Files** (files matched by name and folders) and **In Documents** (document body matches). Applications show the original cached icon, publisher and discovery source, an `APP` badge and a distinct style; single click selects an app and double-click launches it, while files keep single-click open and `Space` Quick Look. `features/search/` holds debounced search, highlighting and loading/empty states; `features/smart/` holds the calculator, unit and currency hook (`useSmartSearch`) and its display model; `features/web/` holds debounced web search (`useWebSearch`); `features/clipboard/` holds the Clipboard History panel; `features/actions/` holds the context-aware action model, icon set, context menu, quick action bar, rename and delete dialogs; `hooks/useActionShortcuts.ts` maps context-aware keyboard shortcuts without stealing text editing; `features/settings/` holds the tabbed Settings panel (Search, Clipboard, Currency, Web Search); `features/quicklook/` holds the Quick Look panel, the preview component for each file type and its loading logic; `i18n/` holds the English, Italian and German dictionary and the `I18nProvider` / `useI18n` helpers. `services/` wraps Tauri commands and events, including live refresh when the app catalog, icon cache, clipboard history or currency rates change. Results appear progressively: smart results and web rows render while local rows come from SQLite.

### Rust backend (`src-tauri/src/`)

- `lib.rs`, `window/`, `hotkeys/` — app bootstrap, frameless floating window, window-focus handling (hide on focus loss with a 450 ms show grace period and a modal counter), global `Alt+Space` shortcut and single-instance behaviour.
- `commands/` — typed Tauri commands for search, indexing, applications, file actions, Quick Look previews, clipboard history, calculator/conversions and web search.
- `smart/` — deterministic input parsing and evaluation: calculator parser and evaluator (no `eval`), unit converter with categories, multilingual keywords and number formats, currency converter with local rate cache and background refresh. `smart/mod.rs` routes a query to currency, units or calculator in that order.
- `clipboard/` — clipboard history store: capture loop, dedupe, retention purge, search, pin, delete, clear, settings and application exclusion.
- `websearch/` — web search providers (Wikipedia REST default, Brave Search API optional), language detection, result parsing, request throttling and caching.
- `fileops/` — dedicated safe file-operation module: index-root validation, rename, copy/cut/paste, duplicate, shortcut, ZIP compress/extract, Recycle Bin and permanent delete, shell reveal/open-with/terminal/properties and clipboard file references, plus index/watcher synchronization.
- `search/` — query parser (terms, quoted phrases and filters), candidate retrieval from SQLite FTS5 for names and contents, excerpt generation, the pure ranking module and fuzzy matching, application scoring and the static alias table (`search/aliases.rs`), kept separate from SQLite.
- `database/` — SQLite schema, migrations and repository helpers, including the content rows and FTS5 triggers.
- `indexing/` — background index worker, directory scanner, filesystem watcher (`notify`, debounced), application discovery and the asynchronous content extraction worker (`indexing/content.rs`). `indexing/applications/` holds Start Menu shortcut discovery, registry discovery, packaged app enumeration, built-in Windows tools, merge/deduplication rules and the background icon worker.
- `quicklook/` — Quick Look preview builders for images, PDF, video, audio, text, DOCX and folders, with a bounded in-memory cache, request cancellation and Windows shell thumbnail extraction. Quick Look accepts only files and folders that are already in the index. Content extraction reuses its text decoder, DOCX paragraph parser and canonical-path root checks.
- `system/` — Windows shell helpers: native application launching (`app_support.rs`: `.lnk` reading and creation, target validation, `CreateProcessW`, packaged activation, validated `ms-*` protocols), `CF_HDROP` file clipboard and text clipboard, clipboard capture (`clipboard_history.rs`: text, DIB-to-PNG images, file lists, owner process name, sensitive-format detection), a small WinHTTP GET client (`http.rs`), properties dialog, Open With, terminal, Recycle Bin, folder picker and shell icon extraction.

### Database

SQLite in WAL mode with two connections (reader and writer). Tables: `meta`, `apps`, `roots`, `root_state`, `exclusions`, `files`, `files_fts` (FTS5 trigram on file names, kept in sync by triggers), `file_content` (bounded plain text per file id with status, size, modification time and character count), `content_fts` (FTS5 `unicode61` index over `file_content.body`, external content, kept in sync by triggers) and `usage`. A trigger on `files` deletes the matching `file_content` row whenever a file row is deleted, so the content index follows deletes, root removals and rebuilds. Schema version 3 adds the content tables additively. Schema version 4 extends the existing `apps` table additively with `discovery_source`, `publisher`, `install_location`, `app_identifier`, `launch_kind`, `aliases` (JSON), `icon_source`, `icon_checked_at` and `last_discovered_at`; existing rows are preserved and backfilled, and the file and content indexes are untouched. Schema version 5 adds four tables: `clipboard_entries` (kind, text, file paths, PNG image, dimensions, preview, byte size, content hash, source app, pinned flag, timestamps), `app_settings` (key/value settings for clipboard, currency and web search), `currency_rates` (quote, rate, rate date; base EUR) and `web_search_cache` (cache key, provider, language, query, results JSON, fetch time). These migrations are additive: files, content, application catalog, usage history, roots and exclusions are kept. Existing databases keep their files, index and usage history, and missing content is backfilled in the background after upgrade. The database is created at runtime and is not committed.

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
| Brave Search (optional) | Paid plan: **$5 per 1,000 requests**. Every plan includes **$5 of free credit each month** (about 1,000 searches). A credit card is required to activate the plan. | Required (stored locally) | Official Brave Search API (`api.search.brave.com/res/v1/web/search`), returns title, snippet, domain, favicon and thumbnail when available. |

Wikipedia needs no account, key or payment. Brave is optional and the default provider is Wikipedia. To use Brave: create an account and subscribe to a plan at `https://api-dashboard.search.brave.com/register` (credit card required), copy the API key, then open `Settings → Web Search`, choose **Brave Search**, paste the key and press **Save key**. The key is stored only in the local SQLite database (`app_settings`, key `web.brave_api_key`), never enters the repository or logs, and is never sent back to the interface; the settings tab only shows that a key is saved. **Remove key** deletes it. If Brave is selected without a key, a notice with an **Open web settings** button is shown and no request is made. The same notice pattern appears when web search is off or when the provider request fails. With a stored key, the key is sent to Brave in the `X-Subscription-Token` header on each search request. Brave live results were not tested because no real API key was available; the "needs key" notice and the key save/remove flow were tested live.

### Caching and rate limits

- The frontend waits 480 ms after the last keystroke before requesting web results, so typing does not send a request per character.
- The backend caches results in `web_search_cache` for 10 minutes per provider, language and normalized query; a repeat query shows **Wikipedia · cached** (or **Brave Search · cached**) and makes no network request. When a refresh fails, a cached copy up to 7 days old is still shown and marked as cached.
- Requests to the same provider are spaced at least 650 ms apart, at most 6 results are requested, and no HTML scraping is used. Results are never fabricated.

The section header shows the provider name and `cached` when the result came from cache. Queries are not translated; when language is set to Automatic, common words in English, Italian and German pick the Wikipedia edition.

## Multilingual input and interface language

The deterministic parsers accept English, Italian and German. Language tables live in `src-tauri/src/smart/languages.rs`:

- Calculator words: prefixes `calculate`, `calcola`, `berechne`, `rechne`, `quanto fa` / `quanto fanno`, `what is`, `how much is`, `was ist`; spoken operators `plus`, `minus`, `times`, `divided by`, `per`, `diviso per`, `mal`, `geteilt durch`, `hoch`; percent phrases `percent of`, `percento di`, `prozent von` and `% of` forms.
- Conversion words: verbs `convert`, `converti`, `convertire`, `wandle`, `rechne`, `konvertiere`, `umrechnen`, `how many`, `quanti`, connectors `to`, `in`, `into`, `as`, `a`, the trailing German `um`, and unit names in all three languages (`km` / `kilometers` / `kilometer` / `chilometri`, `miles` / `meilen` / `miglia`, `pounds` / `pfund` / `libbre`, `Fahrenheit`, `Celsius`, and so on).
- Currency words use the same connectors with currency names and ISO codes in all three languages (`euro`, `dollari`, `US-Dollar`, `sterline`, `yen`).
- The original query is always preserved in the search field and shown as typed. Result rows show the normalized expression on their second line.
- Adding a language or unit means adding table entries (`languages.rs`, `units.rs`, `currency.rs`, `websearch/mod.rs` Wikipedia host) plus tests; the parsers do not change. For web search, automatic detection uses the word tables in `languages.rs` for English, Italian and German.

The interface uses a small dictionary in `src/i18n/index.tsx` with `en`, `it` and `de` tables. `I18nProvider` wraps the app in `main.tsx`; `useI18n()` exposes `t(key, vars)` and the selected locale. The choice is stored in `localStorage` under `lumen.locale` and is available in `Settings → Search → Interface language`. The new panels (Clipboard History, Clipboard, Currency and Web Search settings tabs), toolbar tooltips, empty footer, currency status chips, smart hints and web notices are translated. Older Search-tab labels and legacy dialogs stay in English for now. To add a language, copy the `en` table and translate the values; missing keys fall back to English.

## Calculator, units and currency

Smart results come from deterministic local modules in `src-tauri/src/smart/`; no AI model and no `eval` are used. A query is tried as currency conversion, then unit conversion, then a calculator expression, so a conversion request is never captured by the calculator. Smart results appear in the same list as local results with their own badge and footer hint; `Enter` copies the result to the clipboard.

- **Calculator** — recursive-descent parser with operator precedence, unary signs, parentheses, decimals, `%` (modulo and "percent of"), powers (`^`), constants `pi`, `e`, `tau` and functions `sqrt`, `cbrt`, `abs`, `sin`, `cos`, `tan`, `asin`, `acos`, `atan`, `log`, `ln`, `log2`, `exp`, `round`, `floor`, `ceil`. Trigonometry uses degrees for plain numbers. Division by zero and incomplete input return clear messages such as "Division by zero." or "Incomplete expression."
- **Units** — length, mass, temperature, speed, area, volume, time, data storage, energy and pressure, with SI prefixes, imperial and US units. Temperature uses offsets; other categories use linear factors. Data storage uses decimal KB/MB/GB/TB and binary KiB/MiB/GiB/TiB.
- **Currency** — rates are daily European Central Bank reference rates from Frankfurter v2 (`https://api.frankfurter.dev/v2/rates?base=EUR&providers=ecb`), stored in `currency_rates` with the rate date. Conversions cross-convert through EUR. Rates refresh in the background when the cached copy is older than 24 hours; a failed refresh is retried after 1 hour. Rates older than 36 hours are marked stale. The result and provider line show one of three states: **Current rates**, **Cached rates** (older than 36 hours, or automatic refresh is off) or **Refresh failed — showing cached rates** (with the error text). Offline conversion uses the stored rates. When no stored rate exists for a currency pair, Lumen says so and does not invent a value. The currency result shows the converted amount, the exchange rate, the rate date, the last successful update time and the provider. Settings show status, last update, provider link, an automatic refresh switch and **Refresh now**.
- **Number formats** — `src-tauri/src/smart/numbers.rs` accepts dot and comma decimals and both thousands styles (`1,234.56` and `1.234,56`), and keeps the original query unchanged.

## Roadmap

The following items are planned and are **not implemented yet**:

- Performance improvements.
- More web search providers and more interface translations (some older Search-tab labels are still English).

## Project Status

Milestone 7 is complete: UI refinement and productivity features are added on top of all Milestone 6 behaviour (search, Quick Look, Smart Actions, application launching, full-text search).

- **Automated checks** — 98 Rust tests pass (`cargo test --lib`), the frontend build (`npm run build`) passes, and `npm run tauri build` produces `src-tauri/target/release/lumen.exe` and the NSIS installer `src-tauri/target/release/bundle/nsis/Lumen_0.1.0_x64-setup.exe` (6.31 MiB). The project has no frontend test runner, and none was added.
- **Live production tests** (release build driven through the WebView2 debugging port, with native Windows clipboard and process checks and window captures): clean floating dark and light panel with rounded corners, no gray frame, toolbar order Clipboard / Settings / Theme and the footer `SPACE Preview`; theme cycle Dark → Follow system → Light → Dark; calculator (`125 * 34`, `sqrt(144)`, `15% of 240`, `(25 + 15) / 2`, `2^10`, `sin(30)`, `log(100)`, Italian, German and English word forms, invalid input and division by zero, Enter copies with a toast); unit conversions (length, temperature, mass, data storage, speed; English, Italian and German inputs); currency (`25 EUR to USD`, Italian and German forms, `100 GBP to JPY`, real ECB rates fetched, `Current rates`; `Cached rates` and `Refresh failed — showing cached rates` simulated by changing stored timestamps and error, then recovered with Refresh now); Wikipedia web search in English, Italian and German, cached repeat query, notice when web search is off, notice when Brave has no key, key save/remove, Enter on a web result opened the default browser with the Wikipedia page and hid Lumen; Clipboard History capture of text, image and files, filter, previews, copy back (text, image and file list verified natively), pin, delete, clear all, persistence after restart, monitoring toggle, excluded application skip and un-exclude (using a clipboard-owning PowerShell window); settings tabs Search, Clipboard, Currency, Web Search; interface language English, Italian and German; regressions Quick Look (`Space`, then `Esc`), `Ctrl+Shift+C` full path copy, `Ctrl+C` file copy on `CF_HDROP`, Notepad launch and full-text results in the In Documents section.
- **Known limitations** — the test Windows session was locked, so click-outside-to-close (native window blur), focus transitions and accidental-closing protection could not be exercised on a real desktop; the code path is implemented with native focus events, a 450 ms grace period and a modal counter, and should be confirmed on an unlocked desktop. The native window shadow and Windows 11 corner rendering were not visible in captures of the locked desktop; the panel content was checked in dark and light themes. Brave live results were not tested because no paid API key was available. The sensitive clipboard format filter is covered by Rust tests only; no real password manager was installed to test exclusion live. The source application is empty when Windows does not report a clipboard owner. Offline currency failure was simulated with stored state, not by disconnecting the network. The background expiry purge and the Brave error path for a rejected key were not observed live. The Brave API key is stored in the local SQLite database without extra encryption.
