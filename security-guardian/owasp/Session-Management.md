# Session Management — OWASP Cheat Sheet digest

Source: https://cheatsheetseries.owasp.org/cheatsheets/Session_Management_Cheat_Sheet.html
Upstream: https://github.com/OWASP/CheatSheetSeries/blob/master/cheatsheets/Session_Management_Cheat_Sheet.md
License: CC BY-SA 4.0 (OWASP Cheat Sheet Series). Digest, not the full text.
Retrieved: 2026-12-23. Freshness data: `sources.json`.

## Key controls

- Generate session identifiers with a cryptographically secure RNG, at least 64 bits of entropy (128+ preferred).
- Store the session id in a cookie with `Secure`, `HttpOnly` and `SameSite=Lax` or `Strict` (use `__Host-` prefix when possible).
- Always use HTTPS for authenticated sessions.
- Rotate the session id on login, privilege change and re-authentication; invalidate the old one.
- Set idle and absolute timeouts. Provide server-side logout that invalidates the session.
- Do not put sensitive data in cookies or localStorage; use server-side session stores or signed opaque tokens.
- Limit concurrent sessions when needed and let users revoke them.
- Protect authenticated forms against CSRF. Do not accept session ids from URLs, referer or hidden fields.

## Common mistakes

- Predictable or client-chosen session ids (session fixation).
- Cookies without HttpOnly/Secure.
- JWT in localStorage without revocation plan.
- Logout that only deletes the cookie client-side.

## Verification checklist

- [ ] Secure random session ids.
- [ ] Cookie flags: Secure, HttpOnly, SameSite.
- [ ] Session rotated on login and invalidated on logout.
- [ ] Idle and absolute expiry set.
- [ ] No tokens in URLs or logs.

## Related scanner checks

`SG-CODE-010` (insecure cookie flags), authentication/authorization review in skills.
