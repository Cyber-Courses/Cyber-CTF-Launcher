"use client";

import { useEffect, useRef, type RefObject } from "react";
import { isTauri } from "@tauri-apps/api/core";
import { LogicalSize, getCurrentWindow } from "@tauri-apps/api/window";
import { ignore } from "@/lib/failure";

/** Keeps the window just tall enough for `content` (and the window's own bar), as it changes: a
 *  short step leaves no empty half, a log that grows makes it taller, up to the screen. `width`,
 *  when given, widens it too (a test's diagram beside its steps), up to the screen; without one
 *  the width is the user's. The size goes back when the content leaves (the window moved on to
 *  another step). Nothing outside the app. */
export function useFitWindow(content: RefObject<HTMLElement | null>, { min = 360, width }: { min?: number; width?: number } = {}) {
  const wantedWidth = useRef<number | undefined>(undefined);
  const refit = useRef<(() => void) | null>(null);
  useEffect(() => {
    wantedWidth.current = width;
    refit.current?.();
  }, [width]);
  useEffect(() => {
    const el = content.current;
    if (!el || !isTauri()) return;
    const before = { width: window.innerWidth, height: window.innerHeight };
    const resize = (w: number, h: number) => {
      void getCurrentWindow().setSize(new LogicalSize(w, h)).catch(ignore("the window manager keeps the size it picked"));
    };
    const fit = () => {
      // What the window holds besides the content: its bar (the content's margins are the
      // centring's, the space this takes away).
      const around = window.innerHeight - (el.parentElement?.clientHeight ?? window.innerHeight);
      const height = Math.max(min, Math.min(Math.ceil(el.offsetHeight + around), window.screen.availHeight - 80));
      const w = wantedWidth.current === undefined ? window.innerWidth : Math.min(wantedWidth.current, window.screen.availWidth - 80);
      if (Math.abs(height - window.innerHeight) > 2 || Math.abs(w - window.innerWidth) > 2) resize(w, height);
    };
    refit.current = fit;
    const watch = new ResizeObserver(fit);
    watch.observe(el);
    return () => {
      watch.disconnect();
      refit.current = null;
      resize(before.width, before.height);
    };
  }, [content, min]);
}
