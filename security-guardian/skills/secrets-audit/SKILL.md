---
name: secrets-audit
description: Find exposed API keys, tokens, passwords and other secrets in a repository. Use when the user asks for a secrets scan, leaked keys check, hardcoded credentials audit or before making a repository public.
---

# Secrets audit

Find secret exposure in files and Git history without printing secret values.

## Steps

1. Run the secrets mode:
   `powershell.exe -NoProfile -ExecutionPolicy Bypass -File scripts/security/security-check.ps1 -Mode secrets -Path <repo root>`
   Record whether gitleaks ran; the built-in secret and entropy scan always runs.
2. If gitleaks is installed, also scan Git history without showing values:
   `gitleaks git --redact --no-banner` in the repository, or `gitleaks detect --source . --redact` for older versions. Summarize only rule, file, line/commit and redacted evidence.
3. Check configuration hygiene:
   - `.gitignore` covers `.env`, `.env.*`, keys, certificates, local databases and logs;
   - no `.env`, `.pem`, `.key`, `.pfx`, `.p12`, `.keystore`, `id_rsa`, `id_ed25519`, credentials JSON, tokens or DB files tracked by Git (`git ls-files` check);
   - only `.env.example` with placeholders is committed;
   - CI workflows use secrets, not literal values;
   - frontend/desktop bundles do not contain keys (check build config and `VITE_`/`NEXT_PUBLIC_` style variables).
4. Review whether each finding is real or a placeholder/test fixture. Never validate a secret against the provider. Treat every real-looking exposed credential as compromised: say to revoke and rotate it, then remove it from code and purge history (for example git filter-repo) with the user's approval.
5. For generic findings, inspect the surrounding code yourself and decide: real credential, placeholder, or test data. Record the classification honestly.
6. Read `~/.security-guardian/owasp/Secrets-Management.md`.

## Rules

- Never print, echo, copy into chat, or commit raw secret values. Reports from the scanner are redacted; keep them that way.
- Do not run commands that modify Git history without explicit user approval.
- Do not create new exceptions. If the user approves a documented exception, it needs fingerprint, reason, approver and expiry.
