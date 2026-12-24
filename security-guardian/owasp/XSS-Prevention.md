# Cross-Site Scripting Prevention — OWASP Cheat Sheet digest

Source: https://cheatsheetseries.owasp.org/cheatsheets/Cross_Site_Scripting_Prevention_Cheat_Sheet.html
Upstream: https://github.com/OWASP/CheatSheetSeries/blob/master/cheatsheets/Cross_Site_Scripting_Prevention_Cheat_Sheet.md
License: CC BY-SA 4.0 (OWASP Cheat Sheet Series). Digest, not the full text.
Retrieved: 2026-12-23. Freshness data: `sources.json`.

## Key controls

- Use frameworks with context-aware auto-escaping (React, Vue, Angular, modern templates). Do not bypass them.
- Encode output for the exact context: HTML body, HTML attribute, JavaScript, URL, CSS. Keep the order: validate input, then encode output at rendering time.
- Do not write to unsafe sinks with untrusted data: `innerHTML`, `outerHTML`, `document.write`, `dangerouslySetInnerHTML`, `eval`, string-to-timer calls.
- If rich HTML is required, sanitize with a maintained allowlist library (DOMPurify) and keep it updated.
- Deploy a strict Content-Security-Policy as defense in depth (no `unsafe-eval`; avoid `unsafe-inline` in scripts). Use nonces/hashes when needed.
- Set `HttpOnly`, `Secure` and `SameSite` cookies to reduce session theft impact.
- Avoid DOM XSS from `location`, `document.referrer` or `window.name` fed into sinks.
- For URLs, allow only safe schemes (`http`, `https`, `mailto`) before assigning to `href`/`src`.

## Common mistakes

- Client-side "sanitization" with regex.
- Inline scripts with `unsafe-inline` CSP.
- Inserting server data into inline JavaScript or HTML attributes without encoding.
- Markdown/HTML rendered without sanitization.

## Verification checklist

- [ ] No unwaived built-in XSS sink findings.
- [ ] Raw HTML rendering goes through a sanitizer.
- [ ] CSP present for web/Tauri apps and reviewed.
- [ ] Cookies are HttpOnly/Secure/SameSite.
- [ ] User-controlled URLs are scheme-validated.

## Related scanner checks

`SG-CODE-002`, `SG-CODE-010`, Tauri CSP check `SG-CFG-001`, Semgrep `sg-javascript-dangerously-set-inner-html`.
