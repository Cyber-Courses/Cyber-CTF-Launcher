// Merges the Rust line coverage each system measured (cargo llvm-cov's LCOV, one file per system)
// into one figure: a line counts as covered when a test runs it on any of them. Each system
// compiles its own platform code, so each one's report holds lines the others don't; the merged
// report holds every line any of them compiled. Held to a floor, it is the gate's coverage-rust.
//
//   node --experimental-strip-types scripts/release/coverage-merge.ts --floor 90.5 linux.lcov macos.lcov windows.lcov
//
// Prints the merged total, then the files with lines no system's tests ran (fewest covered first).
// Exit status: 1 under the floor, 2 for a usage error, else 0.
import { readFileSync } from "node:fs";

import { helpAsked } from "../lib/cli.ts";

/** Each file's lines (by number) and whether a test ran each: the source path relative to
 *  `src-tauri/`, with `/` whatever system wrote it. */
export type Lines = Map<string, Map<number, boolean>>;

/** Where a source path starts being the crate's own: what comes after `src-tauri/` (or `src-tauri\`). */
export function relative(path: string): string {
  const unix = path.replaceAll("\\", "/");
  const at = unix.lastIndexOf("src-tauri/");
  return at === -1 ? unix : unix.slice(at + "src-tauri/".length);
}

/** Adds an LCOV report's lines to `into`: a line is covered once any report says it ran. */
export function addLcov(into: Lines, lcov: string): Lines {
  let file: Map<number, boolean> | undefined;
  for (const line of lcov.split(/\r?\n/)) {
    if (line.startsWith("SF:")) {
      const path = relative(line.slice(3));
      file = into.get(path) ?? new Map<number, boolean>();
      into.set(path, file);
    } else if (line.startsWith("DA:") && file) {
      const [number, hits] = line.slice(3).split(",");
      const n = Number(number);
      file.set(n, (file.get(n) ?? false) || Number(hits) > 0);
    } else if (line === "end_of_record") {
      file = undefined;
    }
  }
  return into;
}

/** A file's (or the total's) covered lines out of its lines. */
export interface Count {
  covered: number;
  lines: number;
}

/** The merged report's counts: each file's, and the total. */
export function counts(merged: Lines): { files: Map<string, Count>; total: Count } {
  const files = new Map<string, Count>();
  const total: Count = { covered: 0, lines: 0 };
  for (const [path, lines] of merged) {
    const covered = [...lines.values()].filter(Boolean).length;
    files.set(path, { covered, lines: lines.size });
    total.covered += covered;
    total.lines += lines.size;
  }
  return { files, total };
}

/** `count` as a percentage, two decimals (100 for no lines). */
export function percent(count: Count): number {
  return count.lines === 0 ? 100 : Math.floor((count.covered / count.lines) * 10_000) / 100;
}

/** The report: the total, then each file not fully covered, the most missed lines first. */
export function report(merged: Lines): string {
  const { files, total } = counts(merged);
  const partial = [...files].filter(([, c]) => c.covered < c.lines).sort(([, a], [, b]) => b.lines - b.covered - (a.lines - a.covered));
  const rows = partial.map(([path, c]) => `  ${String(c.lines - c.covered).padStart(5)} missed  ${percent(c).toFixed(2).padStart(6)}%  ${path}`);
  return [`merged Rust line coverage: ${percent(total).toFixed(2)}% (${String(total.covered)} of ${String(total.lines)} lines)`, ...rows].join("\n");
}

/** Reads `--floor <percent>` and the reports' paths from `args`; an error message when they're wrong. */
export function parse(args: readonly string[]): { floor: number; paths: string[] } | string {
  const at = args.indexOf("--floor");
  const floor = at === -1 ? NaN : Number(args[at + 1]);
  const paths = args.filter((_, i) => i !== at && i !== at + 1);
  if (Number.isNaN(floor)) return "--floor <percent> is required";
  if (paths.length === 0) return "name at least one LCOV report";
  return { floor, paths };
}

/** Runs the merge on `args`: its exit status. */
export function main(
  args: readonly string[],
  read: (path: string) => string = (p) => readFileSync(p, "utf8"),
  print: (line: string) => void = console.log,
): number {
  const parsed = parse(args);
  if (typeof parsed === "string") {
    print(parsed);
    return 2;
  }
  const merged = parsed.paths.reduce<Lines>((into, path) => addLcov(into, read(path)), new Map());
  print(report(merged));
  const total = percent(counts(merged).total);
  if (total < parsed.floor) {
    print(`under the floor: ${total.toFixed(2)}% < ${String(parsed.floor)}%`);
    return 1;
  }
  return 0;
}

if (import.meta.url === `file://${process.argv[1]}`) {
  const args = process.argv.slice(2);
  if (!helpAsked(import.meta.url, args)) process.exitCode = main(args);
}
