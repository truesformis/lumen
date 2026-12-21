# Smart Search 2.0

Lumen's search understands short natural-language queries in **English, Italian and German** and a set of structured filters. Parsing is deterministic (tables, dates and arithmetic in Rust); there is no AI/LLM dependency and no network request is made. The original query is always preserved in `ParsedQuery::raw` and in the search box.

## Natural language

| Goal | English | Italian | German |
| --- | --- | --- | --- |
| Modified yesterday | `PDFs modified yesterday` | `PDF modificati ieri` | `PDFs von gestern` |
| Larger than 10 MB | `Images larger than 10 MB` | `Immagini più grandi di 10 MB` | `Bilder größer als 10 MB` |
| Created last week | `Documents created last week` | `Documenti creati la settimana scorsa` | `Dokumente der letzten Woche` |
| Excel in Downloads | `Excel files in Downloads` | `File di Excel nella cartella Download` | `Excel-Dateien in Downloads` |
| Videos from 2025 | `Videos from 2025` | `Video del 2025` | `Videos von 2025` |
| Last 7 days | `Files modified in the last 7 days` | `File modificati negli ultimi 7 giorni` | `Dateien der letzten 7 Tage` |
| Content | `Documents that contain the word biodiversity` | `Documenti che contengono la parola biodiversità` | `Dokumente mit dem Wort Biodiversität` |
| Hidden | `hidden files` | `file nascosti` | `versteckte Dateien` |
| Sort | `sort by size` | `ordina per dimensione` | `sortiere nach datum` |

Natural-language type words (`images`/`immagini`/`bilder`, `documents`/`documenti`/`dokumente`, `videos`, `excel`, `pdfs`, …) and file words (`files`/`file`/`dateien`) are consumed by the parser, so they do not become filename terms. Folder names after `in`/`nella`/`im` map to the indexed roots (Downloads, Documents, Desktop, Pictures, Music, Videos). Size words accept `KB`, `MB`, `GB`, `TB` (binary 1024-based units, same as the UI) and localized decimals such as `1,5 MB` or `1.5 MB`. Sizes compare strictly for "larger/smaller than" (a 10 MB file is not larger than 10 MB) and inclusively for "between" and "exact size".

## Structured filters

All filters can be combined with each other and with search terms, and they apply to both filename and full-text results.

| Filter | Syntax | Notes |
| --- | --- | --- |
| Extension | `ext:pdf`, `ext:jpg,png`, or bare `pdf`, `docx`, `mp4`, … | aliases expand (`doc` → doc/docx/odt/rtf, `xls` → xls/xlsx/csv/ods) |
| Type | `type:image`, `type:video`, `type:audio`, `type:document`, `type:archive`, `type:pdf`, `type:folder`, `type:app` | |
| Size | `size:>10mb`, `size:<5mb`, `size:>=1gb`, `size:<=500kb`, `size:=2048kb`, `size:5mb..10mb` | units b/kb/mb/gb/tb, decimals `1,5gb` |
| Modified | `modified:today`, `yesterday`, `last7d`, `last30d`, `thisweek`, `lastweek`, `thismonth`, `lastmonth`, `YYYY-MM-DD`, `>YYYY-MM-DD`, `<YYYY-MM-DD`, `A..B` | local timezone |
| Created | `created:<same values as modified>` | local timezone |
| Before / after | `before:YYYY-MM-DD`, `after:YYYY-MM-DD` | on modification time |
| Folder | `folder:downloads`, `folder:documents`, `folder:C:\Projects` | root alias or path fragment |
| Filename | `name:report`, `filename:budget` | substring on the file name |
| Content | `content:budget`, or natural language "contains …" | full-text body only |
| Hidden | `hidden:true`, `hidden:false` | requires the Windows hidden attribute from the index |
| Sort | `sort:relevance`, `sort:name`, `sort:date`, `sort:size` | also natural language |

A bare extension word (`pdf biology`) still works as before.

## Dates and timezone

Dates use the user's Windows local timezone (converted through the Windows time-zone API, including daylight saving). Relative expressions are converted to concrete Unix-second bounds at parse time:

- `today` / `yesterday`: local midnight to next local midnight.
- `last N days`: now minus N × 24 hours up to now.
- `this week` / `last week`: Monday 00:00 to next Monday 00:00 (ISO weeks).
- `this month` / `last month`: first day 00:00 to first day of the next month 00:00.
- `from 2025` / `del 2025` / `von 2025`: 1 January 00:00 to 1 January of the next year.
- Specific ISO dates (`2026-01-01`): that whole local day.
- `after DATE`: from the next local midnight (strictly after that date); `before DATE`: up to that date's midnight (strictly before).
- Ranges: inclusive of both local days.

Ambiguous expressions such as `03/04/2026` are **not** guessed; they stay as ordinary search terms. Only unambiguous ISO dates (`YYYY-MM-DD`) and explicit relative words are interpreted.

## Results, sorting and ranking

Local results show compact metadata: file type, size, last modified date, location, path, a short content excerpt and a localized "why it matched" badge (`Exact name`, `Name prefix`, `Name token`, `Name`, `Folder`, `Content`, `Filter`, `App`). Sorting can be Relevance (default), Name, Date modified or Size, via `sort:` or the natural-language sort phrases; explicit sorts order results inside the existing Applications / Files / In Documents sections.

Ranking remains deterministic. Existing application ranking is unchanged. File scoring keeps the previous signals plus:

- exact filename, prefix, token and folder matches are distinguished and surfaced as match reasons;
- recency gets a boost when the query uses filters or has no terms;
- a small uniform file-type boost applies when the query names file types;
- full-text matches stay in a separate lower-priority tier and respect all metadata filters.

## Duplicate finder

Settings → Search → **Duplicate file finder** hashes candidate files with SHA-256 (Windows CNG). It never relies on names or sizes alone:

- Candidates come from the SQLite index, so no synchronous disk scan happens while typing. The scan runs on a background worker (`spawn_blocking`) and reads only files whose size is shared by at least two indexed files; empty files are ignored.
- The result shows groups with each file's path, size and modification date and an **Open location** button. Lumen never deletes anything automatically.
- Hashes are cached in `file_hashes` keyed by file id with size and modification time. The repository deletes a cache row whenever the indexed size/mtime changes or a file is replaced/removed, and each scan re-checks the on-disk size and mtime before trusting a cached hash. A file modified on disk therefore gets hashed again.
- Limits: at most 4000 files and 8 GiB are hashed per scan; files larger than the configured cap (64 MB–1024 MB, default 1024 MB) are skipped; files above 1 GiB are never hashed. Scans stop at the limit and show a notice.
- Folders added under **Folders excluded from duplicate scans** are skipped by normalized path prefix; missing or unreadable files are counted as skipped. The size cap is configurable in the same section.

## Performance

- Parsing is a single linear token pass with small static tables; the latest parsed query is cached for the current minute so relative dates stay stable inside the debounce window.
- Search uses the existing SQLite indexes and FTS5 (`files_fts` for names, `content_fts` for bodies). Schema version 6 adds `files.created`, `files.hidden`, `files_created_idx`, `files_size_idx` and the `file_hashes` table additively; `files.created` is backfilled from `modified` on existing databases. Existing files, content, applications, usage and settings are preserved.
- Index consistency after rename, copy, move and delete is unchanged: all mutations go through the repository/scanner, which update `files`, FTS triggers and drop stale `file_hashes` rows. Content change invalidation is covered by the repository and duplicate tests.
- No disk walk is started while typing; only duplicate scans and content indexing read file bodies, on background workers.

## Known limitations

- Natural-language parsing is dictionary/pattern based: it covers the documented EN/IT/DE terms and examples, not arbitrary grammar.
- Non-ISO numeric dates (`03/04/2026`, `4.3.2026`) are intentionally left as terms.
- `hidden` and `created` reflect what the indexer stored: `created` falls back to `modified` on databases migrated from schema v5, and hidden files are only found if they were indexed (hidden system folders are not scanned).
- "Last N months" uses calendar months; "last N weeks" uses N × 7 days.
- Duplicate scanning only covers files already in the index, is capped per scan, and groups by the first digest found; it is a user-triggered action, not a continuous watcher.
