"use client";

import { Trophy } from "lucide-react";
import { Badge } from "@/components/ui/badge";
import { PanelHeader } from "@/components/ui/panel";
import type { LabProgress } from "@/features/labs/objectives/objectives";
import { useT } from "@/lib/i18n";

/** The header (required solved, or Completed), the progress bar and the completion note. A lab's
 *  only challenge (`alone`) is "Objective", without a count or a bar: 0/1 says nothing. */
export function ObjectivesProgress({ progress, alone }: { progress: LabProgress; alone: boolean }) {
  const t = useT();
  const total = progress.requiredTotal;
  const done = Math.min(progress.requiredSolved, total);
  const pct = total ? Math.round((done / total) * 100) : 0;
  return (
    <>
      <PanelHeader
        title={t(alone ? "labs.objectives.titleOne" : "labs.objectives.title")}
        meta={progress.completed || alone ? undefined : t("labs.objectives.required", { solved: done, total })}
        action={
          progress.completed ? (
            <Badge variant="success" dot>
              {t("labs.objectives.completed")}
            </Badge>
          ) : undefined
        }
      />
      {total > 0 && !alone && (
        <div
          className="h-0.5 w-full bg-border"
          role="progressbar"
          aria-label={t("labs.objectives.progress")}
          aria-valuemin={0}
          aria-valuemax={total}
          aria-valuenow={done}
        >
          <div className="meter-fill h-full transition-[width] duration-500" style={{ width: `${String(pct)}%` }} />
        </div>
      )}
      {progress.completed && (
        <div className="flex items-center gap-2.5 border-b border-border px-4 py-3 text-[0.8125rem] text-foreground">
          <Trophy className="size-4 shrink-0 text-success" aria-hidden />
          {t("labs.objectives.completedNote")}
        </div>
      )}
    </>
  );
}
