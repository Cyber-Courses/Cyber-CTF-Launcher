// @vitest-environment jsdom
import { describe, expect, it, vi } from "vitest";
import { installTauri } from "@/test/tauri";

// The window's one update check: an update it no longer offers (a newer check found another, or
// none) is closed, the updater plugin's resource behind it let go.

const updater = vi.hoisted(() => ({ answer: (): Promise<unknown> => Promise.resolve(null) }));
vi.mock("@tauri-apps/plugin-updater", () => ({ check: () => updater.answer() }));

const { checkForUpdate, checkOnLaunch } = await import("@/lib/update-check");

const found = (version: string) => ({ version, downloadAndInstall: vi.fn(() => Promise.resolve()), close: vi.fn(() => Promise.resolve()) });

describe("the update check", () => {
  it("closes the update a newer check replaces, and keeps the one it offers", async () => {
    installTauri();
    const first = found("1.5.0");
    const second = found("1.6.0");
    updater.answer = () => Promise.resolve(first);
    await checkForUpdate();
    updater.answer = () => Promise.resolve(second);
    await checkForUpdate();
    await vi.waitFor(() => {
      expect(first.close).toHaveBeenCalledOnce();
    });
    expect(second.close).not.toHaveBeenCalled();
    updater.answer = () => Promise.resolve(null);
    await checkForUpdate();
    await vi.waitFor(() => {
      expect(second.close).toHaveBeenCalledOnce();
    });
  });

  it("checks on launch only while nothing was checked: an update found stays offered", async () => {
    installTauri({ managed_settings: () => ({ updates: "inApp" }) });
    const update = found("1.5.0");
    const asked = vi.fn(() => Promise.resolve(update));
    updater.answer = asked;
    checkOnLaunch();
    await vi.waitFor(() => {
      expect(asked).toHaveBeenCalledOnce();
    });
    await new Promise((r) => setTimeout(r, 10));
    checkOnLaunch();
    await new Promise((r) => setTimeout(r, 10));
    expect(asked).toHaveBeenCalledOnce();
    expect(update.close).not.toHaveBeenCalled();
  });
});
