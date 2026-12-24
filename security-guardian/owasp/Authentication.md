# Authentication — OWASP Cheat Sheet digest

Source: https://cheatsheetseries.owasp.org/cheatsheets/Authentication_Cheat_Sheet.html
Upstream: https://github.com/OWASP/CheatSheetSeries/blob/master/cheatsheets/Authentication_Cheat_Sheet.md
License: CC BY-SA 4.0 (OWASP Cheat Sheet Series). Digest, not the full text.
Retrieved: 2026-12-23. Freshness data: `sources.json`.

## Key controls

- Use multi-factor authentication for accounts, admin panels and sensitive actions.
- Passwords: allow long passphrases (15+ characters), do not force composition rules, allow paste and password managers, block breached passwords.
- Store passwords only with a slow, salted hash (Argon2id, bcrypt, scrypt, or PBKDF2 with strong parameters).
- Never ship default or shared credentials. Require a change at first use.
- Compare credentials with constant-time functions. Return the same error for wrong user and wrong password.
- Rate-limit and lock out with care. Log failures and alert on anomalies.
- Password recovery must use single-use, short-lived tokens bound to the account.
- Changing email or password requires re-authentication and notification.
- Prefer protocols that do not send passwords to the app: OAuth 2.0 / OIDC, passkeys (WebAuthn).

## Common mistakes

- Client-side-only authentication checks.
- Sending temporary passwords or OTPs by email in clear text.
- Password hints or security questions.
- Long-lived "remember me" tokens without rotation.

## Verification checklist

- [ ] MFA exists for privileged accounts.
- [ ] Password hashing uses a modern slow KDF with unique salt.
- [ ] Login errors do not reveal whether an account exists.
- [ ] Reset tokens expire, are single-use and are not logged.
- [ ] Brute-force protection exists and is tested.

## Related scanner checks

`SG-CODE-*` (weak auth/TLS patterns), `SG-SEC-*` (hardcoded credentials), authentication review in `security-audit` skill.
