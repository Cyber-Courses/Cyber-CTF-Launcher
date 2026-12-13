"use client";

import { useState } from "react";
import { NoticePanel } from "@/components/ui/notice-panel";
import { StatusDot } from "@/components/ui/status-pill";
import { HealthBanner } from "@/features/labs/lab-health";
import { interruptedNote } from "@/features/labs/lab-detail/lab-state";
import { FailureNotice, ReapFailedNotice, StatusReadNotice, useOpenServer } from "@/features/labs/lab-detail/failure-notice";
import { InterruptedNotice } from "@/features/labs/lab-detail/page-parts";
import { useLabState } from "@/features/labs/lab-store";
import { EngineStartNote } from "@/features/labs/lab-detail/start-engine-button";
import { useLabPage } from "@/features/labs/lab-detail/lab-page-context";
import { useT } from "@/lib/i18n";

/** The failure the lab's last operation ended on, until dismissed: for this failure only, the next
 *  one shows again. */
function LastFailure({ onOpenServer }: { onOpenServer: (() => void) | undefined }) {
  const { page, props: p } = useLabPage();
  const { s } = page;
  const failure = s.failure && s.failedOp ? { op: s.failedOp, message: s.failure, key: `${s.failedOp}|${String(s.startedAt ?? "")}|${s.failure}` } : null;
  const [dismissed, setDismissed] = useState<string | null>(null);
  if (!failure || failure.key === dismissed) return null;
  return (
    <FailureNotice
      title={p.lab.title}
      op={failure.op}
      message={failure.message}
      kind={s.failureKind}
      {...{ holder: s.failureHolder, operation: s.failureOperation }}
      // Random free ports fix a container clash here, not a VM here (fixed forwarded ports) nor a server run: there, free the port.
      canRandomPorts={s.isDocker && !s.remote && s.place !== "local_vm"}
      stillUp={failure.op === "stop" && s.running}
      onOpenServer={onOpenServer}
      onDismiss={() => {
        setDismissed(failure.key);
      }}
    />
  );
}

/** Under the header: the last operation's failure, an imported lab's `.ctf/` file that can't be
 *  read, a shell that failed to open, and the health banner (a container went down: say so,
 *  check it, offer a clean restart). */
export function LabNotices() {
  const { page, props: p } = useLabPage();
  const t = useT();
  const { s, shell, act } = page;
  // A read that failed while the lab's own operation runs isn't the lab's state: the operation's
  // progress is, and its own failure says what went wrong. The next read after it says the rest.
  const readError = useLabState("statusErrors")[p.lab.id];
  const statusError = s.deploying ? undefined : readError;
  const openServer = useOpenServer(p.status?.hostId);
  return (
    <>
      <InterruptedNotice note={interruptedNote(s, { busy: page.busy, hasMachines: !!p.status?.machines.length })} />
      <LastFailure onOpenServer={openServer} />
      <EngineStartNote engine={p.startableEngine} actions={page.engine} />
      {statusError !== undefined && (
        <StatusReadNotice title={p.lab.title} error={statusError} engineDown={p.dockerRunning === false} onOpenServer={openServer} />
      )}
      {p.status?.reapError && <ReapFailedNotice title={p.lab.title} error={p.status.reapError} />}
      {p.lab.imported?.problems.map((problem) => (
        <NoticePanel key={problem.file} tone="warn">
          {t("labs.detail.ctfUnreadable", { file: problem.file, error: problem.error })}
        </NoticePanel>
      ))}
      {shell.error && (
        <p className="-mt-2 flex items-center gap-2 text-[0.75rem] text-muted-foreground">
          <StatusDot tone="fail" /> {shell.error}
        </p>
      )}
      {s.running && s.down.length > 0 && (
        <HealthBanner
          down={s.down.map((m) => m.name)}
          check={page.check}
          busy={page.busy}
          resetting={page.resetting}
          // Reset starts the lab again from the catalogue: an imported lab isn't in it.
          onReset={
            p.lab.imported
              ? undefined
              : () => {
                  void page.reset();
                }
          }
          onResume={s.canResumeDown && p.onResume ? () => void act("resume") : undefined}
        />
      )}
    </>
  );
}
