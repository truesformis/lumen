# File Upload — OWASP Cheat Sheet digest

Source: https://cheatsheetseries.owasp.org/cheatsheets/File_Upload_Cheat_Sheet.html
Upstream: https://github.com/OWASP/CheatSheetSeries/blob/master/cheatsheets/File_Upload_Cheat_Sheet.md
License: CC BY-SA 4.0 (OWASP Cheat Sheet Series). Digest, not the full text.
Retrieved: 2026-12-23. Freshness data: `sources.json`.

## Key controls

- Allowlist extensions and real content types. Check file signatures/magic bytes, not the client MIME type or extension alone.
- Enforce size limits per file and per request. Reject empty or oversized files.
- Generate a new random filename. Do not trust the original name; strip paths and special characters.
- Store uploads outside the web root, with no execute permission, and serve through a handler that sets safe `Content-Type` and `Content-Disposition`.
- Re-encode or process images before serving. Scan with antivirus when files can be shared.
- Require authorization for upload and download. Check object ownership.
- Protect upload forms with CSRF protection and rate limiting.
- For archives, defend against zip-slip and zip bombs (entry count, total size, path containment).

## Common mistakes

- Trusting `Content-Type` from the request.
- Saving to a path built from the original filename.
- Serving uploaded HTML/SVG inline from the app origin.
- Letting users overwrite existing files by name.

## Verification checklist

- [ ] Extension + magic-byte allowlist.
- [ ] Size and count limits.
- [ ] Randomized storage name, no path traversal.
- [ ] Files stored outside webroot and served safely.
- [ ] Download requires authorization.
- [ ] Archive extraction validates each entry path and size.

## Related scanner checks

`SG-CODE-011` (path traversal in file APIs), MCP/tool file access checks, Path Traversal digest.
