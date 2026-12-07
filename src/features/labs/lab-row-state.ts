import { lifecyclePhase } from "@/features/labs/lab-phase";
import { runsNativelyHere } from "@/features/labs/lab-runtime";
import type { Lab, LabRuntimeInfo } from "@/features/labs/use-labs";
import type { LabStatus } from "@/lib/tauri";
import type { LabOperation } from "@/features/labs/runs/operations";
import { mayRun, type Running, type RunningOf } from "@/features/labs/lab-running";

/** What a list knows of a row's lab beside its status, for the row to read in one piece. */
export type RowSituation = {
  /** Whether it runs, by the rule every screen goes by (`labRunning`). */
  runs: Running;
  /** This session runs an operation on it. */
  busy: boolean;
  /** The operation in flight while `busy` (launch, stop, shutdown…), for its label. */
  operation?: LabOperation;
  /** The backend deploys it (e.g. started before a reload), for the dot. */
  deploying: boolean;
  /** The player already solved it (website evidence). */
  solved: boolean;
  /** Its last start, from this window, failed (see `startFailed`): a red dot, "Failed to start". */
  failed: boolean;
  /** What this machine is missing to run it (see lab-readiness), or null. */
  setup: string | null;
  /** A cloud lab with no account of its cloud yet: the setup action connects one. */
  connectCloud: boolean;
};

/** A lab nothing is happening to, that this machine can run. */
export const IDLE_ROW: RowSituation = { runs: "no", busy: false, deploying: false, solved: false, failed: false, setup: null, connectCloud: false };

/** What a list row says the lab is doing, most pressing first. */
export type RowPhase = "busy" | "starting" | "running" | "failed" | "unknown" | "paused" | "shutDown" | "solved" | "notStarted";

export function rowPhase({
  status,
  runs,
  busy,
  deploying,
  solved,
  failed = false,
}: Pick<RowSituation, "runs" | "busy" | "deploying" | "solved"> & Partial<Pick<RowSituation, "failed">> & { status: LabStatus | undefined }): RowPhase {
  const phase = lifecyclePhase({ busy, running: runs, starting: deploying, failed, parked: status?.parked });
  return phase ?? (solved ? "solved" : "notStarted");
}

/** Whether a row's lab runs, is parked (how), and runs emulated here. */
export function rowFacts({
  runtime: rt,
  status,
  runs,
  hostArch,
  emulates,
}: {
  runtime: LabRuntimeInfo | null;
  status: LabStatus | undefined;
  runs: Running;
  hostArch: string;
  /** An emulator (QEMU) is ready here. */
  emulates: boolean;
}) {
  const native = runsNativelyHere(rt, hostArch);
  return {
    // Emulated only where it actually runs here: containers always, VMs with an emulator ready.
    emulated: !native && (rt?.runtime !== "VM" || emulates),
    running: runs === "yes",
    parked: runs === "no" && (status?.parked ?? null),
  };
}

/** The ids of labs that run, or may (`labRunning`), that the catalogue doesn't list: all of them
 *  while it can't be loaded. They still run, and still count. `known`: the labs anything is known
 *  of (read, or seen up by the scan). */
export function runningUnlisted(labs: Lab[] | null, known: Iterable<string>, runningOf: RunningOf): string[] {
  const listed = new Set((labs ?? []).map((l) => l.id));
  return [...new Set(known)].filter((id) => !listed.has(id) && mayRun(runningOf(id))).sort();
}
