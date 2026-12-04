"use client";

import { useSyncExternalStore } from "react";
import { readStored, storedValueWatch, writeStored } from "@/lib/local-store";

// Where the tutorial is, as saved on this computer: the key, and who is told when it changes.
// Apart from the tutorial itself (features/labs/first-lab), which runs the core's commands: the
// Settings window resets the tutorial and invokes none of them.

/** The key the tutorial's step is saved under. */
export const TUTORIAL_KEY = "cyberctf.tutorial";

/** The tutorial's saved step, watched: by this window's readers, and from another window. */
export const tutorialWatch = storedValueWatch(TUTORIAL_KEY);

/** Forgets where the tutorial was (done, skipped or midway): it is offered again. */
export function resetTutorial() {
  writeStored(TUTORIAL_KEY, null);
  tutorialWatch.changed();
}

/** Nothing saved: it never started, so it is offered. Storage that can't be read isn't that. */
const offered = () => readStored(TUTORIAL_KEY, "unread") === null;

/** Whether the tutorial is offered (never started, or reset). */
export const useTutorialOffered = (): boolean => useSyncExternalStore(tutorialWatch.subscribe, offered, () => false);
