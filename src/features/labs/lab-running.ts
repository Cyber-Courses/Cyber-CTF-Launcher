"use client";

import { useCallback, useMemo } from "react";
import { errorCode } from "@/lib/errors";
import type { LabStatus } from "@/lib/tauri";
import { useLabState } from "@/features/labs/lab-store";

/** Whether a lab runs: "unknown" when nothing current says either way. */
export type Running = "yes" | "no" | "unknown";
/** Whether the lab of an id runs (see `labRunning`). */
export type RunningOf = (id: string) => Running;

/** What is known of one lab that says whether it runs. */
export type RunningFacts = {
  status: LabStatus | undefined;
  /** Why its last status read failed (`undefined`: it didn't, or it was never read). */
  readError: unknown;
  /** The core's scan sees it up. */
  scanned: boolean;
};

/**
 * Whether a lab runs: the one rule the sidebar, the lists, the Overview and the lab page go by,
 * so none says "running" beside another's "not started".
 * - Its last read failed because Docker is down: its containers aren't up, whatever an older
 *   status said ("no").
 * - Else its last status says, kept through a read that failed otherwise (a blip).
 * - Else (no status: its read failed, or a lab no screen lists and so nobody reads) a failed read
 *   or the scan seeing it up leaves it "unknown": the scan counts what a failed start left up
 *   too, so it never says a lab runs.
 */
export function labRunning({ status, readError, scanned }: RunningFacts): Running {
  if (readError !== undefined && errorCode(readError) === "dockerNotRunning") return "no";
  if (status) return status.running ? "yes" : "no";
  return readError !== undefined || scanned ? "unknown" : "no";
}

/** `labRunning` for each lab, over what the store knows now. */
export function useRunningOf(): RunningOf {
  const statuses = useLabState("statuses");
  const statusErrors = useLabState("statusErrors");
  const scanRunning = useLabState("scanRunning");
  return useCallback(
    (id: string) => labRunning({ status: statuses[id], readError: statusErrors[id], scanned: scanRunning.has(id) }),
    [statuses, statusErrors, scanRunning],
  );
}

/** `labRunning` for one lab, `status` as the caller has it. */
export function useLabRuns(id: string, status: LabStatus | undefined): Running {
  const readError = useLabState("statusErrors")[id];
  const scanned = useLabState("scanRunning").has(id);
  return labRunning({ status, readError, scanned });
}

/** The labs anything is known of: read (or their read failed), or seen up by the scan. */
export function useKnownLabs(): string[] {
  const statuses = useLabState("statuses");
  const statusErrors = useLabState("statusErrors");
  const scanRunning = useLabState("scanRunning");
  return useMemo(() => [...new Set([...Object.keys(statuses), ...Object.keys(statusErrors), ...scanRunning])], [statuses, statusErrors, scanRunning]);
}

/** A lab that runs or may: listed among the running, never offered a start that would collide. */
export const mayRun = (r: Running) => r !== "no";
