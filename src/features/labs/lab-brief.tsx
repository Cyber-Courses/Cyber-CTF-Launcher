"use client";

import { Markdown } from "@/components/ui/markdown";
import { Panel, PanelHeader } from "@/components/ui/panel";
import { Spinner } from "@/components/ui/spinner";
import { PROSE } from "@/components/ui/screen-width";
import { apiQuery } from "@/lib/tauri";
import { cn } from "@/lib/class-names";
import { useT } from "@/lib/i18n";
import { useRead } from "@/lib/use-read";

/** The lab's brief (markdown from CyberBackend). A lab without one shows no panel at all; a
 *  failed read is said as one, never taken for a lab without a brief. */
export function LabBrief({ labId }: { labId: string }) {
  const t = useT();
  // Kept with the lab it is for: a read for a lab no longer shown is never shown (the brief shows
  // as loading until its own).
  const read = useRead(
    labId,
    () => apiQuery<{ labs: { contentMd: string | null }[] }>("labBrief", { id: labId }).then((d) => d.labs[0]?.contentMd ?? null),
    "reading the lab's brief",
  );
  // No brief (none, or only blank lines): nothing to show, so no panel.
  if (read.state === "read" && !read.value?.trim()) return null;
  return (
    <Panel>
      <PanelHeader title={t("labs.brief.title")} />
      <div className="p-4">
        {read.state !== "read" && read.state !== "failed" ? (
          <div className="flex items-center gap-2 text-[0.8125rem] text-muted-foreground">
            <Spinner className="size-3.5" /> {t("labs.brief.loading")}
          </div>
        ) : read.state === "failed" ? (
          <p className="text-[0.8125rem] text-muted-foreground">{t("labs.brief.readFailed", { why: read.error })}</p>
        ) : (
          <Markdown content={read.value ?? ""} className={cn("space-y-3 text-[0.8125rem] leading-relaxed text-foreground", PROSE)} />
        )}
      </div>
    </Panel>
  );
}
