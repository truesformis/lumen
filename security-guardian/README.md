# Security Guardian (toolkit)

Local DevSecOps toolkit for Freebuff projects. It scans code, secrets, dependencies and AI-agent configuration, applies a Security Gate and writes Markdown + JSON reports. It never edits source code and never prints raw secret values.

Version: 1.0.0

## Layout

```
security-guardian/
  bin/
    security-check.ps1     scanner (modes: quick, full, dependencies, secrets, report)
    sg-hook.ps1            Freebuff Desktop hook handler (pre/post tool)
    sg-init.ps1            initialize a repository (scanner, config, skills, AGENTS.md, .gitignore)
    update-owasp.ps1       check whether the OWASP knowledge base is outdated
    install.ps1            install this toolkit into ~/.security-guardian
  owasp/                   16 curated OWASP Cheat Sheet digests + sources.json (hashes, commit)
  rules/                   local Semgrep rules (no registry download, metrics off)
  skills/                  7 Freebuff skills (security-guardian-core + 6 operational skills)
  templates/               config, exceptions, mandatory AGENTS.md security section
  tests/selftest.ps1       end-to-end self test with synthetic vulnerabilities
  README.md / VERSION
```

## Requirements

- Windows PowerShell 5.1 or newer (built-in on Windows 10/11).
- Optional scanners: Gitleaks, Semgrep, Trivy, OSV-Scanner, OWASP ZAP. The built-in checks always work; missing tools are listed under "Controls not executed".

## Install

Ask the user before installing software or changing global configuration.

```powershell
# 1. Optional external scanners (official package ids verified on winget / PyPI)
winget install --id Gitleaks.Gitleaks -e --accept-source-agreements --accept-package-agreements
winget install --id AquaSecurity.Trivy -e --accept-source-agreements --accept-package-agreements
winget install --id Google.OSVScanner -e --accept-source-agreements --accept-package-agreements
uv tool install semgrep --python 3.13
winget install --id ZAP.ZAP -e --accept-source-agreements --accept-package-agreements   # optional DAST

# 2. Toolkit in the user profile (reusable for every project)
powershell.exe -NoProfile -ExecutionPolicy Bypass -File security-guardian\bin\install.ps1

# 3. Initialize a repository
powershell.exe -NoProfile -ExecutionPolicy Bypass -File "$HOME\.security-guardian\bin\sg-init.ps1" -RepoPath <repo>
```

`sg-init` copies the scanner into `scripts/security/`, creates `.security-guardian/config.json` and `exceptions.json`, copies project skills into `.agents/skills/`, adds the mandatory security section to `AGENTS.md` and adds report/env ignore rules to `.gitignore`. Existing files are not overwritten unless `-Force` is passed.

Freebuff integration (after user approval):

- Account skills: Settings -> Skills (global, every chat/device) or run the project skills from `.agents/skills/` (`/security-audit`, `/security-review`, `/dependency-audit`, `/secrets-audit`, `/ai-agent-security`, `/security-fix`, `/security-guardian-core`).
- Project instructions: enable project instructions in Freebuff Desktop so `AGENTS.md` is read.
- Hooks: Desktop only, Settings -> Hooks. Each hook stays off until the user approves it. Hooks are run through the Freebuff hook runtime (Git Bash on Windows), receive JSON on stdin and exit 2 to block with a message on stderr.
- MCP: project config in `.agents/mcp.json`; global config `~/.agents/mcp.json`; Desktop state `~/.freebuff/mcp.json` (approvals and connection state, managed by Desktop).

## Scanner usage

```powershell
# From a repository initialized with sg-init
.\scripts\security\security-check.ps1                       # quick (default)
.\scripts\security\security-check.ps1 -Mode quick
.\scripts\security\security-check.ps1 -Mode secrets
.\scripts\security\security-check.ps1 -Mode dependencies
.\scripts\security\security-check.ps1 -Mode full
.\scripts\security\security-check.ps1 -Mode report
```

Parameters: `-Path <repo>` (default current folder), `-OutputDir <dir>`, `-Json` (machine-readable stdout), `-Quiet`, `-NoWrite`.

Modes:

| Mode | What runs | Writes |
| --- | --- | --- |
| `quick` | Built-in secret/code patterns, Tauri/MCP/skills/workflow/gitignore checks, Security Gate | Nothing |
| `secrets` | Built-in secrets + Gitleaks (when installed) | Nothing |
| `dependencies` | Manifest detection + Trivy (vuln) / OSV-Scanner, npm audit fallback | Nothing |
| `full` | Everything available: built-in, Gitleaks, Semgrep (local rules), Trivy, OSV-Scanner, optional ZAP baseline (local target only) | `.security-guardian/reports/` |
| `report` | Same as full, report is the main output | `.security-guardian/reports/` |

Exit codes: `0` gate passed, `1` gate blocked, `2` scanner error.

Reports: `.security-guardian/reports/security-report.md` and `security-report.json` (project, date, stack, tools, controls run/not run, findings with severity/status/file/line/impact/OWASP/CWE/remediation, exceptions, gate decision, residual risks, disclaimer).

## Security Gate

| Severity | Policy |
| --- | --- |
| CRITICAL | Immediate block of commit/release (default) |
| HIGH | Block commit/release (default, `policy.blockOnHigh`) |
| MEDIUM | Review and document; optional block with `policy.blockOnMedium` |
| LOW | Advisory fix |
| INFO | Suggested improvement |

Status classification: **confirmed** (deterministic check such as key header, disabled TLS check, vulnerable dependency version, insecure config), **potential** (heuristic/pattern needing review), **unverified**, **false_positive**, **waived** (approved exception). Scanner output is never automatically a confirmed vulnerability.

Exceptions are recorded only in `.security-guardian/exceptions.json`. Each entry needs the finding `fingerprint`, a written `reason` (8+ characters), `approvedBy` and `expires`. Expired, incomplete or unapproved entries are rejected and shown in the report. An exception never hides a finding from the report; it marks it `waived` and removes it from the gate count. Agents must not create or edit exceptions without explicit human approval.

## Hooks

`bin/sg-hook.ps1` is called with `pre` or `post` by the hook entry in `~/.agents/hooks.json` (Freebuff Desktop approves entries in Settings -> Hooks; `propose_hook` offers them to the user).

- PreToolUse, matcher `run_terminal_command`: blocks remote pipe-to-shell, destructive deletes of home/drive/system folders, disk/backup destruction, credential exfiltration paths, force-push, remote branch delete, `git reset --hard`, `git clean -fdx`, disabling Defender/firewall/registry security, shutdown/restart, destructive SQL, and publish/release commands when the quick Security Gate is blocked or cannot run. Safe commands and ordinary cleanup (`rm -rf ./dist`, `./node_modules`) pass.
- PostToolUse, matcher `write_file|str_replace`: quick secret check on the edited file. Documentation files (`.md`, `.rst`) and binaries are skipped. High-confidence secret patterns block with a redacted message. The value is never printed or logged.
- Logs: `~/.security-guardian/logs/hooks.log` (JSON lines: phase, rule, decision, message; no command text, no secrets). Timeout is controlled by the hook entry (default 30 s, max 60 s).
- Hooks fail open on internal errors, except a release/publish command when the Security Gate is missing, errors or times out (fail closed).

## AI agent security notes

- Treat `.agents/mcp.json`, skills and `SKILL.md` as executable trust decisions: project configs are reviewed by the scanner (remote HTTP MCP, unpinned packages, literal env secrets, unsafe skill directives).
- Project instructions and skills are steering, not a sandbox: Freebuff Desktop runs commands with the user's permissions. Keep secrets out of reach, enable hooks, and confirm high-risk actions.
- The scanner never uploads source code. Semgrep runs only local rules with metrics off. Gitleaks is local. Trivy/OSV-Scanner/npm audit download advisory metadata or send package names/versions to the advisory service; they do not send source. ZAP only runs against a localhost target when `dast.enabled=true` in `.security-guardian/config.json`.

## Testing

```powershell
powershell.exe -NoProfile -ExecutionPolicy Bypass -File security-guardian\tests\selftest.ps1
```

The test creates temporary projects with synthetic secrets and risky code (no real credentials), checks detection, redaction, gate, exceptions, sg-init, hooks and OWASP freshness, and deletes the temporary files.

## Limits

No project can be declared completely secure. Static patterns can miss vulnerabilities and can produce false positives. Secret validity is never verified against providers. Business logic, authorization rules, prompt-injection resistance and UI flows need human review. Keep the toolkit updated and re-run the checks.
