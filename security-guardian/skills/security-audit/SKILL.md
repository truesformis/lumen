---
name: security-audit
description: Full security audit of the current project. Use when the user asks for a security audit, vulnerability assessment, penetration-test checklist, security check of the whole project, or wants to know if a project is safe.
---

# Security audit

Perform a full, evidence-based security audit. Do not modify source code unless the user asks for fixes.

## Steps

1. Locate the scanner. Prefer `scripts/security/security-check.ps1`; fall back to `~/.security-guardian/bin/security-check.ps1` and pass `-Path <repo root>`.
2. Run the full audit and generate reports:
   `powershell.exe -NoProfile -ExecutionPolicy Bypass -File <scanner> -Mode report -Path <repo root>`
   If PowerShell is unavailable, run the individual tools directly and document the gap.
3. Read `.security-guardian/reports/security-report.md` and `.json`. Record mode, date, stack, tools status, controls run and controls not run.
4. Identify the attack surface from the report and inspect the code paths: entry points (HTTP routes, Tauri/Electron IPC commands, CLI, file upload, MCP tools), authentication and authorization, session/cookie handling, outbound requests, SQL/command execution, file access, secrets handling, AI/LLM prompts and tool execution.
5. Read the relevant OWASP digests in `~/.security-guardian/owasp/` (at minimum Authentication, Authorization, Session Management, Input Validation, Injection Prevention, XSS, REST Security, Secrets Management, File Upload, Path Traversal, Logging, Vulnerable Dependencies, Secure Coding with AI, LLM Prompt Injection, AI Agent Security).
6. For every scanner finding, verify reachability before calling it confirmed. Classify each item as: confirmed, potential, unverified, false positive, or waived with a valid human exception. Never treat scanner output as automatically confirmed.
7. Check manually for issues scanners miss: broken access control and IDOR, business logic flaws, missing auth on routes/IPC commands, misconfigured CORS/CSP, insecure defaults, verbose errors, PII in logs/reports, secrets in git history (if gitleaks is available: `gitleaks git --redact`), CI permissions and unpinned actions, MCP servers and skills with excessive privileges.
8. Use the Security Gate: active CRITICAL or HIGH findings block release. MEDIUM findings need a documented decision. LOW/INFO are advisory.
9. Write or update the report references. Do not edit `.security-guardian/exceptions.json` without explicit human approval.

## Verification

- The scanner was actually executed and its real status recorded.
- Every finding has file, line, severity, status, OWASP reference and a concrete fix.
- Tools that were missing or skipped are listed as not checked.
- The final summary separates confirmed, potential and unverified items, and says that no project can be declared completely secure.
- Never print raw secret values. Redact any credential you encounter and tell the user to rotate it if real.
