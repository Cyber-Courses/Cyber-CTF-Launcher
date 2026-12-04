"use client";

import { useEffect, useState } from "react";

/** Where a tour's target is in the window. */
export type TargetBox = { top: number; left: number; width: number; height: number };
/** The target on screen: which of the names asked for, and the box around its elements. */
export type Target = { name: string; box: TargetBox };

/** How often the page is looked at: a target appears, moves and leaves as the page changes. */
const EVERY_MS = 200;

/** The box around every element marked `data-tour="name"` that is drawn; null when none is. */
function boxOf(name: string): TargetBox | null {
  const rects = [...document.querySelectorAll(`[data-tour="${name}"]`)].map((el) => el.getBoundingClientRect()).filter((r) => r.width > 0 && r.height > 0);
  if (rects.length === 0) return null;
  const top = Math.min(...rects.map((r) => r.top));
  const left = Math.min(...rects.map((r) => r.left));
  return { top, left, width: Math.max(...rects.map((r) => r.right)) - left, height: Math.max(...rects.map((r) => r.bottom)) - top };
}

/** The first of `names` on the page now. */
function find(names: readonly string[]): Target | null {
  for (const name of names) {
    const box = boxOf(name);
    if (box) return { name, box };
  }
  return null;
}

const same = (a: Target | null, b: Target | null) =>
  a === b ||
  (!!a && !!b && a.name === b.name && a.box.top === b.box.top && a.box.left === b.box.left && a.box.width === b.box.width && a.box.height === b.box.height);

/** The first of `names` (elements marked `data-tour`) on the page, followed while it moves; null
 *  while none is there. `names` in the order they are preferred, as one string: `"a b"`. */
export function useTourTarget(names: string): Target | null {
  const [target, setTarget] = useState<Target | null>(null);
  useEffect(() => {
    const wanted = names.split(" ").filter(Boolean);
    const look = () => {
      const next = find(wanted);
      setTarget((now) => (same(now, next) ? now : next));
    };
    look();
    const timer = window.setInterval(look, EVERY_MS);
    return () => {
      window.clearInterval(timer);
    };
  }, [names]);
  return target;
}
