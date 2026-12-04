// @vitest-environment jsdom
import { afterEach, describe, expect, it, vi } from "vitest";
import { onAppearanceChange, terminalTheme } from "@/app/shell/terminal-theme";

// The shell's colours follow the app's appearance. In Light the sixteen colours a shell asks for
// by number are the launcher's own: xterm.js's are a dark terminal's.

const ALL = [
  ...(["black", "red", "green", "yellow", "blue", "magenta", "cyan", "white"] as const),
  ...(["brightBlack", "brightRed", "brightGreen", "brightYellow", "brightBlue", "brightMagenta", "brightCyan", "brightWhite"] as const),
];

/** WCAG relative luminance of `#rrggbb`. */
function luminance(hex: string) {
  const [r, g, b] = [1, 3, 5].map((i) => parseInt(hex.slice(i, i + 2), 16) / 255).map((c) => (c <= 0.04045 ? c / 12.92 : ((c + 0.055) / 1.055) ** 2.4));
  return 0.2126 * r + 0.7152 * g + 0.0722 * b;
}
const contrast = (a: string, b: string) => (Math.max(luminance(a), luminance(b)) + 0.05) / (Math.min(luminance(a), luminance(b)) + 0.05);

afterEach(() => {
  document.documentElement.className = "";
});

describe("the shell's colours", () => {
  it("keeps xterm's own palette in the dark modes", () => {
    const theme = terminalTheme();
    expect(theme.background).toBe("#09090b");
    expect(ALL.filter((c) => theme[c] !== undefined)).toEqual([]);
  });

  it("has a palette of its own in Light, every colour readable on Paper", () => {
    // Regression: Light kept the dark terminal's colours, and its cyan, yellow, white and dimmed
    // text were near white on a white background.
    document.documentElement.className = "light";
    const theme = terminalTheme();
    const paper = "#fafaf9";
    const faint = ALL.filter((c) => contrast(theme[c] ?? paper, paper) < 4.5);
    expect(faint).toEqual([]);
  });

  it("is told when the appearance changes, until stopped", async () => {
    const changed = vi.fn();
    const stop = onAppearanceChange(changed);
    document.documentElement.classList.add("light");
    await Promise.resolve();
    expect(changed).toHaveBeenCalledTimes(1);
    stop();
    document.documentElement.classList.remove("light");
    await Promise.resolve();
    expect(changed).toHaveBeenCalledTimes(1);
  });
});
