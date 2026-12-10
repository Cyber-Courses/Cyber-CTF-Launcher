"use client";

import { useEffect } from "react";
import { reopenAtNextSignIn, type SetupAction, type SystemReport } from "@/lib/tauri";
import { ignore } from "@/lib/failure";

// While the core's plan waits for a restart or a new login (WSL 2 or Hyper-V turned on, a group
// joined), the app asks to be opened once at the next sign-in, on every system: the setup then
// picks up where it was, without the player looking for the app.

/** Whether some part of the plan waits for the player to restart or sign in again. */
export function waitsForSignIn(report: SystemReport | null): boolean {
  if (!report) return false;
  const { setup } = report;
  const actions: SetupAction[] = [...setup.wsl, ...setup.engines.flatMap((e) => e.actions), ...setup.hypervisors.flatMap((h) => [...h.get, ...h.vagrant])];
  return actions.some((a) => a.kind === "restart" || a.kind === "relogin");
}

/** Asks for the reopen at sign-in each time the plan starts waiting for one. */
export function useReopenAtSignIn(report: SystemReport | null) {
  const waits = waitsForSignIn(report);
  useEffect(() => {
    if (waits) reopenAtNextSignIn().catch(ignore("a convenience: the player opens the app themselves"));
  }, [waits]);
}
