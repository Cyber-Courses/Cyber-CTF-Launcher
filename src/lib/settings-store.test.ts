// @vitest-environment jsdom
import { describe, expect, it, vi } from "vitest";
import { emit } from "@tauri-apps/api/event";
import { installTauri, rejects } from "@/test/tauri";
import { changeSettings, loadSettings, settingsNow, subscribeSettings } from "@/lib/settings-store";
import { getPortMode, getVmProvider, setPortMode } from "@/lib/settings";
import { SETTINGS_DEFAULTS } from "@/lib/tauri/generated/SettingsDefaults";
import type { Settings } from "@/lib/tauri";
import { deferred } from "@/test/deferred";

const settings = (over: Partial<Settings>): Settings => ({ ...SETTINGS_DEFAULTS, ...over });

describe("the settings' copy in a window", () => {
  it("reads the settings from the core, once", async () => {
    const calls = installTauri({ settings_get: () => settings({ vmProvider: "utm" }) });
    await Promise.all([loadSettings(), loadSettings()]);
    expect(getVmProvider()).toBe("utm");
    expect(calls.filter((c) => c.cmd.startsWith("settings_")).map((c) => c.cmd)).toEqual(["settings_get"]);
  });

  it("keeps the defaults, logged, when the core can't answer", async () => {
    const warned = vi.spyOn(console, "warn").mockImplementation(() => {});
    installTauri({ settings_get: rejects({ code: "other", message: "the launcher's store: locked" }) });
    await loadSettings();
    expect(settingsNow()).toEqual(SETTINGS_DEFAULTS);
    expect(warned).toHaveBeenCalled();
    warned.mockRestore();
  });

  it("applies a change at once, then takes the core's answer, which follows its rules", async () => {
    const calls = installTauri({ settings_change: () => settings({ attackImage: null }) });
    changeSettings({ setting: "attackImage", value: "cyberctf/attack-box:latest" });
    expect(settingsNow().attackImage).toBe("cyberctf/attack-box:latest");
    await vi.waitFor(() => {
      expect(settingsNow().attackImage).toBeNull();
    });
    expect(calls.find((c) => c.cmd === "settings_change")?.args).toEqual({ changes: [{ setting: "attackImage", value: "cyberctf/attack-box:latest" }] });
  });

  it("keeps asking for the hypervisor and a saved one as one choice, as the core does", () => {
    installTauri({ settings_change: () => new Promise(() => undefined) });
    changeSettings({ setting: "vmProvider", value: "utm" });
    expect(settingsNow()).toMatchObject({ vmProvider: "utm", vmProviderAsk: false });
    changeSettings({ setting: "vmProviderAsk", value: true });
    expect(settingsNow()).toMatchObject({ vmProvider: null, vmProviderAsk: true });
    changeSettings({ setting: "vmProviderAsk", value: false });
    expect(settingsNow()).toMatchObject({ vmProvider: null, vmProviderAsk: false });
    changeSettings({ setting: "vmProvider", value: "qemu" });
    changeSettings({ setting: "vmProviderAsk", value: false });
    expect(settingsNow()).toMatchObject({ vmProvider: "qemu", vmProviderAsk: false });
  });

  it("keeps a change the core refused for this window, logged", async () => {
    const warned = vi.spyOn(console, "warn").mockImplementation(() => {});
    installTauri({ settings_change: rejects({ code: "other", message: "the launcher's store: read-only" }) });
    setPortMode("random");
    await vi.waitFor(() => {
      expect(warned).toHaveBeenCalledWith("saving a setting:", expect.anything());
    });
    expect(getPortMode()).toBe("random");
    warned.mockRestore();
  });

  it("follows a change another window made, and tells its readers", async () => {
    installTauri({ settings_get: () => SETTINGS_DEFAULTS });
    await loadSettings();
    const seen = vi.fn();
    const off = subscribeSettings(seen);
    await emit("settings-changed", settings({ dockerEngine: "orbstack" }));
    await vi.waitFor(() => {
      expect(settingsNow().dockerEngine).toBe("orbstack");
    });
    expect(seen).toHaveBeenCalled();
    off();
  });
  // Regression: another window's change that came while this one's was pending was dropped, and
  // this window kept the setting as it was until its next change.
  it("takes another window's change that came while its own was pending, once that is answered", async () => {
    const answer = deferred<Settings>();
    let core = SETTINGS_DEFAULTS;
    installTauri({ settings_get: () => core, settings_change: () => answer.promise });
    await loadSettings();
    changeSettings({ setting: "portMode", value: "random" });
    core = settings({ portMode: "random", dockerEngine: "orbstack" });
    await emit("settings-changed", core);
    expect(settingsNow().dockerEngine).not.toBe("orbstack");
    // The core's answer to this window's change, from before the other window's.
    answer.resolve(settings({ portMode: "random" }));
    await vi.waitFor(() => {
      expect(settingsNow().dockerEngine).toBe("orbstack");
    });
    expect(settingsNow().portMode).toBe("random");
  });

  it("doesn't take that re-read over a change sent while it was on its way", async () => {
    const reread = deferred<Settings>();
    let reads = 0;
    let changes = 0;
    installTauri({
      settings_get: () => (reads++ === 0 ? SETTINGS_DEFAULTS : reread.promise),
      // The second change stays unanswered: this window's copy is its own until it is.
      settings_change: () => (changes++ === 0 ? settings({ portMode: "random" }) : new Promise(() => {})),
    });
    await loadSettings();
    changeSettings({ setting: "portMode", value: "random" });
    await emit("settings-changed", settings({ dockerEngine: "orbstack" }));
    await vi.waitFor(() => {
      expect(reads).toBe(2);
    });
    changeSettings({ setting: "portMode", value: "default" });
    reread.resolve(settings({ portMode: "random", dockerEngine: "orbstack" }));
    // Its answer lands (the mock core answers within a few microtasks) and is dropped.
    await reread.promise;
    for (let i = 0; i < 20; i++) await Promise.resolve();
    expect(settingsNow().portMode).toBe("default");
  });
});
