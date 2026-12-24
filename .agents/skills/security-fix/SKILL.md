---
name: security-fix
description: Fix confirmed security vulnerabilities with minimal, verified changes. Use when the user asks to fix security findings, remediate scanner results, patch a vulnerability or harden code after a security review.
---

# Security fix

Fix only confirmed or high-confidence findings. Keep changes minimal and verify them.

## Steps

1. Take the finding from the latest report or the user's message. Confirm it is real by reading the code and, when possible, reproducing it locally with synthetic data.
2. If the finding is a false positive or test data, explain why and propose an exception entry (fingerprint, reason, approvedBy, expires). Do not add the exception yourself without explicit human approval.
3. Choose the smallest fix that removes the root cause, not just the symptom:
   - secrets: remove from code, use env/secret store, tell the user to rotate, purge history only with approval;
   - injection: parameterized queries, argument arrays, allowlists, safe APIs;
   - XSS: context encoding, sanitizer, CSP, remove unsafe sinks;
   - auth/authz/session: server-side checks, least privilege, secure cookie flags;
   - path/SSRF/upload: canonical containment, URL/host allowlists, content allowlists;
   - dependencies: upgrade to a fixed version, update lockfile, verify the package exists;
   - config/AI: secure defaults, least-privilege tools and MCP configs, output validation.
4. After the fix, run the relevant checks:
   - `powershell.exe -NoProfile -ExecutionPolicy Bypass -File scripts/security/security-check.ps1 -Mode quick`
   - `-Mode secrets` for secret changes, `-Mode dependencies` for dependency changes, `-Mode full` when practical;
   - the project's tests/build/lint.
5. Do not weaken tests, hide output, delete findings, or edit the gate/scanner config to pass. If the check still fails, say so and explain the remaining risk.
6. Report: finding and fingerprint, files changed, root cause, fix, verification commands and real results, residual risk.

## Rules

- Read `~/.security-guardian/owasp/` for the relevant topic before changing security-sensitive code.
- Ask before deleting data, rewriting Git history, rotating credentials yourself, changing global configuration or any irreversible action.
- Never print secret values in chat or logs.
- No security fix is complete without a check that actually ran. A green build alone is not proof of security.
