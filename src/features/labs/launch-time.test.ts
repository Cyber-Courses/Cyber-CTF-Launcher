import { describe, expect, it } from "vitest";
import { formatMinutes, launchTimeOf, launchTimeText } from "@/features/labs/launch-time";
import { applyChange } from "@/lib/settings-store";
import { translate } from "@/lib/i18n";
import { SETTINGS_DEFAULTS } from "@/lib/tauri/generated/SettingsDefaults";
import type { LabPlacement } from "@/lib/tauri";

const t = translate;
const MIN = 60_000;
const here: LabPlacement = { kind: "vms", provider: "qemu" };

describe("a lab's start time", () => {
  it("is in whole minutes, rounded, and under a minute says so", () => {
    expect(formatMinutes(t, 0)).toBe("< 1 min");
    expect(formatMinutes(t, 59_999)).toBe("< 1 min");
    expect(formatMinutes(t, MIN)).toBe("1 min");
    expect(formatMinutes(t, 17 * MIN + 29_000)).toBe("17 min");
    expect(formatMinutes(t, 17 * MIN + 30_000)).toBe("18 min");
    expect(formatMinutes(t, Number.NaN)).toBe("< 1 min");
  });

  it("says the estimate and the last start in their own words", () => {
    expect(launchTimeText(t, { kind: "estimate", ms: 18 * MIN })).toBe("≈ 18 min to start");
    expect(launchTimeText(t, { kind: "measured", ms: 17 * MIN })).toBe("Last start: 17 min");
    expect(launchTimeText(t, { kind: "measured", ms: 20_000 })).toBe("Last start: < 1 min");
  });

  it("prefers the last start here, where the lab starts again, over the declared estimate", () => {
    const lab = { id: "goad", launchMinutes: 18 };
    const times = { goad: { vms: 17 * MIN, cloud: 5 * MIN } };
    expect(launchTimeOf(lab, times, here)).toEqual({ kind: "measured", ms: 17 * MIN });
    expect(launchTimeOf(lab, times, { kind: "cloud", account: "aws1", form: "vmPerMachine" })).toEqual({ kind: "measured", ms: 5 * MIN });
    // Never started at that kind of place, or never started: the estimate.
    expect(launchTimeOf(lab, times, { kind: "server", host: "pve" })).toEqual({ kind: "estimate", ms: 18 * MIN });
    expect(launchTimeOf(lab, {}, null)).toEqual({ kind: "estimate", ms: 18 * MIN });
  });

  it("has none without a declared estimate the catalogue allows", () => {
    for (const launchMinutes of [undefined, null, 0, 601, 2.5, -1])
      expect(launchTimeOf({ id: "web", launchMinutes }, {}, null), String(launchMinutes)).toBeNull();
    expect(launchTimeOf({ id: "web", launchMinutes: 600 }, {}, null)).toEqual({ kind: "estimate", ms: 600 * MIN });
  });
});

describe("the start times kept with the settings", () => {
  it("keeps one per lab and kind of place, a later start replacing it, and forgets them with the lab", () => {
    let s = applyChange(SETTINGS_DEFAULTS, { setting: "startTook", value: { lab: "goad", place: here, ms: 20 * MIN } });
    s = applyChange(s, { setting: "startTook", value: { lab: "goad", place: { kind: "cloud", account: "aws1", form: "vmPerMachine" }, ms: 5 * MIN } });
    s = applyChange(s, { setting: "startTook", value: { lab: "goad", place: { kind: "vms", provider: "virtualbox" }, ms: 17 * MIN } });
    s = applyChange(s, { setting: "startTook", value: { lab: "web", place: { kind: "docker", engine: null, defaultPorts: false }, ms: 30_000 } });
    expect(s.startTimes).toEqual({ goad: { vms: 17 * MIN, cloud: 5 * MIN }, web: { docker: 30_000 } });
    // A resume keeps them; the lab removed forgets its own.
    s = applyChange(s, { setting: "lastRun", value: { lab: "goad", at: 5, place: null } });
    expect(Object.keys(s.startTimes)).toEqual(["goad", "web"]);
    s = applyChange(s, { setting: "lastRun", value: { lab: "goad", at: null, place: null } });
    expect(s.startTimes).toEqual({ web: { docker: 30_000 } });
  });
});
