"use client";

import { useEffect, useState } from "react";
import { ignore } from "@/lib/failure";
import { readStored, writeStored } from "@/lib/local-store";

/**
 * The launcher's appearance: Dark (default), Black (true #000, for OLED), Light (Paper), or
 * System (Light or Dark as the operating system is, following it as it changes).
 * Saved on this computer and applied as a class on <html> (see globals.css). public/appearance.js
 * applies it before first paint; every window follows a change made in another one through the
 * `storage` event.
 */
export type Appearance = "dark" | "black" | "light" | "system";

const KEY = "cyberctf.appearance";
export const APPEARANCES: { value: Appearance; label: string }[] = [
  { value: "dark", label: "Dark" },
  { value: "black", label: "Black" },
  { value: "light", label: "Light" },
  { value: "system", label: "System" },
];

function parse(v: string | null): Appearance {
  return v === "black" || v === "light" || v === "system" ? v : "dark";
}

const SYSTEM_LIGHT = "(prefers-color-scheme: light)";

/** The theme drawn for `mode`: System's is the operating system's light or dark. */
function drawn(mode: Appearance): Exclude<Appearance, "system"> {
  if (mode !== "system") return mode;
  return typeof matchMedia === "function" && matchMedia(SYSTEM_LIGHT).matches ? "light" : "dark";
}

const getAppearance = (): Appearance => parse(readStored(KEY));

function applyAppearance(mode: Appearance) {
  const root = document.documentElement;
  const theme = drawn(mode);
  root.classList.remove("black", "light");
  if (theme !== "dark") root.classList.add(theme);
  applyWindowTheme(mode);
}

/** The window's own frame follows the appearance (on Windows the title bar is otherwise the
 *  system's colour: light over a dark app). No-op outside the desktop app. */
function applyWindowTheme(mode: Appearance) {
  if (typeof window === "undefined" || !("__TAURI_INTERNALS__" in window)) return;
  import("@tauri-apps/api/window")
    // System: no theme of its own, so the frame (and the page's prefers-color-scheme) follow the OS.
    .then(({ getCurrentWindow }) => getCurrentWindow().setTheme(mode === "system" ? null : mode === "light" ? "light" : "dark"))
    .catch(ignore("the window's frame keeps the system's colour; the app itself follows the appearance"));
}

/** Saves the appearance (without storage, for this session only) and applies it. */
function setAppearance(mode: Appearance) {
  writeStored(KEY, mode);
  applyAppearance(mode);
}

/** The current appearance, following changes made here or in another window. */
export function useAppearance(): [Appearance, (mode: Appearance) => void] {
  const [mode, setMode] = useState<Appearance>("dark");
  useEffect(() => {
    // Read once on mount (localStorage isn't available during render).
    const current = getAppearance();
    // eslint-disable-next-line react-hooks/set-state-in-effect -- localStorage isn't readable during a server render, so the saved choice can only arrive after mount
    setMode(current);
    // public/appearance.js set the page's colours before paint; the window frame follows here.
    applyWindowTheme(current);
    const onStorage = (e: StorageEvent) => {
      if (e.key !== KEY) return;
      const next = parse(e.newValue);
      applyAppearance(next);
      setMode(next);
    };
    window.addEventListener("storage", onStorage);
    // On System, the operating system switching light or dark redraws the page.
    const system = typeof matchMedia === "function" ? matchMedia(SYSTEM_LIGHT) : null;
    const onSystem = () => {
      if (getAppearance() === "system") applyAppearance("system");
    };
    system?.addEventListener("change", onSystem);
    return () => {
      window.removeEventListener("storage", onStorage);
      system?.removeEventListener("change", onSystem);
    };
  }, []);
  return [
    mode,
    (next) => {
      setAppearance(next);
      setMode(next);
    },
  ];
}

/** Keeps this window, its page and its system frame's theme, in step with the appearance: the
 *  saved one on load, then one chosen in another window (Settings). In the root layout, so every
 *  window has it (the shell and setup windows kept the system's light frame on Windows). Renders
 *  nothing. */
export function AppearanceSync() {
  useAppearance();
  return null;
}
