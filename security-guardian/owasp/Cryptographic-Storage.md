# Cryptographic Storage — OWASP Cheat Sheet digest

Source: https://cheatsheetseries.owasp.org/cheatsheets/Cryptographic_Storage_Cheat_Sheet.html
Upstream: https://github.com/OWASP/CheatSheetSeries/blob/master/cheatsheets/Cryptographic_Storage_Cheat_Sheet.md
License: CC BY-SA 4.0 (OWASP Cheat Sheet Series). Digest, not the full text.
Retrieved: 2026-12-23. Freshness data: `sources.json`.

## Key controls

- Do not invent cryptography. Use vetted libraries and platform keystores (DPAPI, Keychain, libsecret).
- Encrypt sensitive data at rest with authenticated encryption (AES-GCM, ChaCha20-Poly1305). Never reuse a nonce with the same key.
- Use unique, random keys per purpose. Keep keys out of the database or code; manage, rotate and revoke them.
- Hash passwords with Argon2id, bcrypt or scrypt using proper parameters and per-user salts.
- Avoid MD5, SHA-1, DES, 3DES, RC4, ECB mode and custom crypto for security purposes.
- Enforce TLS 1.2+ for transport; validate certificates and hostnames. Never disable verification.
- Compare MACs and tokens in constant time.
- Have a key rotation and data re-encryption plan.

## Common mistakes

- `rejectUnauthorized: false`, `verify=False`, `InsecureSkipVerify: true`.
- Hardcoded encryption keys or static IVs/nonces.
- Using a general hash for passwords.
- Storing tokens in plaintext where a keystore is available.

## Verification checklist

- [ ] Sensitive fields are classified and protected at rest.
- [ ] Encryption uses authenticated modes and unique nonces.
- [ ] Keys live in a keystore/secret manager and can be rotated.
- [ ] TLS verification is on in all clients.
- [ ] No deprecated algorithms appear in code review.

## Related scanner checks

`SG-CODE-008` (TLS verification disabled), `SG-SEC-001/011/012` (key material), dependencies for crypto libraries.
