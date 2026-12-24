# Logging — OWASP Cheat Sheet digest

Source: https://cheatsheetseries.owasp.org/cheatsheets/Logging_Cheat_Sheet.html
Upstream: https://github.com/OWASP/CheatSheetSeries/blob/master/cheatsheets/Logging_Cheat_Sheet.md
License: CC BY-SA 4.0 (OWASP Cheat Sheet Series). Digest, not the full text.
Retrieved: 2026-12-23. Freshness data: `sources.json`.

## Key controls

- Log security-relevant events: authentication successes and failures, access control failures, input validation failures, admin actions, session lifecycle, configuration and security control changes.
- Each event includes when (UTC, synchronized), where (app, host, service), who (user/service id), what (event type, outcome), and correlation id. Avoid raw request bodies.
- Never log secrets, passwords, tokens, session ids, full card/IBAN numbers, private keys or unnecessary personal data. Mask sensitive fields.
- Use structured logging and safe encoding to prevent log injection (CRLF, control characters).
- Protect logs: access control, integrity, encrypted storage, defined retention and deletion.
- Monitor and alert on anomalies (spikes of failures, privilege changes). Keep logs separate from the app's public surface.
- When audit logging fails for critical events, decide fail-closed behavior explicitly.

## Common mistakes

- Errors that print full request objects with tokens.
- Logs stored in source or exposed web paths.
- No rotation/retention.
- Trusting log content from user input without sanitization.

## Verification checklist

- [ ] Security events are logged with enough context.
- [ ] Sensitive values are masked or excluded.
- [ ] Logs have restricted access and retention.
- [ ] Alerts exist for critical events.
- [ ] Report outputs redact secrets (Security Guardian requirement).

## Related scanner checks

Secret redaction tests in `tests/selftest.ps1`; code review for logging of secrets and PII.
