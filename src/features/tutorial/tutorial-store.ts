"use client";

import { useSyncExternalStore } from "react";
import { oneOf, readStored, storedValueWatch, writeStored } from "@/lib/local-store";
import { tutorialStart } from "@/lib/tauri";
import { tell } from "@/lib/failure";
import { translate } from "@/lib/i18n";
import { registerReset } from "@/lib/module-state";
import { refreshImported } from "@/features/labs/imported-labs";

// The tutorial: a guided first lab. Where the player is in it is saved on this computer, so a
// restart in the middle picks it up; the start itself (the lab being deployed) is this window's
// alone, since a restart ends it.

/** The first lab's id: the lab shipped in the app, imported under its name (`first-lab`). */
export const TUTORIAL_LAB = "local-first-lab";

const KEY = "cyberctf.tutorial";
/** What is saved: the tour's steps once the lab is up (reach the attack box, read the flag, end
 *  the lab), then how the tutorial ended. */
const SAVED = ["lab", "flag", "end", "done", "dismissed"] as const;

/** `idle`: never started (it is offered). `starting`: the lab is being deployed. */
type TutorialStage = "idle" | "starting" | (typeof SAVED)[number];
export type Tutorial = { stage: TutorialStage; /** The deploy's last log line, while starting. */ line: string | null };

const { subscribe, changed } = storedValueWatch(KEY);
let starting: { line: string | null } | null = null;
let shown: Tutorial | null = null;

/** Storage that can't be read reads as dismissed: the offer doesn't come back every launch. */
const saved = () => oneOf(readStored(KEY, "dismissed"), SAVED);

function snapshot(): Tutorial {
  const stage: TutorialStage = starting ? "starting" : (saved() ?? "idle");
  const line = starting?.line ?? null;
  if (shown?.stage !== stage || shown.line !== line) shown = { stage, line };
  return shown;
}

const NOT_OFFERED: Tutorial = { stage: "dismissed", line: null };

/** Where the player is in the tutorial. */
export const useTutorial = (): Tutorial => useSyncExternalStore(subscribe, snapshot, () => NOT_OFFERED);

/** Moves the tutorial to `stage`: its next step, or its end (done, or skipped). */
export function setTutorial(stage: (typeof SAVED)[number]) {
  writeStored(KEY, stage);
  changed();
}

/** Starts the tutorial: deploys the first lab, then opens its page (`open`) for the tour. A start
 *  that fails is told, and the tutorial is offered again. */
export function beginTutorial(open: () => void): Promise<void> {
  if (starting) return Promise.resolve();
  starting = { line: null };
  changed();
  return tutorialStart((line) => {
    starting = { line };
    changed();
  })
    .then(() => refreshImported({ fresh: true }))
    .then(() => {
      starting = null;
      setTutorial("lab");
      open();
    })
    .catch((e: unknown) => {
      starting = null;
      changed();
      tell(translate("tutorial.failed"))(e);
    });
}

registerReset(() => {
  starting = null;
  shown = null;
});
