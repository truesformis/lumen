---
name: dependency-audit
description: Audit project dependencies for known vulnerabilities and supply chain risks. Use when the user asks about vulnerable packages, dependency audit, npm/pip/cargo audit, outdated libraries or suspicious new dependencies.
---

# Dependency audit

Audit dependencies without uploading source code.

## Steps

1. Run the dependency mode:
   `powershell.exe -NoProfile -ExecutionPolicy Bypass -File scripts/security/security-check.ps1 -Mode dependencies -Path <repo root>`
   The scanner detects manifests and package managers, runs Trivy and OSV-Scanner when installed, and falls back to `npm audit` for npm projects when both are unavailable.
2. Check the tools table: record whether Trivy, OSV-Scanner, npm audit or cargo-audit ran, failed or were missing. A missing tool means the dependencies were not fully verified.
3. Inspect manifests and lockfiles directly:
   - JavaScript/TypeScript: `package.json`, `package-lock.json`, `pnpm-lock.yaml`, `yarn.lock`.
   - Python: `requirements.txt`, `pyproject.toml`, `uv.lock`, `poetry.lock`.
   - Rust: `Cargo.toml`, `Cargo.lock`.
   - Tauri/desktop: `src-tauri/Cargo.toml`, frontend package files, updater endpoints.
4. Check supply chain hygiene:
   - lockfile committed and consistent with the manifest;
   - no unpinned `latest`, wildcard or git-branch versions in production dependencies;
   - new or AI-suggested packages exist on the official registry with the exact name/owner (watch typosquatting and hallucinated packages);
   - install scripts (`postinstall`, `preinstall`) on new packages reviewed;
   - CI actions pinned to commit SHAs.
5. For each advisory record package, installed version, fixed version, severity, advisory ID, source tool and whether the vulnerable code path is likely used. Known advisory version match is confirmed; exploitability is still unverified.
6. Read `~/.security-guardian/owasp/Vulnerable-Dependency-Management.md`.
7. Recommend upgrades with the smallest safe version change. Do not install, update or auto-fix dependencies without the user's consent.

## Rules

- Never upload source code to a cloud service. Dependency scanners query advisory databases with package names and versions; `npm audit` contacts the npm registry. State this if it matters.
- Do not claim dependencies are safe just because a tool was missing or returned nothing.
- Never print credentials embedded in registry URLs or config files.
