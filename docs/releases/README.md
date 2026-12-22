# Release notes

One file per release tag: `docs/releases/<tag>.md` (for example `v0.1.3.md`).

- Write the file and commit it before pushing the tag.
- Use simple Markdown: short paragraphs and `- ` bullets. Avoid headings, bold,
  inline code and links, because the same text is shown as plain text in the app
  (Settings → System → Release notes).
- The Release workflow uses the text as the GitHub release body and as the
  `notes` field of `latest.json`.
- If the file is missing, the workflow falls back to the commit subjects since
  the previous tag.
