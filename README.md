# Lumen

A native Windows desktop launcher inspired by macOS Spotlight.

Lumen opens from a global keyboard shortcut, searches installed applications and an indexed set of local files and folders, and acts on the selected result without leaving the keyboard. Everything runs locally on the PC.

## Features

- **Global keyboard shortcut** — press `Alt+Space` to show or hide Lumen from any application.
- **Native Windows floating window** — frameless, always-on-top panel with rounded corners and a native shadow.
- **Acrylic transparency** — native Windows acrylic backdrop that follows the active theme.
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
- **Native clipboard** — file references use `CF_HDROP` with Explorer's Preferred DropEffect, so items copied or cut in Lumen paste into File Explorer and the other way around; copied paths and filenames use the text clipboard separately.
- **Local usage history** — launch counts improve ranking and can be cleared in the settings panel.
- **Web search shortcuts** — Google, YouTube, Wikipedia and GitHub rows for the current query.
- **Dark and light themes** — dark, light and follow-system appearance.
- **Settings panel** — index status, reindex, rebuild, indexed folders, excluded folder names and usage history.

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

React and TypeScript UI. `App.tsx` coordinates the search bar, grouped results, action bar, dialogs, toasts and the settings panel. Local results are grouped into **Applications**, **Files** (files matched by name and folders) and **In Documents** (document body matches). Applications show the original cached icon, publisher and discovery source, an `APP` badge and a distinct style; single click selects an app and double-click launches it, while files keep single-click open and `Space` Quick Look. `features/search/` holds debounced search, highlighting and loading/empty states; `features/actions/` holds the context-aware action model, icon set, context menu, quick action bar, rename and delete dialogs; `hooks/useActionShortcuts.ts` maps context-aware keyboard shortcuts without stealing text editing; `features/settings/` holds index and history settings; `features/quicklook/` holds the Quick Look panel, the preview component for each file type and its loading logic. `services/` wraps Tauri commands and events, including live refresh when the app catalog or icon cache changes. Results appear progressively: web rows render immediately while local rows come from SQLite.

### Rust backend (`src-tauri/src/`)

- `lib.rs`, `window/`, `hotkeys/` — app bootstrap, frameless acrylic window, global `Alt+Space` shortcut and single-instance behaviour.
- `commands/` — typed Tauri commands for search, indexing, applications, file actions and Quick Look previews.
- `fileops/` — dedicated safe file-operation module: index-root validation, rename, copy/cut/paste, duplicate, shortcut, ZIP compress/extract, Recycle Bin and permanent delete, shell reveal/open-with/terminal/properties and clipboard file references, plus index/watcher synchronization.
- `search/` — query parser (terms, quoted phrases and filters), candidate retrieval from SQLite FTS5 for names and contents, excerpt generation, the pure ranking module and fuzzy matching, application scoring and the static alias table (`search/aliases.rs`), kept separate from SQLite.
- `database/` — SQLite schema, migrations and repository helpers, including the content rows and FTS5 triggers.
- `indexing/` — background index worker, directory scanner, filesystem watcher (`notify`, debounced), application discovery and the asynchronous content extraction worker (`indexing/content.rs`). `indexing/applications/` holds Start Menu shortcut discovery, registry discovery, packaged app enumeration, built-in Windows tools, merge/deduplication rules and the background icon worker.
- `quicklook/` — Quick Look preview builders for images, PDF, video, audio, text, DOCX and folders, with a bounded in-memory cache, request cancellation and Windows shell thumbnail extraction. Quick Look accepts only files and folders that are already in the index. Content extraction reuses its text decoder, DOCX paragraph parser and canonical-path root checks.
- `system/` — Windows shell helpers: native application launching (`app_support.rs`: `.lnk` reading and creation, target validation, `CreateProcessW`, packaged activation, validated `ms-*` protocols), `CF_HDROP` file clipboard and text clipboard, properties dialog, Open With, terminal, Recycle Bin, folder picker and shell icon extraction.

### Database

SQLite in WAL mode with two connections (reader and writer). Tables: `meta`, `apps`, `roots`, `root_state`, `exclusions`, `files`, `files_fts` (FTS5 trigram on file names, kept in sync by triggers), `file_content` (bounded plain text per file id with status, size, modification time and character count), `content_fts` (FTS5 `unicode61` index over `file_content.body`, external content, kept in sync by triggers) and `usage`. A trigger on `files` deletes the matching `file_content` row whenever a file row is deleted, so the content index follows deletes, root removals and rebuilds. Schema version 3 adds the content tables additively. Schema version 4 extends the existing `apps` table additively with `discovery_source`, `publisher`, `install_location`, `app_identifier`, `launch_kind`, `aliases` (JSON), `icon_source`, `icon_checked_at` and `last_discovered_at`; existing rows are preserved and backfilled, and the file and content indexes are untouched. Existing databases keep their files, index and usage history, and missing content is backfilled in the background after upgrade. The database is created at runtime and is not committed.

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

## Roadmap

The following features are planned and are **not implemented yet**:

- Clipboard history.
- Performance improvements.

## Project Status

Milestone 6 is complete: file, folder and application results can be managed directly in Lumen. Results show a context-aware action bar with a **More** menu, and right-clicking opens a theme-aware context menu with icons, separators, disabled items, clamped positioning and full keyboard navigation (`Home`, `End`, arrows, `Enter`, `Esc`). Files and folders support Open, Open with…, Show in folder, Open containing folder, Open terminal, Copy, Cut, Paste, Duplicate, Rename, Create shortcut, Compress to ZIP, Extract ZIP, Copy full path, Copy filename, Properties, Delete to Recycle Bin and Delete permanently. Applications support Launch, Run as administrator, Open file location, Copy executable path and Properties when the catalog has a real filesystem target; packaged Store apps without one show only Launch. Shortcuts (`Enter`, `F2`, `Ctrl+C/X/V`, `Delete`, `Shift+Delete`, `Ctrl+Shift+C`, `Alt+Enter`, `Ctrl+Shift+P`) stay out of the way of text editing. Every filesystem change is validated in Rust against the SQLite index and canonical indexed roots, protects root folders, never overwrites silently, and updates SQLite and the filesystem watcher immediately. Rename validates Windows names, keeps the extension and offers Undo; deletion always asks for confirmation with the filename and separates Recycle Bin from permanent deletion. All 53 automated tests pass (`cargo test --lib`), the frontend build (`npm run build`) passes, and `npm run tauri build` produces `src-tauri/target/release/lumen.exe` and the NSIS installer `src-tauri/target/release/bundle/nsis/Lumen_0.1.0_x64-setup.exe` (6.18 MiB). On the test Windows 11 machine the production build was tested with real files: filename and full-text search, Quick Look, application launch (Notepad) and the application menus for Notepad and Visual Studio Code, copy and paste, cut and move, rename with collision error and Undo, Recycle Bin deletion (item confirmed in the real Recycle Bin, the Recycle Bin dialog and toast shown), permanent deletion (file absent from the Recycle Bin), Copy full path via menu and shortcut (clipboard text verified), the app executable path shortcut, Open terminal (Windows Terminal started in the target folder), Properties, Open with, Show in folder, Duplicate, Compress to ZIP and Extract ZIP (all verified on disk and in the refreshed results), context menu with mouse and keyboard, light and dark themes, and opening a web search result in the default browser. Issues found during these tests were fixed: `Esc` now closes a rename/delete dialog even after a failed request moved focus out of it; long result lists scroll inside the panel so the action bar and toasts stay visible; web results open in the browser instead of being checked as file paths. Known limitations: in-app Undo is offered for rename only (deleted items are restored from the Windows Recycle Bin); permanent deletion cannot be undone; pasted copies get a unique ` - Copy` name while move collisions fail with a message; Extract ZIP and Compress to ZIP handle standard ZIP archives only.
