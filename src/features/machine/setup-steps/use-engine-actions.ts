"use client";

import { useState } from "react";
import { dockerStartEngine, dockerUseEngine, type DockerEngine } from "@/lib/tauri";
import { tell } from "@/lib/failure";
import { useT } from "@/lib/i18n";
import { describeError, errorCode } from "@/lib/errors";

/** Switch Docker to an engine already running, or start the installed one that is stopped. Both
 *  re-read the machine when done. */
export function useEngineActions(onRefresh: () => void) {
  const t = useT();
  // Several engines can run at once; Docker talks to one. Switching = `docker context use`.
  const [switching, setSwitching] = useState(false);
  const switchTo = (engine: DockerEngine) => {
    setSwitching(true);
    dockerUseEngine(engine)
      .catch(tell(t("machine.errors.switchEngine")))
      .finally(() => {
        setSwitching(false);
        onRefresh();
      });
  };
  // Installed but stopped: start it from here instead of sending the player to do it.
  const [starting, setStarting] = useState(false);
  // Kept with the engine it is about: another engine picked since doesn't show this one's failure.
  // `waiting`: Docker Desktop waits for the player to accept its agreement in its own window,
  // which nothing accepts for them: a hint of what to do, not a failure.
  const [startFailure, setStartFailure] = useState<{ engine: DockerEngine; message: string; waiting: boolean } | null>(null);
  const startError = (engine: DockerEngine) => (startFailure?.engine === engine && !startFailure.waiting ? startFailure.message : null);
  const waitingForAgreement = (engine: DockerEngine) => startFailure?.engine === engine && startFailure.waiting;
  // The engine whose start has ended (worked or not): its Linux group notes wait for it.
  const [tried, setTried] = useState<DockerEngine | null>(null);
  const startTried = (engine: DockerEngine) => tried === engine;
  // Whether it started: what comes after it (a lab's start) waits for it.
  const start = (engine: DockerEngine): Promise<boolean> => {
    setStarting(true);
    setStartFailure(null);
    return dockerStartEngine(engine)
      .then(() => true)
      .catch((e: unknown) => {
        setStartFailure({ engine, message: describeError(e), waiting: errorCode(e) === "dockerDesktopAgreement" });
        return false;
      })
      .finally(() => {
        setStarting(false);
        setTried(engine);
        onRefresh();
      });
  };
  return { switching, switchTo, starting, startError, waitingForAgreement, startTried, start };
}
export type EngineActions = ReturnType<typeof useEngineActions>;
