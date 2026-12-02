import { describe, expect, it } from "vitest";

import { addLcov, counts, main, parse, percent, relative, report, type Lines } from "./coverage-merge.ts";

/** An LCOV record of `path` with `lines` (number, hits). */
const lcov = (path: string, lines: [number, number][]) => [`SF:${path}`, ...lines.map(([n, h]) => `DA:${String(n)},${String(h)}`), "end_of_record"].join("\n");

describe("coverage-merge", () => {
  it("names each file from the crate, whichever system wrote its path", () => {
    expect(relative("/home/runner/work/x/src-tauri/src/lib.rs")).toBe("src/lib.rs");
    expect(relative("D:\\a\\x\\src-tauri\\src\\lib.rs")).toBe("src/lib.rs");
    expect(relative("other/file.rs")).toBe("other/file.rs");
  });

  it("counts a line covered when any system ran it, and every line any system compiled", () => {
    const merged: Lines = new Map();
    addLcov(
      merged,
      lcov("/l/src-tauri/src/a.rs", [
        [1, 1],
        [2, 0],
        [3, 0],
      ]),
    );
    // Windows ran line 2, and compiled a line of its own (4) it didn't run.
    addLcov(
      merged,
      `${lcov("C:\\w\\src-tauri\\src\\a.rs", [
        [2, 5],
        [3, 0],
        [4, 0],
      ])}\r\n`,
    );
    expect(counts(merged).total).toEqual({ covered: 2, lines: 4 });
    expect(percent(counts(merged).total)).toBe(50);
    expect(percent({ covered: 0, lines: 0 })).toBe(100);
    expect(report(merged)).toBe("merged Rust line coverage: 50.00% (2 of 4 lines)\n      2 missed   50.00%  src/a.rs");
    // A DA line outside a record is no file's.
    expect(counts(addLcov(new Map(), "DA:1,1")).total).toEqual({ covered: 0, lines: 0 });
  });

  it("lists the files not fully covered, the most missed first", () => {
    const merged = addLcov(
      new Map(),
      [
        lcov("src-tauri/a.rs", [[1, 0]]),
        lcov("src-tauri/b.rs", [
          [1, 0],
          [2, 0],
        ]),
        lcov("src-tauri/c.rs", [[1, 1]]),
      ].join("\n"),
    );
    const rows = report(merged).split("\n").slice(1);
    expect(rows.map((r) => r.trim().split(/\s+/).at(-1))).toEqual(["b.rs", "a.rs"]);
  });

  it("needs a floor and a report, and fails under the floor", () => {
    expect(parse(["a.lcov"])).toBe("--floor <percent> is required");
    expect(parse(["--floor", "90"])).toBe("name at least one LCOV report");
    expect(parse(["--floor", "90", "a", "b"])).toEqual({ floor: 90, paths: ["a", "b"] });
    const said: string[] = [];
    const reports: Record<string, string> = {
      "l.lcov": lcov("src-tauri/a.rs", [
        [1, 1],
        [2, 0],
      ]),
      "w.lcov": lcov("src-tauri/a.rs", [[2, 1]]),
    };
    const read = (p: string) => reports[p] ?? "";
    expect(main(["--floor", "100", "l.lcov", "w.lcov"], read, (l) => said.push(l))).toBe(0);
    expect(main(["--floor", "90", "l.lcov"], read, (l) => said.push(l))).toBe(1);
    expect(said.at(-1)).toBe("under the floor: 50.00% < 90%");
    expect(main(["l.lcov"], read, (l) => said.push(l))).toBe(2);
  });
});
