import type { ReactNode } from "react";

// GFM tables for the Markdown renderer (markdown.tsx), which reads their lines.

type Align = "left" | "center" | "right" | undefined;

/** A table row's cells: split on `|` (an escaped `\|` is one), its outer pipes dropped. */
function cells(line: string): string[] {
  const row = line
    .trim()
    .replace(/^\|/, "")
    .replace(/(?<!\\)\|$/, "");
  return row.split(/(?<!\\)\|/).map((c) => c.trim().replace(/\\\|/g, "|"));
}

/** A delimiter row's (`| --- | :---: |`) column alignments, or null when `line` isn't one. */
function alignments(line: string | undefined): Align[] | null {
  if (line?.includes("-") !== true) return null;
  const row = cells(line);
  if (!row.every((c) => /^:?-+:?$/.test(c))) return null;
  return row.map((c) => (c.startsWith(":") && c.endsWith(":") ? "center" : c.endsWith(":") ? "right" : c.startsWith(":") ? "left" : undefined));
}

/** Whether a table starts at `i`: a row with a pipe, then a delimiter row of as many columns. */
export const startsTable = (lines: string[], i: number) => lines[i].includes("|") && alignments(lines[i + 1])?.length === cells(lines[i]).length;

const TH = "border-b border-border px-3 py-1.5 text-left font-semibold text-foreground";
const TD = "border-b border-border px-3 py-1.5 align-top";

/** A table from its header, delimiter and body lines, each cell's text through `inline`. A row's
 *  missing cells are empty and its extra ones dropped, as GFM does; a wide table scrolls in its
 *  own box. */
export function Table({
  header,
  delimiter,
  rows,
  inline,
}: {
  header: string;
  delimiter: string;
  rows: string[];
  inline: (text: string, key: string) => ReactNode;
}) {
  const head = cells(header);
  const align = alignments(delimiter) ?? [];
  const row = (line: string) => {
    const c = cells(line);
    return head.map((_, j) => c[j] ?? "");
  };
  return (
    <div className="overflow-x-auto">
      <table className="w-full border-collapse text-left">
        <thead>
          <tr>
            {head.map((h, j) => (
              <th key={j} className={TH} style={{ textAlign: align[j] }}>
                {inline(h, `h${String(j)}`)}
              </th>
            ))}
          </tr>
        </thead>
        <tbody>
          {rows.map((l, r) => (
            <tr key={r}>
              {row(l).map((c, j) => (
                <td key={j} className={TD} style={{ textAlign: align[j] }}>
                  {inline(c, `${String(r)}-${String(j)}`)}
                </td>
              ))}
            </tr>
          ))}
        </tbody>
      </table>
    </div>
  );
}
