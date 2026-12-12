"use client";

import { useCallback, useEffect, useRef, useState } from "react";
import { authStatus, type AuthStatus } from "@/lib/tauri";
import { authChanged } from "@/lib/app-events";
import { send } from "@/lib/event-channel";
import { SIGNED_OUT_EVENT } from "@/features/account/signed-out";
import { ignore, warn } from "@/lib/failure";
import { useTauriEvent } from "@/lib/use-tauri-event";
import { usePoll } from "@/lib/use-poll";
import { structurallyEqual } from "@/lib/equal";
import { toast } from "@/lib/toast";
import { useLatest } from "@/lib/use-latest";
import { useRereadOnFocus } from "@/lib/focus-reread";
import { translate } from "@/lib/i18n";
import { onSignedIn } from "@/features/account/sign-in";

const SIGNED_IN_POLL_MS = 30_000;
const SIGNED_OUT: AuthStatus = { loggedIn: false, name: null, email: null };

/** A window's first read of the session, into `set`: a failure is logged and reads as signed out,
 *  so the window offers to sign in rather than waiting on a session it can't read. The app shell's
 *  and the first-run setup's one first read. */
export function readSessionOnce(set: (status: AuthStatus) => void): void {
  authStatus()
    .then(set)
    .catch(
      warn("reading the sign-in", () => {
        set(SIGNED_OUT);
      }),
    );
}

/** The session as this window knows it, and `keep`, which takes a read's answer: an answer equal
 *  to the session known keeps it as is, and one finding it expired under the app says so. */
function useKnownSession() {
  const [auth, setAuth] = useState<AuthStatus | null>(null);
  // The session as last rendered, to notice it going away under the app (a re-read that comes
  // back signed out with the session expired, after one signed in).
  const last = useRef<AuthStatus | null>(null);
  useEffect(() => {
    last.current = auth;
  }, [auth]);
  // An answer equal to the session known keeps it as is: nothing reading it re-renders.
  const keep = useCallback((s: AuthStatus) => {
    // Signed out under the app, not by the player: said once here (the sidebar and Settings
    // keep saying why until the next sign-in).
    if (last.current?.loggedIn && !s.loggedIn && s.sessionExpired) toast(translate("account.sessionExpiredTitle"), translate("account.sessionExpired"), "warn");
    setAuth((prev) => (structurallyEqual(prev, s) ? prev : s));
  }, []);
  return { auth, setAuth, keep };
}

/** The changes made in this window to the session it knows: `set` (a read asked before it
 *  doesn't replace it), and `changed`, which also tells the other windows. Every sign-in that goes
 *  through here is one, whichever view started it. */
function useChanges(auth: AuthStatus | null, setAuth: (s: AuthStatus) => void, begin: () => unknown) {
  // The session as last set or rendered, at once: a change told twice (the sign-in's own news,
  // then the view that started it) is told to the other windows once.
  const known = useRef<AuthStatus | null>(null);
  useEffect(() => {
    known.current = auth;
  }, [auth]);

  /** The session as this window now knows it (a sign-in or out here): a read asked before it
   *  doesn't replace it. */
  const set = useCallback(
    (status: AuthStatus) => {
      begin();
      known.current = status;
      setAuth(status);
    },
    [begin, setAuth],
  );

  /** Signed in or out here: the other windows (Settings, if open) hear it too. */
  const changed = useCallback(
    (status: AuthStatus) => {
      if (structurallyEqual(known.current, status)) return;
      set(status);
      send(authChanged).catch(warn("Couldn't tell the other windows about the sign-in"));
    },
    [set],
  );

  // Every sign-in that goes through in this window, whichever view started it and whether or
  // not it is still there (#131: one started on the onboarding, then skipped, left the window
  // signed out; one started from Home or a lab never reached the Settings window).
  useEffect(() => onSignedIn(changed), [changed]);

  return { set, changed };
}

/**
 * The player's session, as this window knows it (null until first read).
 *
 * The session can disappear under the app (signed out elsewhere, a refresh token revoked, the
 * keychain locked or cleared). It is read again when an action says so, when the window comes
 * back, and now and then while signed in, so the sidebar and Start buttons don't claim a session
 * that's gone.
 */
export function useAuthSession() {
  const { auth, setAuth, keep } = useKnownSession();

  // The reads (focus, the poll, another window's change, a sign-out action) and the changes made
  // here are ordered: only the newest one's answer is kept, so an older read answering signed out
  // after a sign-in here can't leave the window signed out (the poll is off then, nothing would
  // read it again).
  const begin = useLatest();
  /** The session, or null when a newer read or change came since it was asked. */
  const readLatest = useCallback(async () => {
    const isLatest = begin();
    const status = await authStatus();
    return isLatest() ? status : null;
  }, [begin]);
  const keepLatest = useCallback(
    (s: AuthStatus | null) => {
      if (s) keep(s);
    },
    [keep],
  );
  /** Reads the session again; a failure keeps the last one known. */
  const reread = useCallback(
    () => void readLatest().then(keepLatest).catch(ignore("read again on the next sign-out event or launch")),
    [readLatest, keepLatest],
  );

  const loggedIn = !!auth?.loggedIn;
  useEffect(() => {
    window.addEventListener(SIGNED_OUT_EVENT, reread);
    return () => {
      window.removeEventListener(SIGNED_OUT_EVENT, reread);
    };
  }, [reread]);
  useRereadOnFocus(reread);
  // Now and then while signed in (not at once: the session was just read), paused while the
  // window is hidden and read again when it shows.
  usePoll(readLatest, SIGNED_IN_POLL_MS, {
    enabled: loggedIn,
    leading: false,
    onValue: keepLatest,
    onError: ignore("read again on the next sign-out event or launch"),
  });
  // Signing in or out in the Settings window: `focus` doesn't fire reliably when moving between
  // the app's own windows, so the other windows hear it as an app event.
  useTauriEvent(authChanged, reread);

  const { set, changed } = useChanges(auth, setAuth, begin);

  /** The first read (see [`readSessionOnce`]), unless a newer read or change came meanwhile. */
  const init = useCallback(() => {
    const isLatest = begin();
    readSessionOnce((s) => {
      if (isLatest()) setAuth(s);
    });
  }, [begin, setAuth]);

  return { auth, setAuth: set, changed, init, reread };
}
