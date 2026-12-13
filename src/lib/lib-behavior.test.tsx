// @vitest-environment jsdom
import { act, render, renderHook, screen } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { useRef } from "react";
import { emit, listen } from "@tauri-apps/api/event";
import { closeIfSettings, showInMainWindow } from "@/lib/app-events";
import { AppearanceSync, useAppearance } from "@/lib/appearance";
import { LOCALES, getLocale, getLocalePreference, setLocalePreference, translate, useFormat, useLocale, useT, type Locale } from "@/lib/i18n";
import { isMac } from "@/lib/platform";
import { useFocusTrap } from "@/lib/use-focus-trap";
import { setVmProvider } from "@/lib/settings";
import { loadSettings } from "@/lib/settings-store";
import { SETTINGS_DEFAULTS } from "@/lib/tauri/generated/SettingsDefaults";
import { useVmProvider } from "@/lib/use-vm-provider";
import { usePoll } from "@/lib/use-poll";
import { commands, installTauri } from "@/test/tauri";
import { flush, settle } from "@/test/ui";

afterEach(() => {
  act(() => {
    setLocalePreference("en");
  });
  vi.restoreAllMocks();
  vi.useRealTimers();
});

const languages = (list: string[]) => vi.spyOn(navigator, "languages", "get").mockReturnValue(list);

describe("i18n", () => {
  it("follows the system language, any region, else English", () => {
    languages(["pt-PT", "en-US"]);
    setLocalePreference("system");
    expect(getLocale()).toBe("pt-BR");
    expect(getLocalePreference()).toBe("system");
    expect(document.documentElement.lang).toBe("pt-BR");
    languages(["de-CH"]);
    setLocalePreference("system");
    expect(getLocale()).toBe("de");
    languages(["ko-KR", "zh"]);
    setLocalePreference("system");
    expect(getLocale()).toBe("en");
  });

  it("keeps a chosen language, and ignores an unknown saved one", () => {
    setLocalePreference("ja");
    expect(getLocalePreference()).toBe("ja");
    localStorage.setItem("cyberctf.locale", "klingon");
    expect(getLocalePreference()).toBe("system");
  });

  it("falls back to English, then the key itself", () => {
    const warn = vi.spyOn(console, "warn").mockImplementation(() => {});
    setLocalePreference("fr");
    expect(translate("shell.tabs.labs")).toBe("Labs");
    // @ts-expect-error: a key no catalog has
    expect(translate("nowhere.at.all")).toBe("nowhere.at.all");
    expect(warn).toHaveBeenCalledWith('i18n: missing message "nowhere.at.all"');
    // A plural without a count can't pick a form: the key, too.
    expect(translate("home.running.labs")).toBe("home.running.labs");
  });

  it("keeps a placeholder it has no value for", () => {
    expect(translate("errors.codes.portInUse", {})).toContain("{port}");
  });

  it.each([
    ["en", 1, "1 lab"],
    ["en", 3, "3 labs"],
    ["fr", 0, "0 lab"],
    ["fr", 2, "2 labs"],
    ["ja", 1, "1 件のラボ"],
  ] as [Locale, number, string][])("%s plural of %d labs: %s", (locale, count, text) => {
    setLocalePreference(locale);
    // Japanese has a single plural form: "other", whatever the count.
    expect(translate("home.running.labs", { count })).toBe(locale === "ja" && count === 1 ? "1 件のラボ" : text);
  });

  it("re-renders when another window changes the language", () => {
    const { result } = renderHook(() => useLocale());
    expect(result.current).toBe("en");
    act(() => {
      window.dispatchEvent(new StorageEvent("storage", { key: "cyberctf.locale", newValue: "es" }));
    });
    expect(result.current).toBe("es");
    act(() => {
      window.dispatchEvent(new StorageEvent("storage", { key: "other", newValue: "de" }));
    });
    expect(result.current).toBe("es");
    // Cleared there: back to the system's.
    languages(["fr-CA"]);
    act(() => {
      window.dispatchEvent(new StorageEvent("storage", { key: "cyberctf.locale", newValue: null }));
    });
    expect(result.current).toBe("fr");
  });

  it("renders <tag> markup, leaving unknown tags as text", () => {
    function Rich() {
      const t = useT();
      return <p>{t.rich("shell.update.available", { version: (v) => <b>{v}</b> }, { version: "2.0.0" })}</p>;
    }
    render(<Rich />);
    expect(screen.getByText("2.0.0").tagName).toBe("B");
    expect(screen.getByText(/is available/)).toBeTruthy();
    function Plain() {
      return <p>{useT().rich("shell.update.available", {}, { version: "3.0.0" })}</p>;
    }
    render(<Plain />);
    expect(screen.getByText(/3\.0\.0/).tagName).toBe("P");
  });

  // The same number, date and relative time in each language.
  const expected: Record<Locale, { number: string; relative: string }> = {
    en: { number: "1,234.5", relative: "yesterday" },
    fr: { number: "1 234,5", relative: "hier" },
    es: { number: "1234,5", relative: "ayer" },
    de: { number: "1.234,5", relative: "gestern" },
    "pt-BR": { number: "1.234,5", relative: "ontem" },
    ja: { number: "1,234.5", relative: "昨日" },
  };
  it.each(LOCALES)("formats numbers, dates and relative times in %s", (locale) => {
    act(() => {
      setLocalePreference(locale);
    });
    const { result } = renderHook(() => useFormat());
    expect(result.current.number(1234.5).replace(/\s/g, " ")).toBe(expected[locale].number);
    expect(result.current.relative(-1, "day")).toBe(expected[locale].relative);
    expect(result.current.date(new Date(Date.UTC(2026, 9, 11, 12)), { year: "numeric", timeZone: "UTC" })).toMatch(/2026/);
  });
});

describe("usePoll", () => {
  it("reads now and on every tick, skips a tick while a slow read is in flight, and reads on focus", async () => {
    vi.useFakeTimers();
    let resolve: (v: number) => void = () => {};
    const read = vi.fn(() => new Promise<number>((r) => (resolve = r)));
    const onValue = vi.fn();
    const { result, unmount } = renderHook(() => usePoll(read, 1000, { onValue, serial: true, onFocus: true }));
    expect(read).toHaveBeenCalledTimes(1);
    await act(() => vi.advanceTimersByTimeAsync(1000));
    // Still reading: the tick is skipped.
    expect(read).toHaveBeenCalledTimes(1);
    await settle(() => {
      resolve(7);
    });
    expect(onValue).toHaveBeenCalledWith(7);
    window.dispatchEvent(new Event("focus"));
    expect(read).toHaveBeenCalledTimes(2);
    await settle(() => {
      resolve(8);
    });
    act(() => {
      void result.current();
    });
    expect(read).toHaveBeenCalledTimes(3);
    unmount();
    // A read answering after unmount is dropped.
    await settle(() => {
      resolve(9);
    });
    expect(onValue).not.toHaveBeenCalledWith(9);
    await act(() => vi.advanceTimersByTimeAsync(5000));
    expect(read).toHaveBeenCalledTimes(3);
  });

  it("hands failures to onError, and does nothing while disabled", async () => {
    const onError = vi.fn();
    const read = vi.fn(() => Promise.reject(new Error("down")));
    const { rerender } = renderHook(({ enabled }) => usePoll(read, 1000, { onValue: vi.fn(), onError, enabled }), { initialProps: { enabled: false } });
    await flush();
    expect(read).not.toHaveBeenCalled();
    rerender({ enabled: true });
    await flush();
    expect(onError).toHaveBeenCalledWith(expect.any(Error));
  });
});

describe("platform", () => {
  it("tells macOS from the rest", () => {
    vi.spyOn(navigator, "userAgent", "get").mockReturnValue("Mozilla/5.0 (Macintosh; Intel Mac OS X 14_0)");
    expect(isMac()).toBe(true);
    vi.spyOn(navigator, "userAgent", "get").mockReturnValue("Mozilla/5.0 (X11; Linux x86_64)");
    expect(isMac()).toBe(false);
  });
});

describe("useFocusTrap", () => {
  function Dialog({ active, empty = false }: { active: boolean; empty?: boolean }) {
    const ref = useRef<HTMLDivElement>(null);
    useFocusTrap(ref, active);
    return (
      <div ref={ref} tabIndex={-1} data-testid="dialog">
        {!empty && (
          <>
            <button>first</button>
            <button>last</button>
          </>
        )}
      </div>
    );
  }
  const visible = () => {
    document.querySelectorAll("button").forEach((b) => Object.defineProperty(b, "offsetParent", { get: () => document.body, configurable: true }));
  };

  it("focuses the dialog itself when it has nothing focusable, and holds Tab there", () => {
    render(<Dialog active empty />);
    const dialog = screen.getByTestId("dialog");
    expect(document.activeElement).toBe(dialog);
    const e = new KeyboardEvent("keydown", { key: "Tab", cancelable: true, bubbles: true });
    dialog.dispatchEvent(e);
    expect(e.defaultPrevented).toBe(true);
  });

  it("brings Tab back into the dialog once the focus has fallen to the page", () => {
    // Regression (#131): Tab was heard on the dialog only, so with the focus on the page (a
    // backdrop click, its focused button disabled) it left the dialog.
    render(<Dialog active />);
    visible();
    const [first] = screen.getAllByRole("button", { name: /first|last/ });
    (document.activeElement as HTMLElement | null)?.blur();
    expect(document.activeElement).toBe(document.body);
    const e = new KeyboardEvent("keydown", { key: "Tab", cancelable: true, bubbles: true });
    document.body.dispatchEvent(e);
    expect(e.defaultPrevented).toBe(true);
    expect(document.activeElement).toBe(first);
  });

  it("wraps Tab and Shift+Tab, pulls focus back in, and restores it on close", () => {
    const outside = document.createElement("button");
    document.body.appendChild(outside);
    outside.focus();
    const { rerender } = render(<Dialog active={false} />);
    // Inactive: focus stays where it was.
    expect(document.activeElement).toBe(outside);
    visible();
    rerender(<Dialog active />);
    const dialog = screen.getByTestId("dialog");
    const [first, last] = screen.getAllByRole("button", { name: /first|last/ });
    expect(document.activeElement).toBe(first);
    const tab = (shift: boolean) => {
      const e = new KeyboardEvent("keydown", { key: "Tab", shiftKey: shift, cancelable: true, bubbles: true });
      dialog.dispatchEvent(e);
      return e.defaultPrevented;
    };
    expect(tab(true)).toBe(true);
    expect(document.activeElement).toBe(last);
    expect(tab(false)).toBe(true);
    expect(document.activeElement).toBe(first);
    // In the middle of the cycle, the browser moves focus itself.
    last.focus();
    expect(tab(true)).toBe(false);
    // Other keys are left alone.
    const enter = new KeyboardEvent("keydown", { key: "Enter", cancelable: true });
    dialog.dispatchEvent(enter);
    expect(enter.defaultPrevented).toBe(false);
    rerender(<Dialog active={false} />);
    expect(document.activeElement).toBe(outside);
    outside.remove();
  });
});

describe("appearance", () => {
  it("applies and saves the chosen look, and follows another window", () => {
    const { result } = renderHook(() => useAppearance());
    expect(result.current[0]).toBe("dark");
    act(() => {
      result.current[1]("light");
    });
    expect(document.documentElement.classList.contains("light")).toBe(true);
    expect(localStorage.getItem("cyberctf.appearance")).toBe("light");
    // Another window's save: the shared storage holds it when the event comes.
    act(() => {
      localStorage.setItem("cyberctf.appearance", "black");
      window.dispatchEvent(new StorageEvent("storage", { key: "cyberctf.appearance", newValue: "black" }));
    });
    expect(result.current[0]).toBe("black");
    expect(document.documentElement.classList.contains("light")).toBe(false);
    expect(document.documentElement.classList.contains("black")).toBe(true);
    act(() => {
      window.dispatchEvent(new StorageEvent("storage", { key: "unrelated", newValue: "light" }));
    });
    expect(result.current[0]).toBe("black");
    act(() => {
      result.current[1]("dark");
    });
    expect(document.documentElement.classList.contains("black")).toBe(false);
    // A value it never wrote (another version, a hand edit) reads as the default.
    act(() => {
      window.dispatchEvent(new StorageEvent("storage", { key: "cyberctf.appearance", newValue: "nonsense" }));
    });
    expect(result.current[0]).toBe("dark");
  });

  it("keeps the chosen look for the session where storage refuses to save it", () => {
    vi.spyOn(Storage.prototype, "setItem").mockImplementation(() => {
      throw new Error("QuotaExceededError");
    });
    const { result } = renderHook(() => useAppearance());
    act(() => {
      result.current[1]("light");
    });
    expect(result.current[0]).toBe("light");
    expect(document.documentElement.classList.contains("light")).toBe(true);
    expect(localStorage.getItem("cyberctf.appearance")).toBeNull();
    vi.restoreAllMocks();
    act(() => {
      result.current[1]("dark");
    });
    expect(result.current[0]).toBe("dark");
  });

  it("reads the saved look, and sets the window frame's theme inside the app", async () => {
    const calls = installTauri();
    localStorage.setItem("cyberctf.appearance", "light");
    render(<AppearanceSync />);
    const { result } = renderHook(() => useAppearance());
    expect(result.current[0]).toBe("light");
    await flush(50);
    expect(calls.some((c) => c.cmd === "plugin:window|set_theme" && c.args?.value === "light")).toBe(true);
  });

  it("on System, draws the operating system's light or dark and follows it as it changes", () => {
    let light = true;
    const listeners: (() => void)[] = [];
    vi.stubGlobal("matchMedia", () => ({
      get matches() {
        return light;
      },
      addEventListener: (_: string, f: () => void) => listeners.push(f),
      removeEventListener: () => undefined,
    }));
    const { result } = renderHook(() => useAppearance());
    act(() => {
      result.current[1]("system");
    });
    expect(localStorage.getItem("cyberctf.appearance")).toBe("system");
    expect(document.documentElement.classList.contains("light")).toBe(true);
    light = false;
    act(() => {
      listeners.forEach((f) => {
        f();
      });
    });
    expect(document.documentElement.classList.contains("light")).toBe(false);
    act(() => {
      result.current[1]("dark");
    });
    vi.unstubAllGlobals();
  });
});

describe("the hypervisor choice", () => {
  it("follows a change made in this window and one made in another (Settings, the setup window)", async () => {
    installTauri({ settings_get: () => SETTINGS_DEFAULTS });
    await loadSettings();
    const { result } = renderHook(() => useVmProvider());
    expect(result.current).toBeNull();
    act(() => {
      setVmProvider("qemu");
    });
    expect(result.current).toBe("qemu");
    await flush();
    // Settings is another window: its change reaches this one as the core's event.
    await act(() => emit("settings-changed", { ...SETTINGS_DEFAULTS, vmProvider: "virtualbox" }));
    await flush();
    expect(result.current).toBe("virtualbox");
    await act(() => emit("settings-changed", SETTINGS_DEFAULTS));
    await flush();
    expect(result.current).toBeNull();
  });
});

describe("app events", () => {
  it("asks the main window to switch screens, and closes only the Settings window", async () => {
    const calls = installTauri();
    const heard = vi.fn();
    await listen("cyberctf:navigate", (e) => {
      heard(e.payload);
    });
    showInMainWindow("machine");
    await flush();
    expect(heard).toHaveBeenCalledWith("machine");
    // The main window ("main") stays open.
    expect(commands(calls)).not.toContain("plugin:window|close");
    closeIfSettings();
    await flush();
    expect(commands(calls)).not.toContain("plugin:window|close");
  });
});
