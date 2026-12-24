# Authorization — OWASP Cheat Sheet digest

Source: https://cheatsheetseries.owasp.org/cheatsheets/Authorization_Cheat_Sheet.html
Upstream: https://github.com/OWASP/CheatSheetSeries/blob/master/cheatsheets/Authorization_Cheat_Sheet.md
License: CC BY-SA 4.0 (OWASP Cheat Sheet Series). Digest, not the full text.
Retrieved: 2026-12-23. Freshness data: `sources.json`.

## Key controls

- Deny by default. Every request is checked on the server, for every endpoint and every object.
- Enforce least privilege for users, services, tokens and agents.
- Prefer central, reusable authorization logic (middleware, policy layer, policy-as-code).
- Check ownership and tenant on every object read or write. Never trust an object id from the client.
- Use role-based or attribute-based models only after mapping the real access rules.
- Validate the authorization decision close to the data access. Do not hide data in the UI only.
- Log and alert on access denials that look like enumeration.
- Test negative cases: other users, other tenants, anonymous, expired tokens, elevated methods.

## Common mistakes

- Hiding buttons or routes in the frontend and calling it authorization.
- Trusting a user id, role or tenant sent in a request body or header.
- Insecure direct object references (IDOR) on numeric or guessable ids.
- Admin checks only on the page, not on the API call.

## Verification checklist

- [ ] Each route and command has an explicit authorization rule.
- [ ] Object ownership is checked server-side on read and write.
- [ ] Role and tenant come from trusted session data, not from request input.
- [ ] Tests cover horizontal and vertical privilege escalation.
- [ ] Service accounts and agents have only the permissions they need.

## Related scanner checks

Test generation is manual; look for missing ownership checks during `security-review`. Pair with Authentication and Session Management.
