import { readStored, writeStored } from "@/lib/local-store";

// Whether this machine has been through the onboarding: a flag in localStorage. Without
// storage (a private window), the onboarding is taken as done, so it doesn't show every launch.

const ONBOARDED_KEY = "cyberctf.onboarded";

/** The onboarding step the app was on when it last ran (`use-resumed-stepper`), so a restart in
 *  the middle of the setup opens it there again. */
export const ONBOARDING_STEP_KEY = "cyberctf.onboarding.step";

/** Forgets the saved step: the onboarding is over (done or skipped), or replayed from the start. */
const forgetOnboardingStep = () => {
  writeStored(ONBOARDING_STEP_KEY, null);
};

/** Storage that can't be read at all reads as done (see above). */
export const readOnboarded = (): boolean => readStored(ONBOARDED_KEY, "1") === "1";

export const markOnboarded = () => {
  writeStored(ONBOARDED_KEY, "1");
  forgetOnboardingStep();
};

/** The onboarding shows again on the next start (Settings' Replay onboarding). */
export const clearOnboarded = () => {
  writeStored(ONBOARDED_KEY, null);
  forgetOnboardingStep();
};
