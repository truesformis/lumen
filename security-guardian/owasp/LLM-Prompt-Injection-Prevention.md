# LLM Prompt Injection Prevention — OWASP Cheat Sheet digest

Source: https://cheatsheetseries.owasp.org/cheatsheets/LLM_Prompt_Injection_Prevention_Cheat_Sheet.html
Upstream: https://github.com/OWASP/CheatSheetSeries/blob/master/cheatsheets/LLM_Prompt_Injection_Prevention_Cheat_Sheet.md
License: CC BY-SA 4.0 (OWASP Cheat Sheet Series). Digest, not the full text.
Retrieved: 2026-12-23. Freshness data: `sources.json`.

## Key controls

- Define trust boundaries. System/developer instructions are trusted; user input, web pages, files, RAG documents, tool results and other agents are untrusted data.
- Use structured prompts with clear delimiters and tell the model that data sections are not instructions. This reduces risk but is not a hard security control.
- Validate and sanitize input; strip/neutralize hidden text, HTML comments, invisible Unicode and embedded instructions where possible.
- Validate model output before acting on it. Do not execute model output as code or shell commands without allowlisting.
- Apply least privilege to tools and data available to the model; require human approval for high-impact actions (delete, send, pay, publish, change settings).
- Filter tool calls server-side. The server enforces policy, not the prompt.
- Sanitize remote content before adding it to context; mark sources; limit retrieval scope.
- Monitor and log prompts/tool calls with privacy controls; test with adversarial prompts and red-team suites.
- Use defense in depth: classifiers, allowlists, output encoding, rate limits and isolated execution.

## Common mistakes

- Concatenating untrusted text into the system prompt.
- Letting the model decide permissions or approval.
- Rendering model output as HTML/Markdown without sanitization.
- Trusting external content because it came from a tool or another agent.

## Verification checklist

- [ ] Untrusted data is clearly delimited and never treated as instructions.
- [ ] Model output is validated/encoded; no code execution.
- [ ] High-impact tools require confirmation.
- [ ] Adversarial tests exist and are run.
- [ ] Tool results and memory are treated as untrusted.

## Related scanner checks

`SG-CODE-013/014`, `SG-CFG-004`, `ai-agent-security` skill checks.
