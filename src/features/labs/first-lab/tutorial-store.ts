"use client";

import { useSyncExternalStore } from "react";
import { oneOf, readStored, writeStored } from "@/lib/local-store";
import { TUTORIAL_KEY, tutorialWatch } from "@/lib/tutorial-flag";
import { tutorialPrepare, tutorialStart } from "@/lib/tauri";
import { tell } from "@/lib/failure";
import { translate } from "@/lib/i18n";
import { registerReset } from "@/lib/module-state";
import { refreshImported } from "@/features/labs/imported-labs";

// The tutorial: a guided first lab. Its state lives with the labs, whose page shows the first
// lab's own Start and answer field; the tour and the offer (features/tutorial) read it from here.
// Where the player is in it is saved on this computer, so a restart in the middle picks it up;
// the start itself (the lab being deployed) is this window's alone, since a restart ends it.

/** The first lab's id: the lab shipped in the app, imported under its name (`first-lab`). */
export const TUTORIAL_LAB = "local-first-lab";

const KEY = TUTORIAL_KEY;
/** What is saved: the tour's steps in their order (the Labs list, the lab's Start, its page's
 *  parts, the attack box's shell, the flag, how it was deployed, how a lab ends), then how the
 *  tutorial ended. */
const SAVED = ["labs", "start", "diagram", "box", "shell", "flag", "deployment", "end", "done", "dismissed"] as const;
type Saved = (typeof SAVED)[number];

/** `idle`: never started (it is offered). `starting`: the lab is being deployed, in the tour. */
export type TutorialStage = "idle" | "starting" | Saved;
export type Tutorial = { stage: TutorialStage; /** The deploy's last log line, while starting. */ line: string | null };

const { subscribe, changed } = tutorialWatch;
let starting: { line: string | null } | null = null;
let shown: Tutorial | null = null;

/** Storage that can't be read reads as dismissed: the offer doesn't come back every launch. */
const saved = () => oneOf(readStored(KEY, "dismissed"), SAVED);

/** Whether the tour is before the lab's start: the steps a start moves on from. */
const beforeStart = () => saved() === "labs" || saved() === "start";

function snapshot(): Tutorial {
  // A start outside the tour (the tutorial was skipped, the lab started again later) isn't a step.
  const inTour = starting !== null && beforeStart();
  const stage: TutorialStage = inTour ? "starting" : (saved() ?? "idle");
  const line = inTour ? (starting?.line ?? null) : null;
  if (shown?.stage !== stage || shown.line !== line) shown = { stage, line };
  return shown;
}

const NOT_OFFERED: Tutorial = { stage: "dismissed", line: null };

/** Where the player is in the tutorial. */
export const useTutorial = (): Tutorial => useSyncExternalStore(subscribe, snapshot, () => NOT_OFFERED);

/** Moves the tutorial to `stage`: its next step, or its end (done, or skipped). */
export function setTutorial(stage: Saved) {
  writeStored(KEY, stage);
  changed();
}

/** Starts the tutorial: puts the first lab in the Labs list, not started, then opens that list
 *  (`openLabs`) for the tour to point at it. A failure is told, and the tutorial offered again. */
export function beginTutorial(openLabs: () => void): Promise<void> {
  return tutorialPrepare()
    .then(() => refreshImported({ fresh: true }))
    .then(() => {
      setTutorial("labs");
      openLabs();
    })
    .catch(tell(translate("tutorial.prepareFailed")));
}

/** Starts the first lab (its page's Start): in the tour, the lab's page is toured once it is up.
 *  A start that fails is told, and the tour stays at the Start. */
export function startTutorialLab(): Promise<void> {
  if (starting) return Promise.resolve();
  starting = { line: null };
  changed();
  return tutorialStart((line) => {
    starting = { line };
    changed();
  })
    .then(() => refreshImported({ fresh: true }))
    .then(() => {
      const toured = beforeStart();
      starting = null;
      if (toured) setTutorial("diagram");
      else changed();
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
