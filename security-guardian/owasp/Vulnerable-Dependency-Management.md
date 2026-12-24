# Vulnerable Dependency Management — OWASP Cheat Sheet digest

Source: https://cheatsheetseries.owasp.org/cheatsheets/Vulnerable_Dependency_Management_Cheat_Sheet.html
Upstream: https://github.com/OWASP/CheatSheetSeries/blob/master/cheatsheets/Vulnerable_Dependency_Management_Cheat_Sheet.md
License: CC BY-SA 4.0 (OWASP Cheat Sheet Series). Digest, not the full text.
Retrieved: 2026-12-23. Freshness data: `sources.json`.

## Key controls

- Keep an inventory of direct and transitive dependencies (lockfiles, SBOM).
- Pin versions in lockfiles and review lockfile changes in pull requests.
- Scan dependencies on every CI run and before release with OSV-Scanner/Trivy or the native audit tool.
- Monitor advisories and define patch SLAs by severity (Critical/High fast, Medium scheduled).
- Verify a package exists and is the intended one before adding it. Watch for typosquatting, dependency confusion and AI-hallucinated package names.
- Do not use unpinned `@latest` or git branches in production. Prefer registry packages and integrity hashes.
- Minimize dependency count; remove unused packages.
- For container/system dependencies, rescan images and rebuild on base image fixes.

## Common mistakes

- No lockfile, or lockfile ignored in Git.
- `npm install <package>` guessed by an AI agent without checking it exists.
- Automatic broad upgrades without testing.
- Only scanning direct dependencies, not transitive ones.

## Verification checklist

- [ ] Lockfile committed and up to date.
- [ ] Dependency scan ran; findings triaged with severity/status.
- [ ] No unpinned `latest` versions in production manifests.
- [ ] New packages verified on the official registry.
- [ ] Update/patch cadence documented.

## Related scanner checks

Modes `dependencies`, `full`, `report`: Trivy, OSV-Scanner, `npm audit` fallback, manifest inventory.
