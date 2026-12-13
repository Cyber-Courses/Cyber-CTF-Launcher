// A release's notes on GitHub, from CHANGELOG.md: the download line, then the version's own
// section (its Added, Changed and Fixed). release.yml's publish job writes them before the release
// goes live. Each entry is joined onto one line, as GitHub shows a release's line breaks as they
// are, and the section's ### headings become ##, the release's top level.
//
//   node --experimental-strip-types scripts/release/notes.ts 2.1.0 [CHANGELOG.md]
//
// Prints the notes. With no section for the version, prints only the download line and warns on
// stderr: the release still goes out (the release check already refuses a version without one).
import { readFileSync } from "node:fs";

import { helpAsked } from "../lib/cli.ts";

/** What every release's notes start with. */
export const DOWNLOAD = "Download the installer for your platform below.";

/** The body of `version`'s section in a Keep a Changelog file's text (`## [2.1.0] — date` up to
 *  the next `## `), or null when it has none. */
export function section(changelog: string, version: string): string | null {
  const lines = changelog.split("\n");
  const start = lines.findIndex((l) => l.startsWith(`## [${version}]`));
  if (start < 0) return null;
  const rest = lines.slice(start + 1);
  const end = rest.findIndex((l) => l.startsWith("## "));
  return (end < 0 ? rest : rest.slice(0, end)).join("\n");
}

/** `body` for GitHub: a list entry's wrapped lines (indented two spaces) joined onto it, the
 *  headings one level up, and runs of blank lines kept to one. */
export function forGitHub(body: string): string {
  const out: string[] = [];
  for (const line of body.split("\n")) {
    const last = out.length - 1;
    if (/^ {2}\S/.test(line) && last >= 0 && out[last].trim() !== "") {
      out[last] += ` ${line.trim()}`;
    } else {
      out.push(line.replace(/^### /, "## "));
    }
  }
  return out
    .join("\n")
    .replace(/\n{3,}/g, "\n\n")
    .trim();
}

/** The notes of `version`'s release, and whether the changelog had its section. */
export function notes(changelog: string, version: string): { text: string; found: boolean } {
  const body = section(changelog, version);
  const kept = body === null ? "" : forGitHub(body);
  return { text: kept ? `${DOWNLOAD}\n\n${kept}\n` : `${DOWNLOAD}\n`, found: body !== null };
}

if (process.argv[1]?.endsWith("notes.ts") && !helpAsked(import.meta.url, process.argv.slice(2))) {
  const [version, file = "CHANGELOG.md"] = process.argv.slice(2);
  if (!version) {
    console.error("usage: notes.ts <version> [CHANGELOG.md]");
    process.exit(2);
  }
  const { text, found } = notes(readFileSync(file, "utf8"), version.replace(/^v/, ""));
  if (!found) console.error(`${file} has no ## [${version}] section: the notes are only the download line.`);
  process.stdout.write(text);
}
