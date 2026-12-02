"use client";

import { useEffect } from "react";
import { Button } from "@/components/ui/button";
import { restartOnUpdate } from "@/lib/install-update";
import { checkOnLaunch, installUpdate, useUpdateCheck } from "@/lib/update-check";
import { useLabsBusy } from "@/features/labs/runs/operations";
import { cn } from "@/lib/class-names";
import { useT } from "@/lib/i18n";

type Phase = "idle" | "downloading" | "ready" | "error";

/** The update found on launch (null: none, or no check in a dev build), where its install is,
 *  and the install itself: this window's update check (`@/lib/update-check`), as the banner says
 *  it. */
function useUpdate() {
  useEffect(checkOnLaunch, []);
  const { upd, installFailed } = useUpdateCheck();
  const update = "update" in upd ? upd.update : null;
  const phase: Phase = upd.phase === "installing" ? "downloading" : upd.phase === "installed" ? "ready" : installFailed ? "error" : "idle";
  const install = installUpdate;
  return { update, phase, install };
}

/**
 * Checks for an update on launch (via plugins.updater) and offers a one-click install.
 * Silent when up to date, when the check fails (offline), in dev builds, and when updates come from
 * elsewhere (the organization or a package manager: `managedSettings`). After install the app relaunches
 * itself through a tiny command (no process plugin needed); Restart now is the fallback.
 */
export function UpdateBanner() {
  const t = useT();
  const { update, phase, install } = useUpdate();
  // Installing quits every Cyber CTF process, the runner service included (the installer ends
  // them by name on Windows), so an update waits for every lab operation to finish.
  const busy = useLabsBusy();

  if (!update) return null;

  return (
    <div role="status" className="flex h-10 shrink-0 items-center gap-2.5 border-b border-border bg-jewel/[0.06] px-6 text-[0.8125rem]">
      <span aria-hidden className={cn("size-1.5 shrink-0 rounded-full", phase === "error" ? "bg-destructive" : "bg-jewel")} />
      <span className="min-w-0 flex-1 truncate text-foreground">
        <UpdateMessage phase={phase} busy={busy} version={update.version} />
      </span>
      {phase === "ready" ? (
        <Button
          variant="outline"
          size="xs"
          onClick={() => {
            void restartOnUpdate();
          }}
        >
          {t("shell.update.restartNow")}
        </Button>
      ) : (
        <Button
          variant="outline"
          size="xs"
          onClick={() => {
            void install();
          }}
          disabled={phase === "downloading" || busy}
        >
          {phase === "downloading" ? t("shell.update.updating") : t("shell.update.update")}
        </Button>
      )}
    </div>
  );
}

/** What the banner says: installed, failed, waiting for the deploys, or the version on offer. */
function UpdateMessage({ phase, busy, version }: { phase: Phase; busy: boolean; version: string }) {
  const t = useT();
  if (phase === "ready") return t("shell.update.installed");
  if (phase === "error") return t("shell.update.failed");
  if (busy && phase === "idle") return t("shell.update.waitForLabs");
  return t.rich("shell.update.available", { version: (v) => <span className="font-mono text-[0.75rem]">{v}</span> }, { version });
}
