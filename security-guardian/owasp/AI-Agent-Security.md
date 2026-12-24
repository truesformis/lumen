# AI Agent Security — OWASP Cheat Sheet digest

Source: https://cheatsheetseries.owasp.org/cheatsheets/AI_Agent_Security_Cheat_Sheet.html
Upstream: https://github.com/OWASP/CheatSheetSeries/blob/master/cheatsheets/AI_Agent_Security_Cheat_Sheet.md
License: CC BY-SA 4.0 (OWASP Cheat Sheet Series). Digest, not the full text.
Retrieved: 2026-12-23. Freshness data: `sources.json`.

## Key controls

- Tool security and least privilege: expose only necessary tools; allowlist commands, paths and domains; no unrestricted shell or filesystem access by default.
- Prompt injection defense: treat all external content as untrusted; separate instructions from data; server-side policy enforcement.
- Memory and context security: do not store unsanitized user/external input in persistent memory; validate memory writes; scope memory per user/session.
- Human-in-the-loop: require confirmation for destructive, irreversible, financial, credential-related or external communication actions.
- Output validation and guardrails: schema-check outputs, encode before rendering, block dangerous actions.
- Monitoring and observability: log decisions, tool calls, approvals and failures; alert on anomalies; redact secrets.
- Multi-agent security: authenticate agents, do not trust messages from other agents blindly, limit delegation and recursion.
- Data protection: minimize data sent to models and third parties, mask PII, respect retention.
- Adversarial testing: test prompt injection, tool abuse, permission escalation and data exfiltration.
- Third-party skills/plugins/MCP servers: review code and permissions, pin versions, treat as untrusted until approved.

## Common mistakes

- Giving an agent broad write/delete/network rights "for convenience".
- Auto-approving tool calls or disabling confirmations.
- Storing secrets in agent config/prompts.
- Letting agent output directly trigger privileged tools.

## Verification checklist

- [ ] Tool inventory reviewed; permissions minimal.
- [ ] Confirmations required for destructive/credential/global actions.
- [ ] MCP servers and skills pinned and reviewed.
- [ ] Agent can read only project scope; secrets unreachable.
- [ ] Security hooks enabled and tested.
- [ ] Audit logs exist without sensitive values.

## Related scanner checks

Built-in agent checks (`SG-CFG-003/004`, `SG-CODE-013/014`), `ai-agent-security` skill, Freebuff hooks and permissions review.
