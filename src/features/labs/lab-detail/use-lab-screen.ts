"use client";

import { useState } from "react";
import { screenOpenNative, screenWindow, type Runtime } from "@/lib/tauri";
import { describeError } from "@/lib/errors";

/** Opens a lab machine's screen in its own window (its graphical console), or the VM in its
 *  hypervisor's own app. `runtime` is the lab's. Keeps why it failed, and which machine's app is
 *  opening (`opening`): the run reads the VM first, and the app gets a moment to fail, seconds on
 *  Hyper-V before its window shows. */
export function useLabScreen(labId: string, title: string, runtime: Runtime) {
  const [error, setError] = useState<string | null>(null);
  const [opening, setOpening] = useState<string | null>(null);
  const open = (machine: string) => {
    setError(null);
    screenWindow(labId, runtime, machine, title).catch((e: unknown) => {
      setError(describeError(e));
    });
  };
  const openNative = (machine: string) => {
    setError(null);
    setOpening(machine);
    screenOpenNative(labId, runtime, machine)
      .catch((e: unknown) => {
        setError(describeError(e));
      })
      .finally(() => {
        setOpening((m) => (m === machine ? null : m));
      });
  };
  return { open, openNative, opening, error };
}
