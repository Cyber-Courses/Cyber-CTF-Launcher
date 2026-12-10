"use client";

import { StatusDot } from "@/components/ui/status-pill";
import { useT } from "@/lib/i18n";

/** Under the lab list: what each row's status dot means. The dots said it only in a tooltip on
 *  8 pixels, so a teal (solved) dot read as unexplained. */
export function DotKey() {
  const t = useT();
  return (
    <p aria-hidden className="flex flex-wrap items-center gap-x-4 gap-y-1 px-1 font-mono text-[0.6875rem] text-faint">
      <span className="inline-flex items-center gap-1.5">
        <StatusDot tone="ok" /> {t("labs.state.running")}
      </span>
      <span className="inline-flex items-center gap-1.5">
        <StatusDot tone="warn" /> {t("labs.state.working")}
      </span>
      <span className="inline-flex items-center gap-1.5">
        <StatusDot tone="fail" /> {t("labs.state.failed")}
      </span>
      <span className="inline-flex items-center gap-1.5">
        <span className="dot dot-jewel" /> {t("labs.state.solved")}
      </span>
    </p>
  );
}
