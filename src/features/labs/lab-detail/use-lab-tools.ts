"use client";

import { labTools, type LabTool, type Runtime } from "@/lib/tauri";
import { useRead } from "@/lib/use-read";

const NONE: LabTool[] = [];

/** The lab's observers (`tools:` in its spec), read once it runs: static addresses, so the
 *  last answer stays good across a stop and a start (shown while they are read again). `runtime`
 *  is the lab's declared one: the backend reads the form it was started in (a container lab run
 *  as one VM per machine has VM addresses). None while it doesn't run, or when they can't be read. */
export function useLabTools(labId: string, running: boolean, runtime: Runtime): LabTool[] {
  const read = useRead(running ? `${labId}\n${runtime}` : null, () => labTools(labId, runtime), "reading the lab's tools");
  return read.state === "read" ? read.value : NONE;
}
