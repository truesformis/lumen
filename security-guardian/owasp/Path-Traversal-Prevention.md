# Path Traversal Prevention — OWASP Cheat Sheet digest

Source: https://cheatsheetseries.owasp.org/cheatsheets/Path_Traversal_Prevention_Cheat_Sheet.html
Upstream: https://github.com/OWASP/CheatSheetSeries/blob/master/cheatsheets/Path_Traversal_Prevention_Cheat_Sheet.md
License: CC BY-SA 4.0 (OWASP Cheat Sheet Series). Digest, not the full text.
Retrieved: 2026-12-23. Freshness data: `sources.json`.

## Key controls

- Avoid using user input to build file paths. Prefer opaque ids mapped to stored paths.
- If input must be part of a path, resolve the base directory and the requested path to canonical absolute paths.
- Verify containment with the directory separator: the resolved path must equal the base or start with `base + separator`. Reject on failure.
- Handle symlinks and race conditions. Resolve links and re-check, or open with no-follow flags and confine operations to a root.
- Windows: reject reserved device names, trailing dots/spaces, alternate data streams (`:`), UNC paths and `..\` variants.
- Archive extraction: validate each entry path before writing (zip-slip), limit total size and entry count.
- File inclusion: allowlist template/module names; never include from a path derived from input.

## Common mistakes

- String checks for `../` only.
- Checking `StartsWith(base)` without a trailing separator (sibling prefix bypass).
- Percent-decoding once, then using a differently decoded value.
- Assuming paths cannot contain backslashes or null bytes.

## Verification checklist

- [ ] No file API call receives raw request path data.
- [ ] Canonicalization + containment check with separator is present.
- [ ] Symlink and archive-entry cases are handled.
- [ ] Tests include `../`, encoded variants, absolute paths and Windows separators.

## Related scanner checks

`SG-CODE-011` (file APIs with request/input), Semgrep local rules, manual review of Tauri `fs` scopes.
