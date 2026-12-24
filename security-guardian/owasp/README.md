# Security Guardian — OWASP Knowledge Base

Curated digests of 16 OWASP Cheat Sheet Series topics, each organized around controls, mistakes, a verification checklist and scanner mappings.

- Upstream: https://github.com/OWASP/CheatSheetSeries
- Commit used: `43afc3e61edbd454d7ac72597a95602bd13d16f0` (retrieved 2026-12-23)
- License: CC BY-SA 4.0 (OWASP Cheat Sheet Series). These files are summaries with links to the official sources, not full copies.
- Freshness metadata: [`sources.json`](sources.json) stores the source URL, upstream commit, file name and SHA-256 for each topic.

## Topics

| Topic | File | Official page |
| --- | --- | --- |
| Authentication | [Authentication.md](Authentication.md) | https://cheatsheetseries.owasp.org/cheatsheets/Authentication_Cheat_Sheet.html |
| Authorization | [Authorization.md](Authorization.md) | https://cheatsheetseries.owasp.org/cheatsheets/Authorization_Cheat_Sheet.html |
| Input Validation | [Input-Validation.md](Input-Validation.md) | https://cheatsheetseries.owasp.org/cheatsheets/Input_Validation_Cheat_Sheet.html |
| Injection Prevention | [Injection-Prevention.md](Injection-Prevention.md) | https://cheatsheetseries.owasp.org/cheatsheets/Injection_Prevention_Cheat_Sheet.html |
| Secrets Management | [Secrets-Management.md](Secrets-Management.md) | https://cheatsheetseries.owasp.org/cheatsheets/Secrets_Management_Cheat_Sheet.html |
| Cryptographic Storage | [Cryptographic-Storage.md](Cryptographic-Storage.md) | https://cheatsheetseries.owasp.org/cheatsheets/Cryptographic_Storage_Cheat_Sheet.html |
| File Upload | [File-Upload.md](File-Upload.md) | https://cheatsheetseries.owasp.org/cheatsheets/File_Upload_Cheat_Sheet.html |
| Path Traversal Prevention | [Path-Traversal-Prevention.md](Path-Traversal-Prevention.md) | https://cheatsheetseries.owasp.org/cheatsheets/Path_Traversal_Prevention_Cheat_Sheet.html |
| XSS Prevention | [XSS-Prevention.md](XSS-Prevention.md) | https://cheatsheetseries.owasp.org/cheatsheets/Cross_Site_Scripting_Prevention_Cheat_Sheet.html |
| REST Security | [REST-Security.md](REST-Security.md) | https://cheatsheetseries.owasp.org/cheatsheets/REST_Security_Cheat_Sheet.html |
| Session Management | [Session-Management.md](Session-Management.md) | https://cheatsheetseries.owasp.org/cheatsheets/Session_Management_Cheat_Sheet.html |
| Logging | [Logging.md](Logging.md) | https://cheatsheetseries.owasp.org/cheatsheets/Logging_Cheat_Sheet.html |
| Vulnerable Dependency Management | [Vulnerable-Dependency-Management.md](Vulnerable-Dependency-Management.md) | https://cheatsheetseries.owasp.org/cheatsheets/Vulnerable_Dependency_Management_Cheat_Sheet.html |
| Secure Coding with AI | [Secure-Coding-with-AI.md](Secure-Coding-with-AI.md) | https://cheatsheetseries.owasp.org/cheatsheets/Secure_Coding_with_AI_Cheat_Sheet.html |
| LLM Prompt Injection Prevention | [LLM-Prompt-Injection-Prevention.md](LLM-Prompt-Injection-Prevention.md) | https://cheatsheetseries.owasp.org/cheatsheets/LLM_Prompt_Injection_Prevention_Cheat_Sheet.html |
| AI Agent Security | [AI-Agent-Security.md](AI-Agent-Security.md) | https://cheatsheetseries.owasp.org/cheatsheets/AI_Agent_Security_Cheat_Sheet.html |

## Check for outdated content

Run `powershell.exe -NoProfile -ExecutionPolicy Bypass -File "$HOME/.security-guardian/bin/update-owasp.ps1"` (or `security-guardian/bin/update-owasp.ps1` from the repo). It compares each upstream file hash with `sources.json` and lists changed topics. Review changed cheat sheets and update the digest; it does not overwrite content.
