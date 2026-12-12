"use client";

import { useSyncExternalStore } from "react";
import { authLogin, authLoginCancel, authLoginDevice, type AuthStatus, type DeviceCode } from "@/lib/tauri";
import { toast } from "@/lib/toast";
import { describeError, errorCode } from "@/lib/errors";
import { translate } from "@/lib/i18n";
import { registerReset } from "@/lib/module-state";

// The sign-in, one at a time for the whole window: the sidebar, Settings, the onboarding and the
// lab pages all start it here and show the same wait, so a second click elsewhere joins it
// instead of starting another one on another callback port. While it waits, the sign-in link can
// be copied (a browser that takes the link and shows nothing can't be detected), the sign-in
// switched to a code entered on another device, or cancelled.

export type SignInState = {
  /** Waiting for the player to finish in the browser, or to approve the code. */
  waiting: boolean;
  /** The sign-in link, once the browser was asked to open it. */
  url: string | null;
  /** The code to enter on another device, once a sign-in with a code got one. */
  code: DeviceCode | null;
  /** When the code stops being accepted (`Date.now()` terms), for its countdown. */
  codeExpiresAt: number | null;
  /** Why the last sign-in failed (not a cancel). */
  error: string | null;
};

const IDLE: SignInState = { waiting: false, url: null, code: null, codeExpiresAt: null, error: null };

let state: SignInState = IDLE;
let running: Promise<AuthStatus | null> | null = null;
let runningWithCode = false;
/** The sign-in whose outcome the state shows: an earlier one ending late changes nothing. */
let generation = 0;
const listeners = new Set<() => void>();
/** Who hears each sign-in that went through ([`onSignedIn`]). */
const signedIn = new Set<(status: AuthStatus) => void>();

function set(next: SignInState) {
  state = next;
  listeners.forEach((l) => {
    l();
  });
}

/** Signed in: said once, wherever the sign-in was started from (the window came back to the
 *  front by itself, and this is what it has to show for it). */
function announce(status: AuthStatus) {
  if (!status.loggedIn) return;
  toast(status.name ? translate("account.signedInToast", { name: status.name }) : translate("account.signedIn"), translate("account.online"));
}

/** Starts a sign-in (`start` gets a setter for what it streams back), replacing the state. */
function run(withCode: boolean, start: (update: (part: Partial<SignInState>) => void) => Promise<AuthStatus>): Promise<AuthStatus | null> {
  const gen = ++generation;
  const current = () => gen === generation;
  const update = (part: Partial<SignInState>) => {
    if (current()) set({ ...state, ...part });
  };
  set({ ...IDLE, waiting: true });
  const signingIn: Promise<AuthStatus | null> = start(update)
    .then(
      (status) => {
        if (current()) {
          set(IDLE);
          announce(status);
          if (status.loggedIn)
            signedIn.forEach((l) => {
              l(status);
            });
        }
        return status;
      },
      (e: unknown) => {
        if (errorCode(e) === "signInCancelled") {
          // Replaced by a sign-in with a code: whoever waited on this one gets that one's outcome.
          if (!current()) return running;
          set(IDLE);
          return null;
        }
        if (current()) set({ ...IDLE, error: describeError(e) });
        throw e;
      },
    )
    .finally(() => {
      if (running === signingIn) running = null;
    });
  running = signingIn;
  runningWithCode = withCode;
  return signingIn;
}

/**
 * Signs in through the browser. Resolves with the new status, or null when the sign-in was
 * cancelled; rejects with why it failed (also kept in the state). A call while one waits joins it.
 */
export function signIn(): Promise<AuthStatus | null> {
  if (running) return running;
  return run(false, (update) =>
    authLogin((url) => {
      update({ url });
    }),
  );
}

/**
 * Signs in with a code entered on any device, for when this machine's browser can't be used. A
 * browser sign-in waiting ends, and whoever waited on it gets this one's outcome.
 */
export function signInWithCode(): Promise<AuthStatus | null> {
  if (running && runningWithCode) return running;
  return run(true, (update) =>
    authLoginDevice((code) => {
      update({ code, codeExpiresAt: Date.now() + code.expiresIn * 1000 });
    }),
  );
}

/** Ends the sign-in waiting: `signIn` resolves with null, nothing is shown. */
export const cancelSignIn = () => authLoginCancel();

/** Calls `listener` with the status of each sign-in that goes through, wherever it was started
 *  and whether or not the view that started it is still there (the onboarding skipped while the
 *  browser is open); answers how to stop. */
export function onSignedIn(listener: (status: AuthStatus) => void): () => void {
  signedIn.add(listener);
  return () => {
    signedIn.delete(listener);
  };
}

const subscribe = (l: () => void) => {
  listeners.add(l);
  return () => listeners.delete(l);
};

/** The sign-in's state, for the views that start it. */
export function useSignIn(): SignInState {
  return useSyncExternalStore(
    subscribe,
    () => state,
    () => IDLE,
  );
}

// No sign-in waiting, nothing failed (see registerReset).
registerReset(() => {
  running = null;
  runningWithCode = false;
  generation++;
  set(IDLE);
});
