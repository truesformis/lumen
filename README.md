# Lumen

A native Windows desktop launcher inspired by macOS Spotlight.

Lumen opens from a global keyboard shortcut, searches installed applications and an indexed set of local files and folders, and acts on the selected result without leaving the keyboard. Everything runs locally on the PC.

## Features

- **Global keyboard shortcut** — press `Alt+Space` to show or hide Lumen from any application.
- **Native Windows floating window** — frameless, always-on-top panel with rounded corners and a native shadow.
- **Acrylic transparency** — native Windows acrylic backdrop that follows the active theme.
- **Application search** — discovers Start Menu shortcuts, registry App Paths and essential Windows tools, with real shell icons.
- **File and folder indexing** — indexes Desktop, Documents, Downloads, Pictures, Music and Videos, plus folders you add.
- **SQLite FTS5 search** — persistent SQLite index with an FTS5 trigram index on file names and an FTS5 full-text index on document contents.
- **Full-text content search** — finds words and phrases inside TXT, Markdown, LOG, CSV, JSON, XML, YAML, Word (`.docx`) and PDF documents. Content hits appear in their own **In Documents** section with a short excerpt, highlighted matching words and a `Content` badge, while filename matches stay first.
- **Fuzzy matching** — tolerates typos and abbreviations (for example `notpad` finds Notepad).
- **Intelligent ranking** — exact, prefix, partial and fuzzy matches, with usage frequency and recency boosts.
- **Query filters** — `pdf biology`, `jpg island`, `type:image`, `ext:docx`, `folder:downloads`, `recent:apps`, `recent:files`, `recent:modified`. Filters apply to filename and content matches alike.
- **Quick Look previews** — press `Space` on a selected file or folder to preview it in place. Images, PDF first pages (with zoom), video thumbnails with duration and resolution, audio cards with tags and cover art, text files, Word documents (`.docx`) and folder contents are supported. Press `Esc` to return to the results and `Enter` to open the item normally. Other file types show a clear fallback card with Open and Show in folder.
- **File management actions** — open, show in folder, copy path, copy file, rename and delete to the Recycle Bin (with confirmation). Applications can be opened, run as administrator and located on disk.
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

React and TypeScript UI. `App.tsx` coordinates the search bar, grouped results, action bar, dialogs, toasts and the settings panel. `features/search/` holds debounced search, highlighting and loading/empty states; `features/actions/` holds quick actions and the rename/delete dialogs; `features/settings/` holds index and history settings; `features/quicklook/` holds the Quick Look panel, the preview component for each file type and its loading logic. `services/` wraps Tauri commands and events. Results appear progressively: web rows render immediately while local rows come from SQLite.

### Rust backend (`src-tauri/src/`)

- `lib.rs`, `window/`, `hotkeys/` — app bootstrap, frameless acrylic window, global `Alt+Space` shortcut and single-instance behaviour.
- `commands/` — Tauri commands for search, indexing, applications, file actions and Quick Look previews.
- `search/` — query parser (terms, quoted phrases and filters), candidate retrieval from SQLite FTS5 for names and contents, excerpt generation, the pure ranking module and fuzzy matching, kept separate from SQLite.
- `database/` — SQLite schema, migrations and repository helpers, including the content rows and FTS5 triggers.
- `indexing/` — background index worker, directory scanner, filesystem watcher (`notify`, debounced), application discovery and icon extraction, plus the asynchronous content extraction worker (`indexing/content.rs`).
- `quicklook/` — Quick Look preview builders for images, PDF, video, audio, text, DOCX and folders, with a bounded in-memory cache, request cancellation and Windows shell thumbnail extraction. Quick Look accepts only files and folders that are already in the index. Content extraction reuses its text decoder, DOCX paragraph parser and canonical-path root checks.
- `system/` — Windows shell helpers: launching, clipboard, Recycle Bin, folder picker and icon extraction.

### Database

SQLite in WAL mode with two connections (reader and writer). Tables: `meta`, `apps`, `roots`, `root_state`, `exclusions`, `files`, `files_fts` (FTS5 trigram on file names, kept in sync by triggers), `file_content` (bounded plain text per file id with status, size, modification time and character count), `content_fts` (FTS5 `unicode61` index over `file_content.body`, external content, kept in sync by triggers) and `usage`. A trigger on `files` deletes the matching `file_content` row whenever a file row is deleted, so the content index follows deletes, root removals and rebuilds. Schema version 3 adds the content tables additively: existing databases keep their files, index and usage history, and missing content is backfilled in the background after upgrade. The database is created at runtime and is not committed.

### Indexing

The background worker scans only the configured roots (default: Desktop, Documents, Downloads, Pictures, Music, Videos) and skips system and build folders such as `Windows`, `Program Files`, `AppData`, `node_modules`, `.git` and `target`. Live changes are captured by the filesystem watcher. A background reconciliation at startup catches changes made while Lumen was closed. Scans run at below-normal priority and can be cancelled, re-run or rebuilt from the settings panel. Renames keep the database row and usage history; deletes remove the item from the index.

Content extraction runs on its own worker thread (`indexing/content.rs`), never during a search and never on the UI thread. TXT, MD, LOG, CSV, JSON, XML and YAML are decoded as plain text; DOCX reads `word/document.xml` through the same parser as Quick Look; PDF text is extracted with the existing `hayro` interpreter (first 200 pages). Only files already in the index whose canonical path is inside a configured root are extracted. A document is skipped when its size and modification time match the stored content row, so unchanged files are not read again; renames and moves keep the content because rows are keyed by file id. Limits: plain text 8 MB, PDF 40 MB and 200 pages, DOCX XML 8 MB and 20,000 paragraphs, and 512K characters stored per document (longer text is truncated). Empty, encrypted, corrupt, oversized and unreadable documents store a status and are not retried until the file changes. There is no OCR, and unsupported formats keep filename-only search.

### Full-text search

Interactive search never opens document files: it queries SQLite only. Each word uses FTS5 prefix matching (`"climate"*`) and every word must match; quoted phrases (`"climate change"`) require the words next to each other, in order. Content candidates are ranked by BM25 with a small exact-phrase bonus plus usage and recency boosts, and only the best four are shown. Even the strongest content score stays below the weakest filename tier, so filename matches rank first, and a file that already matched by name is not repeated as a content hit. Excerpts come from the FTS5 `snippet()` around the best match, are collapsed to plain text and capped at 240 characters, so full documents never reach the frontend. Results from document contents appear in the **In Documents** section with a `Content` badge; Quick Look, keyboard navigation and themes work on them like on any other file result.

## Roadmap

The following features are planned and are **not implemented yet**:

- Clipboard history.
- Advanced actions.
- Performance improvements.

## Project Status

Milestone 4 is complete: Lumen finds documents through their contents as well as by filename. Full-text search covers TXT, Markdown, LOG, CSV, JSON, XML, YAML, DOCX and PDF, keeps the content index in sync with the file index (add, update, rename, delete), shows short highlighted excerpts in an **In Documents** section and keeps filename matches ahead of content matches. All 36 automated tests pass, the frontend build and the Windows production build (with NSIS installer) succeed, and the native app was tested with representative TXT, Markdown, DOCX and PDF documents, including live changes through the filesystem watcher.
