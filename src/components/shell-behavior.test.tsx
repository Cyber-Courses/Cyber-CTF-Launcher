// @vitest-environment jsdom
import { act, fireEvent, render, renderHook, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { emit, listen } from "@tauri-apps/api/event";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { AppShell } from "@/components/app-shell";
import { UpdateBanner } from "@/components/update-banner";
import { Screen } from "@/components/shell/screen";
import { SettingsWindowView, isSettingsWindow } from "@/components/shell/settings-window";
import { useShellMachineReport } from "@/features/machine/use-machine-report";
import { useAuthSession } from "@/components/shell/use-auth-session";
import { Toaster } from "@/components/ui/toaster";
import type { AuthStatus } from "@/lib/tauri";
import { LaunchConfirm } from "@/features/app/launch-confirm";
import { QuitGuard } from "@/features/app/quit-guard";
import { AUTH_CHANGED_EVENT, NAVIGATE_EVENT, REPLAY_ONBOARDING_EVENT } from "@/lib/app-events";
import { SIGNED_OUT_EVENT } from "@/features/account/signed-out";
import { readyReport } from "@/test/fixtures";
import { commands, deployingOps, installTauri } from "@/test/tauri";
import { endOperationsOf } from "@/lib/dev-mock/run-service";
import { flush, settle } from "@/test/ui";
import { deferred, type Deferred } from "@/test/deferred";
import { blockQuit, askLaunch, focusedPalette, openMainWindow } from "@/components/shell-test-kit";
import { emitSettled, must, toastsShown } from "@/components/test-support";
import { resetUpdater, updater } from "@/components/updater-double";
import { UNMANAGED } from "@/lib/dev-mock/sample";
import { translate } from "@/lib/i18n";
import { confirmDestructive } from "@/lib/confirm";
import { signIn } from "@/features/account/sign-in";
import { useAppShortcuts } from "@/components/shell/use-app-shortcuts";

vi.mock("@tauri-apps/plugin-updater", () => import("@/components/updater-double"));

const mockUserAgent = (ua: string) => vi.spyOn(navigator, "userAgent", "get").mockReturnValue(ua);

beforeEach(resetUpdater);
afterEach(() => {
  vi.restoreAllMocks();
});

// The banner with no lab deploying (the dev mock's sample data has one mid-deploy, which holds
// the update back: see "waits for running deploys" below).
const idleTauri = (overrides: Parameters<typeof installTauri>[0] = {}) => installTauri({ busy_labs: () => [], active_operations: () => [], ...overrides });

describe("UpdateBanner", () => {
  /** The banner, once its check answered, after the player clicked Update. */
  const clickUpdate = async () => {
    const user = userEvent.setup();
    render(<UpdateBanner />);
    await flush();
    await user.click(screen.getByRole("button", { name: "Update" }));
    await flush();
    return user;
  };

  it.each(["policy", "homebrew", "linuxPackage", "microsoftStore"])("offers no update when %s updates the app", async (updates) => {
    // A copy the organization or a package manager updates: an in-app update would fight it.
    idleTauri({ managed_settings: () => ({ policy: UNMANAGED.policy, updates }) });
    updater.pending = { version: "1.5.0", downloadAndInstall: vi.fn(() => Promise.resolve()) };
    render(<UpdateBanner />);
    await flush();
    expect(screen.queryByRole("button", { name: "Update" })).toBeNull();
  });

  it("waits for running deploys: installing would end them", async () => {
    let deploying = ["web-sqli"];
    idleTauri({ busy_labs: () => deploying, active_operations: deployingOps(() => deploying) });
    const downloadAndInstall = vi.fn(() => Promise.resolve());
    updater.pending = { version: "1.5.0", downloadAndInstall };
    render(<UpdateBanner />);
    await flush();
    expect(screen.getByRole("status").textContent).toContain("Wait until your labs finish starting, stopping or pausing");
    const button = screen.getByRole("button", { name: "Update" });
    expect(button.hasAttribute("disabled")).toBe(true);
    // The deploy ends (its run event); one that starts after that is still caught when Update is
    // clicked.
    deploying = [];
    act(() => {
      endOperationsOf("web-sqli");
    });
    await flush();
    expect(button.hasAttribute("disabled")).toBe(false);
    deploying = ["web-sqli"];
    fireEvent.click(button);
    await flush();
    expect(downloadAndInstall).not.toHaveBeenCalled();
  });

  it("stays hidden when up to date, and when the check fails", async () => {
    idleTauri();
    const { unmount } = render(<UpdateBanner />);
    await flush();
    expect(screen.queryByRole("status")).toBeNull();
    unmount();
    updater.fail = true;
    render(<UpdateBanner />);
    await flush();
    expect(screen.queryByRole("status")).toBeNull();
  });

  it("offers the new version, installs it and relaunches", async () => {
    const calls = idleTauri({ restart_app: () => null });
    const downloadAndInstall = vi.fn(() => Promise.resolve());
    updater.pending = { version: "1.5.0", downloadAndInstall };
    const user = userEvent.setup();
    render(<UpdateBanner />);
    await flush();
    expect(screen.getByRole("status").textContent).toContain("Version 1.5.0 is available.");
    // Ghost glass, not the jewel: it shows on every screen, beside each screen's own primary.
    expect(screen.getByRole("button", { name: "Update" }).className).toContain("btn-glass");
    await user.click(screen.getByRole("button", { name: "Update" }));
    await flush();
    expect(downloadAndInstall).toHaveBeenCalledTimes(1);
    expect(screen.getByRole("status").textContent).toContain("Update installed");
    expect(commands(calls)).toContain("restart_app");
  });

  it("disables the button while downloading", async () => {
    idleTauri();
    let finish: () => void = () => {};
    updater.pending = { version: "1.5.0", downloadAndInstall: () => new Promise<void>((r) => (finish = r)) };
    const user = userEvent.setup();
    render(<UpdateBanner />);
    await flush();
    await user.click(screen.getByRole("button", { name: "Update" }));
    const busy = screen.getByRole("button", { name: "Updating…" });
    expect(busy.hasAttribute("disabled")).toBe(true);
    finish();
    await flush();
  });

  it("says when the update failed", async () => {
    idleTauri();
    updater.pending = {
      version: "1.5.0",
      downloadAndInstall: () => Promise.reject(new Error("signature mismatch")),
    };
    await clickUpdate();
    expect(screen.getByRole("status").textContent).toContain("Update failed");
    // Retry stays possible.
    expect(screen.getByRole("button", { name: "Update" })).toBeTruthy();
  });

  it("keeps Restart now when the relaunch fails after a good install", async () => {
    // The relaunch failing used to report the (installed) update as failed, hiding Restart now.
    let restarts = 0;
    idleTauri({
      restart_app: () => {
        restarts++;
        throw new Error("relaunch denied");
      },
    });
    updater.pending = { version: "1.5.0", downloadAndInstall: () => Promise.resolve() };
    vi.spyOn(console, "warn").mockImplementation(() => {});
    const user = await clickUpdate();
    expect(screen.getByRole("status").textContent).toContain("Update installed");
    expect(screen.getByRole("status").textContent).not.toContain("failed");
    await user.click(screen.getByRole("button", { name: "Restart now" }));
    await flush();
    expect(restarts).toBe(2);
  });
});

describe("QuitGuard", () => {
  it("appears when a quit is blocked, with the count", async () => {
    installTauri();
    render(<QuitGuard />);
    await flush();
    expect(screen.queryByRole("alertdialog")).toBeNull();
    await emitSettled("quit-blocked", 3);
    expect(screen.getByRole("alertdialog").textContent).toContain("3 labs are being worked on");
    // Focus moves into the dialog.
    expect(screen.getByRole("alertdialog").contains(document.activeElement)).toBe(true);
  });

  it("reads a payload that isn't a count as one lab", async () => {
    installTauri();
    await blockQuit(null);
    expect(screen.getByRole("alertdialog").textContent).toContain("A lab is being worked on");
  });

  it("keeps waiting: the dialog closes and nothing quits", async () => {
    const calls = installTauri();
    const user = userEvent.setup();
    await blockQuit();
    await user.click(screen.getByRole("button", { name: "Keep waiting" }));
    expect(screen.queryByRole("alertdialog")).toBeNull();
    expect(commands(calls)).not.toContain("force_quit");
    expect(commands(calls)).not.toContain("linger_quit");
  });

  it.each([
    ["Quit anyway", "force_quit"],
    ["Finish in background", "linger_quit"],
  ])("%s calls %s once, and says so and re-enables the buttons if it fails", async (label, cmd) => {
    // Regression: the failure was dropped, and the buttons came back with no word of why.
    const warn = vi.spyOn(console, "warn").mockImplementation(() => undefined);
    let calls = 0;
    installTauri({
      [cmd]: () => {
        calls++;
        throw new Error("still busy");
      },
    });
    const user = userEvent.setup();
    await blockQuit();
    await user.click(screen.getByRole("button", { name: label }));
    await flush();
    expect(calls).toBe(1);
    expect(screen.getByRole("button", { name: label }).hasAttribute("disabled")).toBe(false);
    expect(warn).toHaveBeenCalledWith("Couldn’t quit:", new Error("still busy"));
    warn.mockRestore();
  });

  it("keeps Tab inside the dialog", async () => {
    installTauri();
    const user = userEvent.setup();
    await blockQuit();
    const buttons = within(screen.getByRole("alertdialog")).getAllByRole("button");
    // jsdom lays nothing out: every button reads as visible for the trap.
    buttons.forEach((b) => Object.defineProperty(b, "offsetParent", { get: () => document.body }));
    buttons[buttons.length - 1].focus();
    await user.tab();
    expect(document.activeElement).toBe(buttons[0]);
    await user.tab({ shift: true });
    expect(document.activeElement).toBe(buttons[buttons.length - 1]);
  });
});

describe("Screen", () => {
  const base = {
    report: null,
    checkError: null,
    auth: null,
    openLab: { slug: null, tick: 0 },
    onRefresh: vi.fn(),
    onNavigate: vi.fn(),
    onAuthChange: vi.fn(),
    onLabChange: vi.fn(),
  };

  it("waits for the machine check on Machine and Labs", () => {
    installTauri();
    const { rerender } = render(<Screen {...base} tab="machine" />);
    expect(document.body.textContent).toMatch(/checking/i);
    // Labs: the list's header and placeholder rows, not a bare spinner.
    rerender(<Screen {...base} tab="labs" />);
    expect(document.querySelector("[aria-busy=true]")).toBeTruthy();
    expect(document.body.textContent).toContain("Labs");
  });

  it("offers a retry when the machine check failed", async () => {
    installTauri();
    const onRefresh = vi.fn();
    const user = userEvent.setup();
    render(<Screen {...base} tab="machine" checkError="docker: permission denied" onRefresh={onRefresh} />);
    expect(screen.getByText("docker: permission denied")).toBeTruthy();
    await user.click(screen.getByRole("button", { name: /try again/i }));
    expect(onRefresh).toHaveBeenCalled();
  });

  it("says Events is coming soon", () => {
    installTauri();
    render(<Screen {...base} tab="events" />);
    expect(document.body.textContent).toMatch(/on the way/i);
  });

  it("signs in from the Labs screen", async () => {
    const calls = installTauri({ auth_login: () => ({ loggedIn: true, name: "Ada", email: "ada@example.com" }) });
    const onAuthChange = vi.fn();
    const user = userEvent.setup();
    render(<Screen {...base} tab="labs" report={readyReport()} auth={{ loggedIn: false, name: null, email: null }} onAuthChange={onAuthChange} />);
    await flush(50);
    // One banner above the list signs in, not a button on every row.
    expect(document.querySelector('[title="Sign in to start labs"]')).toBeNull();
    const signIn = screen.getAllByRole("button", { name: "Sign in" });
    expect(signIn).toHaveLength(1);
    await user.click(signIn[0]);
    await flush();
    expect(commands(calls)).toContain("auth_login");
    expect(onAuthChange).toHaveBeenCalledWith({ loggedIn: true, name: "Ada", email: "ada@example.com" });
  });
});

describe("SettingsWindowView", () => {
  it("draws its own title band on macOS only", async () => {
    installTauri();
    mockUserAgent("Mozilla/5.0 (Macintosh; Intel Mac OS X 14_0)");
    const { unmount } = render(<SettingsWindowView auth={null} onAuthChange={vi.fn()} />);
    await flush();
    expect(document.querySelector("[data-tauri-drag-region]")?.textContent).toBe("Settings");
    unmount();
    mockUserAgent("Mozilla/5.0 (Windows NT 10.0; Win64; x64)");
    render(<SettingsWindowView auth={null} onAuthChange={vi.fn()} />);
    await flush();
    expect(document.querySelector("[data-tauri-drag-region]")).toBeNull();
  });

  it("knows the Settings window by its URL", () => {
    expect(isSettingsWindow()).toBe(false);
    window.history.pushState({}, "", "/?window=settings");
    expect(isSettingsWindow()).toBe(true);
    window.history.pushState({}, "", "/");
  });
});

describe("useShellMachineReport", () => {
  it("reports the check, or why it failed, and re-checks on focus at most every 15 s", async () => {
    const warned = vi.spyOn(console, "warn").mockImplementation(() => {});
    let fail = true;
    const calls = installTauri({
      system_check: () => {
        if (fail) throw new Error("docker hung");
        return readyReport();
      },
    });
    const now = vi.spyOn(Date, "now").mockReturnValue(1_000_000);
    const { result } = renderHook(() => useShellMachineReport());
    await act(() => result.current.check());
    expect(result.current.checkError).toContain("docker hung");
    expect(result.current.report).toBeNull();
    // Regression: the shell's own copy of this hook never logged a failure.
    expect(warned.mock.calls.filter(([what]) => what === "system check:")).toHaveLength(1);

    fail = false;
    // Too soon: no re-check.
    now.mockReturnValue(1_005_000);
    fireEvent.focus(window);
    await flush();
    expect(commands(calls).filter((c) => c === "system_check")).toHaveLength(1);
    now.mockReturnValue(1_020_000);
    fireEvent.focus(window);
    await flush();
    expect(commands(calls).filter((c) => c === "system_check")).toHaveLength(2);
    expect(result.current.report?.os).toBe("macos");
    expect(result.current.checkError).toBeNull();
  });
});

describe("AppShell", () => {
  beforeEach(() => {
    localStorage.setItem("cyberctf.onboarded", "1");
  });

  it("shows the onboarding on first launch", async () => {
    localStorage.removeItem("cyberctf.onboarded");
    installTauri();
    render(<AppShell />);
    await flush(50);
    expect(screen.queryByRole("navigation")).toBeNull();
  });

  // Regression: the onboarding mounted no confirmation dialog, so a question asked there (Restart
  // computer, after Turn on WSL 2) was answered "no" at once: the button did nothing at all.
  it("asks a destructive question during the onboarding in the app's own dialog", async () => {
    localStorage.removeItem("cyberctf.onboarded");
    installTauri();
    render(<AppShell />);
    await flush(50);
    let answer: boolean | undefined;
    act(() => {
      void confirmDestructive({ title: "Restart your computer now?", message: "Save your work first.", confirm: "Restart computer" }).then((a) => {
        answer = a;
      });
    });
    const dialog = await screen.findByRole("alertdialog");
    expect(dialog.textContent).toContain("Restart your computer now?");
    await userEvent.setup().click(within(dialog).getByRole("button", { name: "Restart computer" }));
    await flush(10);
    expect(answer).toBe(true);
  });

  it("opens the palette with Ctrl+K, and closes it with Escape", async () => {
    installTauri();
    const user = userEvent.setup();
    await openMainWindow();
    expect(screen.queryByRole("dialog")).toBeNull();
    await user.keyboard("{Control>}k{/Control}");
    // The search field takes focus on the next animation frame: Escape is read inside the palette.
    await focusedPalette();
    await user.keyboard("{Escape}");
    expect(screen.queryByRole("dialog")).toBeNull();
  });

  it("jumps to the lab search with /", async () => {
    installTauri();
    await openMainWindow();
    fireEvent.keyDown(window, { key: "/" });
    await flush(50);
    expect(document.querySelector("[data-lab-search]")).not.toBeNull();
  });

  it("opens Settings with Ctrl+, on Windows and Linux", async () => {
    const calls = installTauri({ open_settings: () => null });
    await openMainWindow();
    fireEvent.keyDown(window, { key: ",", ctrlKey: true });
    await flush();
    expect(commands(calls)).toContain("open_settings");
  });

  it("leaves Cmd+, to the macOS menu", async () => {
    mockUserAgent("Mozilla/5.0 (Macintosh; Intel Mac OS X 14_0)");
    const calls = installTauri({ open_settings: () => null });
    await openMainWindow();
    fireEvent.keyDown(window, { key: ",", metaKey: true });
    await flush();
    expect(commands(calls)).not.toContain("open_settings");
  });

  it("says when Settings can't open", async () => {
    installTauri({
      open_settings: () => {
        throw new Error("window busy");
      },
    });
    toastsShown();
    await openMainWindow();
    fireEvent.keyDown(window, { key: ",", ctrlKey: true });
    await flush();
    expect(document.body.textContent).toContain("window busy");
  });

  it("switches screens when Settings asks, and ignores unknown ones", async () => {
    const calls = installTauri();
    await openMainWindow();
    await act(() => emit(NAVIGATE_EVENT, "server"));
    await flush(50);
    expect(commands(calls)).toContain("server_list");
    await act(() => emit(NAVIGATE_EVENT, "nowhere"));
    await flush();
    expect(screen.getByRole("navigation")).toBeTruthy();
  });

  it("keeps the shortcuts off behind the onboarding", () => {
    // Regression (#131): Ctrl+K pressed during the onboarding opened the palette when it ended,
    // and "/" switched the screen behind it.
    const shortcuts = { togglePalette: vi.fn(), openSettings: vi.fn(), findLab: vi.fn() };
    const { rerender } = renderHook(
      ({ onboarded }) => {
        useAppShortcuts(shortcuts, onboarded);
      },
      { initialProps: { onboarded: false } },
    );
    const press = () => {
      fireEvent.keyDown(window, { key: "k", ctrlKey: true });
      fireEvent.keyDown(window, { key: "/" });
    };
    press();
    expect(shortcuts.togglePalette).not.toHaveBeenCalled();
    expect(shortcuts.findLab).not.toHaveBeenCalled();
    rerender({ onboarded: true });
    press();
    expect(shortcuts.togglePalette).toHaveBeenCalledOnce();
    expect(shortcuts.findLab).toHaveBeenCalledOnce();
  });

  it("shows the onboarding again when Settings asks", async () => {
    installTauri();
    await openMainWindow();
    await act(() => emit(REPLAY_ONBOARDING_EVENT, null));
    await flush(50);
    expect(screen.queryByRole("navigation")).toBeNull();
  });

  it("runs as just the Settings screen in the Settings window", async () => {
    window.history.pushState({}, "", "/?window=settings");
    try {
      installTauri();
      render(<AppShell />);
      await flush(50);
      // No sidebar: the Settings screen alone.
      expect(document.querySelector("aside")).toBeNull();
      expect(document.querySelector("main")).not.toBeNull();
    } finally {
      window.history.pushState({}, "", "/");
    }
  });
});

describe("LaunchConfirm", () => {
  const request = {
    sessionId: "sess-9",
    labName: "S3 leak",
    repository: "cyber-courses/lab-s3",
    commit: "0123456789abcdef0123",
    place: "cloud",
    target: "AWS sandbox",
    privileged: false,
    expiresAtMs: Date.now() + 180_000,
  };

  it.each([
    ["Run on my cloud", true],
    ["Decline", false],
  ])("%s answers the agent once, then closes", async (label, approve) => {
    const calls = installTauri({ confirm_launch: () => true });
    const user = userEvent.setup();
    await askLaunch(request);
    const dialog = screen.getByRole("alertdialog");
    expect(dialog.textContent).toContain("AWS sandbox");
    expect(dialog.textContent).toContain("cyber-courses/lab-s3");
    // The commit, shortened.
    expect(dialog.textContent).toContain("commit: 0123456789ab");
    expect(dialog.textContent).not.toContain("0123456789abc");
    await user.click(screen.getByRole("button", { name: label }));
    await flush();
    expect(calls.filter((c) => c.cmd === "confirm_launch").map((c) => c.args)).toEqual([{ sessionId: "sess-9", approve }]);
    expect(screen.queryByRole("alertdialog")).toBeNull();
  });

  it("says an answer the launch no longer waited for started nothing", async () => {
    // Regression: an answer that came after the agent stopped waiting closed the prompt as if it
    // had been taken; the lab never started and nothing said why.
    installTauri({ confirm_launch: () => false });
    const user = userEvent.setup();
    await askLaunch(request);
    await user.click(screen.getByRole("button", { name: "Run on my cloud" }));
    await flush();
    expect(screen.getByRole("alertdialog").textContent).toContain(translate("app.launchConfirm.expired"));
    expect(screen.queryByRole("button", { name: "Run on my cloud" })).toBeNull();
  });

  it("says when the answer couldn't be sent", async () => {
    installTauri({
      confirm_launch: () => {
        throw new Error("agent gone");
      },
    });
    toastsShown();
    const user = userEvent.setup();
    render(
      <>
        <LaunchConfirm />
        <Toaster />
      </>,
    );
    await flush();
    await emitSettled("launch-confirm", request);
    await user.click(screen.getByRole("button", { name: "Decline" }));
    await flush();
    expect(document.body.textContent).toContain("agent gone");
    expect(screen.queryByRole("alertdialog")).toBeNull();
  });
});

describe("useAuthSession", () => {
  it("reads as signed out when the first read fails", async () => {
    installTauri({
      auth_status: () => {
        throw new Error("keychain locked");
      },
    });
    const { result } = renderHook(() => useAuthSession());
    act(() => {
      result.current.init();
    });
    await flush();
    expect(result.current.auth).toEqual({ loggedIn: false, name: null, email: null });
  });

  it("takes and tells the other windows a sign-in started by any view, once", async () => {
    // Regression (#131): the status went only to the view that started the sign-in, so one
    // started on the onboarding and then skipped left the window signed out, and one started
    // from Home or a lab never reached the Settings window.
    const ada: AuthStatus = { loggedIn: true, name: "Ada", email: "ada@example.com" };
    let status: AuthStatus = { loggedIn: false, name: null, email: null };
    installTauri({
      auth_status: () => status,
      auth_login: () => (status = ada),
    });
    const told = vi.fn();
    const unlisten = await listen(AUTH_CHANGED_EVENT, told);
    const { result } = renderHook(() => useAuthSession());
    act(() => {
      result.current.init();
    });
    await flush();
    // A view that is gone by the time it ends started it: nobody passes its status on.
    await act(() => signIn());
    await flush();
    expect(result.current.auth).toEqual(ada);
    // The view that started it, still there, passes it on too: the other windows hear it once.
    act(() => {
      result.current.changed(ada);
    });
    await flush();
    expect(told).toHaveBeenCalledTimes(1);
    unlisten();
  });

  it("reads the session again on focus, a signed-out action, or another window's change", async () => {
    let status = { loggedIn: true, name: "Ada" as string | null, email: "ada@example.com" as string | null };
    const calls = installTauri({ auth_status: () => status });
    const { result } = renderHook(() => useAuthSession());
    act(() => {
      result.current.init();
    });
    await flush();
    expect(result.current.auth?.loggedIn).toBe(true);
    status = { loggedIn: false, name: null, email: null };
    fireEvent(window, new Event(SIGNED_OUT_EVENT));
    await flush();
    expect(result.current.auth?.loggedIn).toBe(false);
    const before = calls.filter((c) => c.cmd === "auth_status").length;
    fireEvent.focus(window);
    await act(() => emit(AUTH_CHANGED_EVENT, null));
    await flush();
    expect(calls.filter((c) => c.cmd === "auth_status").length).toBe(before + 2);
  });

  it("says once, as a toast, when a re-read finds the session expired under the app", async () => {
    let status: AuthStatus = { loggedIn: true, name: "Ada", email: "ada@example.com" };
    installTauri({ auth_status: () => status });
    render(<Toaster />);
    const { result } = renderHook(() => useAuthSession());
    act(() => {
      result.current.init();
    });
    await flush();
    status = { loggedIn: false, name: null, email: null, sessionExpired: true };
    fireEvent(window, new Event(SIGNED_OUT_EVENT));
    await flush();
    expect(result.current.auth?.sessionExpired).toBe(true);
    expect(screen.getByRole("status").textContent).toContain("Signed out");
    expect(screen.getByRole("status").textContent).toContain("Your session expired. Sign in again to continue.");
    // Read again, still expired: not said twice.
    fireEvent(window, new Event(SIGNED_OUT_EVENT));
    await flush();
    expect(screen.getAllByRole("status")).toHaveLength(1);
  });

  it("keeps the last session when a re-read fails, and tells other windows of a change", async () => {
    let fail = false;
    installTauri({
      auth_status: () => {
        if (fail) throw new Error("offline");
        return { loggedIn: true, name: "Ada", email: "ada@example.com" };
      },
    });
    const heard = vi.fn();
    await listen(AUTH_CHANGED_EVENT, heard);
    const { result } = renderHook(() => useAuthSession());
    act(() => {
      result.current.init();
    });
    await flush();
    fail = true;
    act(() => {
      result.current.reread();
    });
    await flush();
    expect(result.current.auth?.name).toBe("Ada");
    act(() => {
      result.current.changed({ loggedIn: false, name: null, email: null });
    });
    await flush();
    expect(result.current.auth?.loggedIn).toBe(false);
    expect(heard).toHaveBeenCalled();
  });
  // Regression: the reads weren't ordered, so an older read answering signed out after a
  // sign-in here left the window signed out (and its poll off, so nothing read it again).
  it("keeps a sign-in made here over an older read answering after it", async () => {
    // The core's answer: signed out until the sign-in here, which the window's own change event
    // reads again.
    const pending = deferred<AuthStatus>();
    let reads = 0;
    installTauri({ auth_status: () => (reads++ === 0 ? pending.promise : { loggedIn: true, name: "Ada", email: "ada@example.com" }) });
    const { result } = renderHook(() => useAuthSession());
    act(() => {
      result.current.reread();
    });
    act(() => {
      result.current.changed({ loggedIn: true, name: "Ada", email: "ada@example.com" });
    });
    await settle(() => {
      pending.resolve({ loggedIn: false, name: null, email: null });
    });
    await flush();
    expect(result.current.auth?.loggedIn).toBe(true);
  });

  it("drops the first read's answer when the session changed here meanwhile", async () => {
    const first = deferred<AuthStatus>();
    let reads = 0;
    installTauri({ auth_status: () => (reads++ === 0 ? first.promise : { loggedIn: true, name: "Ada", email: "ada@example.com" }) });
    const { result } = renderHook(() => useAuthSession());
    act(() => {
      result.current.init();
      result.current.setAuth({ loggedIn: true, name: "Ada", email: "ada@example.com" });
    });
    await settle(() => {
      first.resolve({ loggedIn: false, name: null, email: null });
    });
    await flush();
    expect(result.current.auth?.loggedIn).toBe(true);
  });

  it("keeps only the newest read's answer when reads answer out of order", async () => {
    const answers: Deferred<AuthStatus>[] = [];
    installTauri({
      auth_status: () => {
        const d = deferred<AuthStatus>();
        answers.push(d);
        return d.promise;
      },
    });
    const { result } = renderHook(() => useAuthSession());
    act(() => {
      result.current.reread();
      result.current.reread();
    });
    await flush();
    await settle(() => {
      answers[1].resolve({ loggedIn: true, name: "Ada", email: "ada@example.com" });
    });
    await settle(() => {
      answers[0].resolve({ loggedIn: false, name: null, email: null });
    });
    await flush();
    expect(result.current.auth?.loggedIn).toBe(true);
  });
});

describe("AppShell palette", () => {
  const paletteField = () => must(screen.getByRole("dialog").querySelector("input"), "the palette's search field");

  it("runs a screen or an action from the palette", async () => {
    const calls = installTauri({ open_settings: () => null });
    const user = userEvent.setup();
    await openMainWindow(80);
    await user.click(screen.getByRole("button", { name: /find/i }));
    await user.type(paletteField(), "Cloud");
    await user.keyboard("{Enter}");
    await flush(50);
    expect(screen.queryByRole("dialog")).toBeNull();
    expect(screen.getByRole("button", { current: "page" }).textContent).toContain("Cloud");
    await user.keyboard("{Control>}k{/Control}");
    await user.type(paletteField(), "settings");
    await user.keyboard("{Enter}");
    await flush();
    expect(commands(calls)).toContain("open_settings");
  });
});
