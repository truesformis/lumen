---
name: security-review
description: Security review of pending changes before a commit, merge or push. Use when the user asks to review a diff, staged changes, a branch, a pull request or wants a pre-commit security check.
---

# Security review (pre-commit)

Review pending changes for security problems before they are committed.

## Steps

1. Inspect the scope: `git status --short`, `git diff`, and `git diff --cached` (or the branch/PR diff the user named). If not in a git repository, review the files the user points to.
2. Run the quick check on the project:
   `powershell.exe -NoProfile -ExecutionPolicy Bypass -File scripts/security/security-check.ps1 -Mode quick`
   If secrets or dependencies changed, also run `-Mode secrets` (returns gitleaks results when installed).
3. Review every changed hunk against the Security Guardian rules:
   - input validation and output encoding;
   - authentication, authorization and object ownership;
   - SQL, command, template and prompt injection;
   - SSRF, path traversal, unsafe file upload;
   - secrets, tokens, keys, new `.env` files, secrets in logs or error messages;
   - dependency additions: verify the package exists on the official registry, version pinned, lockfile updated;
   - configuration: CSP, CORS, cookies, TLS, permissions/capabilities, CI actions pinned to SHAs;
   - AI/agent code: untrusted content in prompts, model output executed, new tools/MCP servers/skills.
4. Look for security checks that were removed or weakened, tests disabled, exceptions added, or hook/gate configuration changed. Treat these as blocking findings.
5. Read the matching OWASP digest(s) in `~/.security-guardian/owasp/` when a risky pattern appears.
6. Output a verdict:
   - **Block**: any active CRITICAL/HIGH finding, secret exposure, removed safeguard or unapproved exception.
   - **Review needed**: MEDIUM findings or unverified items.
   - **OK to commit from a security view**: no CRITICAL/HIGH/MEDIUM active findings and quick check passed.
   List each finding with file:line, severity, status (confirmed/potential/unverified), and the minimal fix.

## Rules

- Do not commit, push or change files unless the user asked. This skill reviews.
- Do not invent a passing result. If the scanner or a tool is missing, say which check did not run.
- Never print secret values; redact and tell the user to rotate real credentials.
- Do not accept "it is only a small change" for auth, secrets, crypto, permissions or release code.
