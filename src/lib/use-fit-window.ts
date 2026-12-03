"use client";

import { useEffect, type RefObject } from "react";
import { isTauri } from "@tauri-apps/api/core";
import { LogicalSize, getCurrentWindow } from "@tauri-apps/api/window";
import { ignore } from "@/lib/failure";

/** Keeps the window just tall enough for `content` (and the window's own bar),
 *  as it changes: a short step leaves no empty half, a log that grows makes it taller, up to the
 *  screen. The width stays the user's; the height goes back when the content leaves (the window moved on
 *  to another step). Nothing outside the app. */
export function useFitWindow(content: RefObject<HTMLElement | null>, { min = 360 }: { min?: number } = {}) {
  useEffect(() => {
    const el = content.current;
    if (!el || !isTauri()) return;
    const before = window.innerHeight;
    const resize = (height: number) => {
      void getCurrentWindow().setSize(new LogicalSize(window.innerWidth, height)).catch(ignore("the window manager keeps the size it picked"));
    };
    const fit = () => {
      // What the window holds besides the content: its bar (the content's margins are the
      // centring's, the space this takes away).
      const around = window.innerHeight - (el.parentElement?.clientHeight ?? window.innerHeight);
      const wanted = Math.ceil(el.offsetHeight + around);
      const height = Math.max(min, Math.min(wanted, window.screen.availHeight - 80));
      if (Math.abs(height - window.innerHeight) > 2) {
        resize(height);
      }
    };
    const watch = new ResizeObserver(fit);
    watch.observe(el);
    return () => {
      watch.disconnect();
      resize(before);
    };
  }, [content, min]);
}
