#!/usr/bin/env node
// Builds the release notes for a tag. The source, in order, is:
//   1. docs/releases/<tag>.md (simple Markdown, committed before the tag)
//   2. the commit subjects since the previous tag
//
// The text is exposed as the step output "body" (GITHUB_OUTPUT). The workflow
// passes it to tauri-action as releaseBody, so tauri-action writes the same
// notes into the GitHub release body and into the "notes" field of latest.json,
// which the app shows in Settings -> System under Release notes.

import { execFileSync } from "node:child_process";
import { appendFileSync, existsSync, readFileSync } from "node:fs";
import { join } from "node:path";

function git(args) {
  return execFileSync("git", args, { encoding: "utf8", stdio: ["ignore", "pipe", "ignore"] }).trim();
}

function gitOrNull(args) {
  try {
    return git(args);
  } catch {
    return null;
  }
}

function notesFromCommits(tag) {
  const rev = gitOrNull(["rev-parse", "--verify", `${tag}^{commit}`]) ? tag : "HEAD";
  const previous = gitOrNull(["describe", "--tags", "--abbrev=0", "--exclude", tag, `${rev}^`]);
  const range = previous ? `${previous}..${rev}` : rev;
  const log = gitOrNull(["log", "--no-merges", "--pretty=format:- %s", range]) ?? "";
  const lines = log
    .split("\n")
    .map((line) => line.trim())
    .filter(Boolean);
  if (lines.length === 0) return "Maintenance and bug fixes.";
  return `Changes in this release:\n\n${lines.join("\n")}`;
}

const tag = process.argv[2] || process.env.GITHUB_REF_NAME;
if (!tag) {
  console.error("Usage: release-notes.mjs <tag>");
  process.exit(1);
}

const notesPath = join("docs", "releases", `${tag}.md`);
let markdown;
let source;
if (existsSync(notesPath) && readFileSync(notesPath, "utf8").trim() !== "") {
  markdown = readFileSync(notesPath, "utf8").replace(/\r\n?/g, "\n").trim();
  source = notesPath;
} else {
  markdown = notesFromCommits(tag).trim();
  source = "commit subjects since the previous tag";
}

if (!markdown) {
  console.error("Release notes are empty.");
  process.exit(1);
}

if (process.env.GITHUB_OUTPUT) {
  appendFileSync(
    process.env.GITHUB_OUTPUT,
    `body<<__RELEASE_NOTES_BODY__\n${markdown}\n__RELEASE_NOTES_BODY__\n`,
  );
}

console.log(`Release notes for ${tag} from ${source}: ${markdown.length} characters.`);
