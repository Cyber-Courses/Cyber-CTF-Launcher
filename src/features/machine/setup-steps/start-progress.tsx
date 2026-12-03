"use client";

import { Info } from "lucide-react";
import { Spinner } from "@/components/ui/spinner";

/** An engine's start as one row in its panel: a spinner (or, waiting on the player, an info
 *  mark), what happens, then any note under it in a quieter line. */
export function StartProgress({ lines, busy }: { lines: string[]; busy: boolean }) {
  const [first, ...notes] = lines;
  return (
    <div role="status" aria-live="polite" data-testid="install-hint" className="flex min-w-0 flex-1 gap-2.5">
      {busy ? <Spinner className="mt-0.5 size-4 shrink-0 text-primary" /> : <Info className="mt-0.5 size-4 shrink-0 text-primary" aria-hidden="true" />}
      <div className="min-w-0 space-y-1">
        <p className="text-[0.8125rem] font-medium text-foreground">{first}</p>
        {notes.map((line) => (
          <p key={line} className="text-[0.75rem] text-muted-foreground">
            {line}
          </p>
        ))}
      </div>
    </div>
  );
}
