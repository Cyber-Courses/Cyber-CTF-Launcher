"use client";

import type { RowContext } from "@/features/labs/labs-list";
import type { useLabActions } from "@/features/labs/use-lab-actions";
import type { Lab } from "@/features/labs/use-labs";
import type { Park } from "@/lib/tauri";
import { useStableCallback } from "@/lib/use-stable-callback";

/** What a screen's lab rows read from it: its labs' state, and the actions a row starts. */
export type RowSource = Pick<RowContext, "statuses" | "runningOf" | "completed" | "operations" | "servers"> & {
  actions: Pick<ReturnType<typeof useLabActions>, "runs" | "remove" | "resume" | "park">;
};

/** How a screen shows its rows: the machine they run on, the sign-in, and what opening one does. */
export type RowView = Pick<RowContext, "report" | "loggedIn" | "hostArch" | "emulates"> & {
  onLogin?: () => Promise<boolean>;
  /** Whether the rows offer the sign-in (the Overview's signed out; the Labs list's, whose banner
   *  signs in, only while signed in). */
  rowsSignIn: boolean;
  open: (lab: Lab) => void;
};

/** The rows' context, the Labs list's and the Overview's alike (they show the same row): the
 *  screen's state, and the same handlers on every render, so the memoized rows re-render only
 *  when their lab changes. */
export function useRowContext(source: RowSource, view: RowView): RowContext {
  const { actions } = source;
  const onOpen = useStableCallback((lab: Lab) => {
    view.open(lab);
  });
  const onStop = useStableCallback((lab: Lab) => void actions.remove(lab));
  const onResume = useStableCallback((lab: Lab) => void actions.resume(lab));
  const onPark = useStableCallback((lab: Lab, mode: Park) => void actions.park(lab, mode));
  const login = useStableCallback(() => view.onLogin?.() ?? Promise.resolve(false));
  return {
    statuses: source.statuses,
    runningOf: source.runningOf,
    runs: actions.runs,
    completed: source.completed,
    operations: source.operations,
    report: view.report,
    servers: source.servers,
    loggedIn: view.loggedIn,
    onLogin: view.rowsSignIn && view.onLogin ? login : undefined,
    hostArch: view.hostArch,
    emulates: view.emulates,
    onOpen,
    onStop,
    onPark,
    onResume,
  };
}

/** Whether `lab` is busy where a row offers to start or stop it: a run of this window's, or an
 *  operation on it in flight anywhere (another window's, one still running after a reload). */
export function rowBusy(ctx: RowContext, lab: Lab): boolean {
  return !!ctx.runs[lab.id]?.busy || ctx.operations.has(lab.id);
}
