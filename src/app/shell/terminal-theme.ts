import type { ITheme } from "@xterm/xterm";

/** Reads a CSS custom property from the page, so the terminal follows the app's theme. */
export const cssVar = (name: string, fallback: string) =>
  (typeof window === "undefined" ? "" : getComputedStyle(document.documentElement).getPropertyValue(name).trim()) || fallback;

/**
 * The sixteen colours a shell asks for by number, for Light. xterm.js's own are made for a dark
 * terminal: its cyan, yellow and white are near white, and unreadable on Paper. These are dark
 * enough to read on it, "white" included, which programs use for plain emphasised text.
 */
const LIGHT_ANSI: ITheme = {
  black: "#1f2328",
  red: "#b91c1c",
  green: "#15803d",
  yellow: "#92580a",
  blue: "#1d4ed8",
  magenta: "#7e22ce",
  cyan: "#155e75",
  white: "#4b5563",
  brightBlack: "#5c5c66",
  brightRed: "#dc2626",
  brightGreen: "#16803c",
  brightYellow: "#a16207",
  brightBlue: "#2563eb",
  brightMagenta: "#9333ea",
  brightCyan: "#0e7490",
  brightWhite: "#1f2328",
};

/** Whether the app is in Light now (`src/lib/appearance.ts` sets the class on `<html>`). */
const isLight = () => typeof document !== "undefined" && document.documentElement.classList.contains("light");

/** The terminal's colours in the app's appearance as it is now: the page's background and ink,
 *  and in Light a palette that reads on them. */
export function terminalTheme(): ITheme {
  const ink = cssVar("--foreground", "#f4f4f6");
  const base: ITheme = { background: cssVar("--background", "#09090b"), foreground: ink, cursor: ink, cursorAccent: cssVar("--background", "#09090b") };
  return isLight() ? { ...base, ...LIGHT_ANSI, selectionBackground: "rgba(16, 16, 24, 0.16)" } : { ...base, selectionBackground: "rgba(148, 163, 184, 0.35)" };
}

/** Keeps `apply` told when the app's appearance changes (Settings, in any window): the class on
 *  `<html>` changes. Returns what stops it. */
export function onAppearanceChange(apply: () => void): () => void {
  const observer = new MutationObserver(apply);
  observer.observe(document.documentElement, { attributes: true, attributeFilter: ["class"] });
  return () => {
    observer.disconnect();
  };
}
