import { readFileSync } from "node:fs";

import { describe, expect, it } from "vitest";
import { DOWNLOAD, forGitHub, notes, section } from "./notes.ts";

// Shaped as CHANGELOG.md is: Unreleased first, wrapped entries, a blank line between some.
const CHANGELOG = `# Changelog

## [Unreleased]

### Fixed

- **Not yet out.** Still on dev.

## [2.1.0] — 2026-12-13

### Added

- **XCP-ng hosts as servers.** Servers → Add a server → XCP-ng: the host's address and root's
  password, confirmed once.

- **Container labs run on servers.**

### Fixed

- **Stop cuts a launch short.** A Stop asked while the lab was still launching
  waited for the whole launch.
- **A typed answer is no longer wiped.**

## [2.0.1] — 2026-12-02

### Fixed

- **An older fix.**
`;

describe("release notes", () => {
  it("are the download line, then the version's own section with each entry on one line", () => {
    expect(notes(CHANGELOG, "2.1.0")).toEqual({
      found: true,
      text: `${DOWNLOAD}

## Added

- **XCP-ng hosts as servers.** Servers → Add a server → XCP-ng: the host's address and root's password, confirmed once.

- **Container labs run on servers.**

## Fixed

- **Stop cuts a launch short.** A Stop asked while the lab was still launching waited for the whole launch.
- **A typed answer is no longer wiped.**
`,
    });
  });

  it("take the last section up to the end of the file", () => {
    expect(section(CHANGELOG, "2.0.1")?.trim()).toBe("### Fixed\n\n- **An older fix.**");
  });

  it("are only the download line, said as such, for a version the changelog doesn't have", () => {
    expect(notes(CHANGELOG, "9.9.9")).toEqual({ found: false, text: `${DOWNLOAD}\n` });
  });

  it("keep a nested list's indentation", () => {
    expect(forGitHub("- **Parent.**\n    - a child\n- **Next.**")).toBe("- **Parent.**\n    - a child\n- **Next.**");
  });

  it("read the repository's changelog: its last release has a section, with no line left wrapped", () => {
    const changelog = readFileSync(new URL("../../CHANGELOG.md", import.meta.url), "utf8");
    const version = /^## \[(\d+\.\d+\.\d+)\]/m.exec(changelog)?.[1] ?? "";
    expect(version).not.toBe("");
    const { text, found } = notes(changelog, version);
    expect(found).toBe(true);
    expect(text.split("\n").filter((l) => /^ {2}\S/.test(l))).toEqual([]);
  });
});
