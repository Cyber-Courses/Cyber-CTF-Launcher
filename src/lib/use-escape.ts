"use client";

import { useEffect, useRef, type RefObject } from "react";

// The Escape handlers active, the last activated last: the topmost dialog or menu (the one opened
// last, over the others). One listener on the document runs only that one, so an Escape on a
// prompt over another dialog closes the prompt alone (a listener of each on the same node all ran:
// `stopPropagation` doesn't stop the others there).
const stack: RefObject<() => void>[] = [];

function onKey(e: KeyboardEvent) {
  const top = stack.at(-1);
  if (e.key !== "Escape" || !top) return;
  e.preventDefault();
  e.stopPropagation();
  top.current();
}

/**
 * Runs `onEscape` on Escape anywhere in the window while `active`: a dialog's or a menu's
 * "cancel". The key is theirs alone: stopped here, it doesn't also reach the page's own Escape
 * (the lab page goes back to the list on it), even once the focus has left them; and with several
 * active, only the one activated last (the topmost) hears it.
 */
export function useEscape(onEscape: () => void, active = true) {
  const latest = useRef(onEscape);
  useEffect(() => {
    latest.current = onEscape;
  });
  useEffect(() => {
    if (!active) return;
    stack.push(latest);
    if (stack.length === 1) document.addEventListener("keydown", onKey);
    return () => {
      stack.splice(stack.lastIndexOf(latest), 1);
      if (stack.length === 0) document.removeEventListener("keydown", onKey);
    };
  }, [active]);
}
