"use client";

import { useCallback, useEffect, useRef, useState } from "react";
import type { LabDetailProps, LabPage } from "@/features/labs/lab-detail/use-lab-detail";

/**
 * "Sign in to start", carried through: once the sign-in it started went through, the start goes
 * on by itself, as the Start button would do it (where to run asked first when there is a
 * choice, else started here), instead of leaving the player in front of a Start button they
 * already pressed. Not when Start would be greyed out (no runtime, the lab busy) or a cloud lab
 * has no account yet: the page then shows why, as it would.
 */
export function useStartAfterSignIn(page: LabPage, p: LabDetailProps) {
  // Bumped when the start goes on with the "where" question: the Start button mounts again with
  // it open (`open`, see `askAtOnce`). Asked once per sign-in: the button says it opened it
  // (`asked`), so a later remount (the start failed, the lab stopped) doesn't ask again (#130).
  const [ask, setAsk] = useState({ tick: 0, open: false });
  const asked = useCallback(() => {
    setAsk((a) => (a.open ? { ...a, open: false } : a));
  }, []);
  const { onLogin } = p;
  const blocked = !p.lab.runtime || page.busy || (page.s.isCloud && page.run.cloudAccounts.length === 0);
  // The page as it is when the sign-in ends, not as it was at the click; null once it is gone.
  const latest = useRef<{ id: string; page: LabPage; blocked: boolean } | null>(null);
  useEffect(() => {
    latest.current = { id: p.lab.id, page, blocked };
  });
  useEffect(
    () => () => {
      latest.current = null;
    },
    [],
  );
  const login = onLogin
    ? () => {
        const id = p.lab.id;
        return onLogin().then((signedIn) => {
          // Only on the lab it was asked for, still open: a sign-in started on lab A must not
          // start A behind lab B, opened meanwhile (#130).
          const now = latest.current;
          if (signedIn && now?.id === id && !now.blocked) {
            if (now.page.run.hasChoice) setAsk((a) => ({ tick: a.tick + 1, open: true }));
            else now.page.startOn({ kind: "local" });
          }
          return signedIn;
        });
      }
    : undefined;
  return { login, tick: ask.tick, asking: ask.open, asked };
}

/** Whether "Where should it run?" is open, opened at once when `askAtOnce` is given, which is then
 *  told so: the question opened after a sign-in is asked once, not again at a later remount. */
export function useChoosingAtOnce(askAtOnce?: () => void) {
  const choosing = useState(!!askAtOnce);
  useEffect(() => {
    askAtOnce?.();
  }, [askAtOnce]);
  return choosing;
}
