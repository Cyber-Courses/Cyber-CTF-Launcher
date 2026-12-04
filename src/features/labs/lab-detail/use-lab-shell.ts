"use client";

import { useState } from "react";
import { labAttackShell, terminalWindow, type Runtime } from "@/lib/tauri";
import { getAttackShellSystem } from "@/lib/settings";
import { describeError } from "@/lib/errors";

/** Opens a shell into the lab's attack box where Settings say: the app's own shell window (the
 *  default; it offers the system terminal too), or the system's terminal app. `runtime` is the
 *  lab's. Keeps why it failed. */
export function useLabShell(labId: string, title: string, runtime: Runtime) {
  const [error, setError] = useState<string | null>(null);
  const open = () => {
    setError(null);
    const opened = getAttackShellSystem() ? labAttackShell(labId, runtime) : terminalWindow(labId, runtime, title);
    opened.catch((e: unknown) => {
      setError(describeError(e));
    });
  };
  return { open, error };
}
