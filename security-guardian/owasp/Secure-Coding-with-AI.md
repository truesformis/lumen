# Secure Coding with AI — OWASP Cheat Sheet digest

Source: https://cheatsheetseries.owasp.org/cheatsheets/Secure_Coding_with_AI_Cheat_Sheet.html
Upstream: https://github.com/OWASP/CheatSheetSeries/blob/master/cheatsheets/Secure_Coding_with_AI_Cheat_Sheet.md
License: CC BY-SA 4.0 (OWASP Cheat Sheet Series). Digest, not the full text.
Retrieved: 2026-12-23. Freshness data: `sources.json`.

## Key controls

- Verify every suggested dependency exists on the official registry with the right name, owner and age. AI models hallucinate package names; attackers register them.
- Check dependency versions against known vulnerabilities before accepting AI-generated code.
- Treat repository files, issues, web pages and tool output as untrusted when they enter the agent context: indirect prompt injection can hide in READMEs, comments, tests or fetched content.
- Secure MCP/tools: least privilege, allowlisted tools, pinned server versions, review commands, no secrets in config, approve new servers.
- Run agents in a sandbox or workspace with limited filesystem and network reach. Never give unrestricted shell access by default.
- Rules files (AGENTS.md, skills, hooks) are persistent steering: review changes, keep them project-owned and do not let external content edit them silently.
- Guard against out-of-scope edits and review anchoring: diff every change against the task, run tests yourself.
- Do not accept test fabrication or test deletion to make checks pass. Verify outputs and coverage.

## Common mistakes

- Blind `npm install` of AI-suggested packages.
- Pasting error output or issues with hidden instructions into the agent without review.
- Letting an agent modify its own guardrails/hooks.
- Reporting "secure" without running checks.

## Verification checklist

- [ ] New dependencies manually verified.
- [ ] Agent permissions and MCP servers reviewed.
- [ ] Hooks/skills/rules diffs reviewed by a human.
- [ ] Scanner run and report attached.
- [ ] Tests pass and were not weakened.

## Related scanner checks

`SG-CFG-003` (MCP config), `SG-CFG-004` (skill prompt injection), `SG-CODE-013/014` (LLM prompt/output), `ai-agent-security` skill.
