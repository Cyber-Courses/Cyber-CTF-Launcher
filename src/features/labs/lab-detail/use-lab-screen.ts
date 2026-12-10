"use client";

import { useState } from "react";
import { screenOpenNative, screenWindow, type BrowserWarns, type Runtime } from "@/lib/tauri";
import { describeError } from "@/lib/errors";

/** A web console waiting for the player: the machine, and what the browser will warn about. */
export type PendingConsole = BrowserWarns & { machine: string };

/** Opens a lab machine's screen in its own window (its graphical console), or the VM in its
 *  hypervisor's own app. `runtime` is the lab's. Keeps why it failed, and which machine's app is
 *  opening (`opening`): the run reads the VM first, and the app gets a moment to fail, seconds on
 *  Hyper-V before its window shows. A web console the browser will warn about waits (`pending`)
 *  until the player opens it anyway (`confirmNative`) or cancels (`cancelNative`). */
export function useLabScreen(labId: string, title: string, runtime: Runtime) {
  const [error, setError] = useState<string | null>(null);
  const [opening, setOpening] = useState<string | null>(null);
  const [pending, setPending] = useState<PendingConsole | null>(null);
  const open = (machine: string) => {
    setError(null);
    screenWindow(labId, runtime, machine, title).catch((e: unknown) => {
      setError(describeError(e));
    });
  };
  const openNative = (machine: string, confirmed = false) => {
    setError(null);
    setPending(null);
    setOpening(machine);
    screenOpenNative(labId, runtime, machine, confirmed)
      .then((warns) => {
        if (warns) setPending({ ...warns, machine });
      })
      .catch((e: unknown) => {
        setError(describeError(e));
      })
      .finally(() => {
        setOpening((m) => (m === machine ? null : m));
      });
  };
  const confirmNative = () => {
    if (pending) openNative(pending.machine, true);
  };
  const cancelNative = () => {
    setPending(null);
  };
  return { open, openNative, opening, error, pending, confirmNative, cancelNative };
}
