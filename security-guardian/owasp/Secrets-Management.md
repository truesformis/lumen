# Secrets Management — OWASP Cheat Sheet digest

Source: https://cheatsheetseries.owasp.org/cheatsheets/Secrets_Management_Cheat_Sheet.html
Upstream: https://github.com/OWASP/CheatSheetSeries/blob/master/cheatsheets/Secrets_Management_Cheat_Sheet.md
License: CC BY-SA 4.0 (OWASP Cheat Sheet Series). Digest, not the full text.
Retrieved: 2026-12-23. Freshness data: `sources.json`.

## Key controls

- No secrets in source code, tests, fixtures, docs, config files or commits.
- Store production secrets in a dedicated secret manager or CI/CD secret store.
- Keep local secrets in untracked `.env` files with restrictive permissions; commit only `.env.example` placeholders.
- Separate secrets per environment and per service. Apply least privilege and short lifetimes.
- Rotate on a schedule and immediately after suspected exposure. Rotate keys that were ever committed or shared in chat.
- Never log, print, echo or return secrets. Redact them in errors, reports and telemetry.
- Scan the working tree and Git history (gitleaks) before every release.
- Inject secrets at runtime through environment variables or managed identity, not build-time constants.

## Common mistakes

- Secrets committed and then deleted in a later commit (still in history).
- API keys in URLs or query strings.
- Secrets in frontend bundles, mobile apps or desktop binaries.
- Tokens pasted into agent chats, prompts or issue trackers.

## Verification checklist

- [ ] `gitleaks` and built-in secret scan report zero unresolved findings.
- [ ] `.gitignore` covers `.env*`, keys and local DB files.
- [ ] `.env.example` contains placeholders only.
- [ ] Reports never contain raw secret values (only redacted evidence).
- [ ] Exposure procedure exists: revoke, rotate, audit access.

## Related scanner checks

`SG-SEC-001` to `SG-SEC-012`, gitleaks adapter, `.gitignore` check in `secrets-audit` skill.
