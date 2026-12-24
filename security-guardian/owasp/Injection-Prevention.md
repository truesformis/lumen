# Injection Prevention — OWASP Cheat Sheet digest

Source: https://cheatsheetseries.owasp.org/cheatsheets/Injection_Prevention_Cheat_Sheet.html
Upstream: https://github.com/OWASP/CheatSheetSeries/blob/master/cheatsheets/Injection_Prevention_Cheat_Sheet.md
License: CC BY-SA 4.0 (OWASP Cheat Sheet Series). Digest, not the full text.
Retrieved: 2026-12-23. Freshness data: `sources.json`.

## Key controls

- SQL: use parameterized queries or prepared statements for every value. Never concatenate or template user input into SQL.
- Identifiers (table, column, direction) cannot be parameters: map them against a fixed allowlist.
- Use the ORM/query builder safely; raw fragments and dynamic clauses still need parameter binding.
- Avoid shell commands. If unavoidable, use argument arrays, fixed binaries, and validate against an allowlist. Never pass a shell string built from input.
- NoSQL/LDAP/XPath/template injection: validate input, use safe APIs, disable dangerous template evaluation.
- Emit code and templates as data, never execute user-controlled strings (`eval`, `new Function`, dynamic `exec`).
- Prefer safe serializers (JSON) over unsafe deserialization (pickle, arbitrary YAML load).

## Common mistakes

- Escaping quotes by hand instead of binding parameters.
- `shell=True`, `shell: true`, or string-built `child_process.exec` with user input.
- Allowing the client to pick sort columns or table names.
- Deserializing untrusted blobs with pickle or unsafe YAML.

## Verification checklist

- [ ] All SQL calls that use input bind parameters.
- [ ] No dynamic identifiers without an allowlist.
- [ ] No shell invocation built from input.
- [ ] No `eval`/`exec` on external data.
- [ ] Custom Semgrep rules and built-in patterns return no unwaived HIGH findings.

## Related scanner checks

`SG-CODE-001/003/004/005/006/007/014`, Semgrep local rules `sg-*-sql-*`, `sg-*-exec*`, `sg-python-*`.
