# REST Security — OWASP Cheat Sheet digest

Source: https://cheatsheetseries.owasp.org/cheatsheets/REST_Security_Cheat_Sheet.html
Upstream: https://github.com/OWASP/CheatSheetSeries/blob/master/cheatsheets/REST_Security_Cheat_Sheet.md
License: CC BY-SA 4.0 (OWASP Cheat Sheet Series). Digest, not the full text.
Retrieved: 2026-12-23. Freshness data: `sources.json`.

## Key controls

- HTTPS only for every endpoint. Do not accept plain HTTP or mixed content.
- Authenticate every request with a standard mechanism (OIDC/JWT or opaque session). Validate signature, algorithm, issuer, audience, expiry and not-before.
- Authorize at endpoint and object level. Do not trust ids, roles or tenant from the request.
- API keys go in headers, never in URLs. Treat them as secrets and rotate them.
- Restrict allowed HTTP methods and return 405 for others. Apply CORS only for known origins; never `*` together with credentials.
- Validate request bodies against a schema. Enforce size limits and reject unknown fields when appropriate.
- Prevent out-of-order or duplicate state changes (idempotency keys, state machine, nonce).
- Rate-limit sensitive routes (login, reset, search, uploads) and return generic errors without internals.
- CSRF: for cookie-based sessions, use SameSite plus a CSRF token or custom-header check.

## Common mistakes

- CORS wildcard with credential cookies.
- JWT signature not verified, or `alg: none` accepted.
- Mass assignment of fields like `role` or `isAdmin`.
- Verbose stack traces and debug endpoints in production.

## Verification checklist

- [ ] AuthN checks on every non-public route.
- [ ] AuthZ checks per object and action.
- [ ] JWT validation is complete and uses an allowlisted algorithm.
- [ ] CORS origin allowlist is explicit.
- [ ] Body schemas, limits and rate limits exist.

## Related scanner checks

`SG-CODE-008/009/010`, `SG-CFG-*`, route surface inventory in the scanner report.
