"use client";

import { useEffect, useRef } from "react";

// What the app reads again when its window comes back (the player may have installed Docker,
// signed out in a browser, started a lab from a terminal meanwhile): the one way to, so each read
// says how often at most it may run, rather than a listener of its own per screen (two of them
// once ran a full machine check on every alt-tab).

/** How often at most a read runs on focus: not sooner than `ms` after `last()`, when the read last
 *  ran however it was asked (ms since the epoch). */
export type FocusThrottle = { ms: number; last: () => number };

/** Calls `read` each time the window regains focus, unless `throttle` says it ran too recently;
 *  returns what stops it. */
export function rereadOnFocus(read: () => void, throttle?: FocusThrottle): () => void {
  if (typeof window === "undefined") return () => {};
  const onFocus = () => {
    if (!throttle || Date.now() - throttle.last() > throttle.ms) read();
  };
  window.addEventListener("focus", onFocus);
  return () => {
    window.removeEventListener("focus", onFocus);
  };
}

/** [`rereadOnFocus`] for a component, while it is mounted: the latest `read` (and `last`) are
 *  called without listening again. */
export function useRereadOnFocus(read: () => void, throttle?: FocusThrottle) {
  const latest = useRef({ read, throttle });
  useEffect(() => {
    latest.current = { read, throttle };
  });
  const ms = throttle?.ms;
  useEffect(
    () =>
      rereadOnFocus(
        () => {
          latest.current.read();
        },
        ms === undefined ? undefined : { ms, last: () => latest.current.throttle?.last() ?? 0 },
      ),
    [ms],
  );
}
