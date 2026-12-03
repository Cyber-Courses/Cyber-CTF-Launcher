"use client";

import { useEffect, useState } from "react";
import { readStored, writeStored } from "@/lib/local-store";
import { ONBOARDING_STEP_KEY as STEP_KEY } from "@/lib/onboarded-flag";
import { useStepper } from "@/lib/use-stepper";

// The onboarding's step, kept on this machine: a restart in the middle of the setup (WSL 2,
// Hyper-V, a new login for a group) opens it again at that step, not at the welcome.

/** The onboarding's stepper over `steps`, opened at the step it was on when the app last ran.
 *  `known`: whether `steps` is the full list yet (the machine steps follow the system check), so
 *  the saved step is looked for only once it can be there, and not overwritten before. */
export function useResumedStepper(steps: readonly string[], known: boolean) {
  const stepper = useStepper(steps.length);
  const [saved, setSaved] = useState<string | null>(() => readStored(STEP_KEY));
  if (saved !== null && known) {
    setSaved(null);
    const at = steps.indexOf(saved);
    if (at > 0) stepper.goTo(at);
  }
  const step = steps[stepper.pos];
  const resuming = saved !== null && !known;
  useEffect(() => {
    if (!resuming) writeStored(STEP_KEY, step);
  }, [step, resuming]);
  return stepper;
}
