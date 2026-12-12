"use client";

import { Check, X } from "lucide-react";
import { cn } from "@/lib/class-names";

export type StepState = "ok" | "running" | "fail" | "pending";

/** A step's 1.1rem circle, a deploy's and a server test's: done (filled success with a check),
 *  running (warning ring with a pulsing dot), failed (fail ring with a cross), pending (an input
 *  ring), skipped (the same, faded). */
export function StepMark({ state, className }: { state: StepState | "skip"; className?: string }) {
  return (
    <span
      aria-hidden
      className={cn(
        "flex size-[1.1rem] shrink-0 items-center justify-center rounded-full",
        className,
        state === "ok" && "bg-success text-background",
        state === "running" && "shadow-[inset_0_0_0_0.09375rem_var(--warning)]",
        state === "fail" && "text-destructive shadow-[inset_0_0_0_0.09375rem_var(--destructive)]",
        (state === "pending" || state === "skip") && "shadow-[inset_0_0_0_0.09375rem_var(--input)]",
        state === "skip" && "opacity-50",
      )}
    >
      {state === "ok" && <Check className="size-2.5" strokeWidth={3.5} />}
      {state === "running" && <span className="size-[0.4rem] animate-pulse rounded-full bg-warning" />}
      {state === "fail" && <X className="size-2.5" strokeWidth={3} />}
    </span>
  );
}
