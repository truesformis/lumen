# Input Validation — OWASP Cheat Sheet digest

Source: https://cheatsheetseries.owasp.org/cheatsheets/Input_Validation_Cheat_Sheet.html
Upstream: https://github.com/OWASP/CheatSheetSeries/blob/master/cheatsheets/Input_Validation_Cheat_Sheet.md
License: CC BY-SA 4.0 (OWASP Cheat Sheet Series). Digest, not the full text.
Retrieved: 2026-12-23. Freshness data: `sources.json`.

## Key controls

- Validate on the server. Client validation is only usability.
- Use allowlists: accepted values, formats, types, lengths and ranges. Reject everything else.
- Prefer schema validation (JSON Schema, Pydantic, Zod, serde) at trust boundaries.
- Canonicalize before validation and use the canonical value afterwards.
- Validate structured data separately from its parts; do not join then parse.
- Treat filenames, URLs, headers and uploaded metadata as untrusted input.
- Input validation is not a substitute for output encoding or parameterized queries.
- Limit payload size, nesting depth and array length.

## Common mistakes

- Blocklists for dangerous characters.
- Validating only on the client or only in the UI layer.
- Validating a decoded value but using the raw one later (or the reverse).
- Trusting `Content-Type`, file extension or hidden form fields.

## Verification checklist

- [ ] Every external input (HTTP, CLI, file, IPC, MCP tool) has a schema or allowlist check.
- [ ] Length and size limits exist.
- [ ] Parsed value is the one used downstream.
- [ ] Errors return a generic message, not stack details.
- [ ] Fuzzing or negative tests exist for critical parsers.

## Related scanner checks

Input checks are language-specific; see Injection Prevention, Path Traversal and File Upload digests plus built-in sink rules (`SG-CODE-*`).
