import { describe, expect, it } from "vitest";
import type { ActiveOperation, LabStatus, SystemReport } from "@/lib/tauri";
import { activeLabs, breadcrumbs, engineSummary, isNavTab, isTyping, shortcutFor, type SidebarLab, type Tab } from "@/components/shell/shell-model";
import { hypervisors } from "@/test/fixtures";
import { runningFrom } from "@/features/labs/labs-test-kit";

/** `activeLabs` with the shared rule over `statuses`, the scan seeing `scan`. */
const active = (
  labs: SidebarLab[],
  ops: Map<string, ActiveOperation>,
  scan: Set<string>,
  statuses: Partial<Record<string, LabStatus>>,
  errors: Record<string, unknown> = {},
) => activeLabs(labs, ops, scan, runningFrom(statuses, { scanned: scan, errors }));

const title = (tab: Tab) => tab.toUpperCase();
const key = (key: string, mods: Partial<Record<"metaKey" | "ctrlKey" | "altKey", boolean>> = {}) => ({
  key,
  metaKey: false,
  ctrlKey: false,
  altKey: false,
  ...mods,
});

describe("shell navigation", () => {
  it("knows the sidebar's screens", () => {
    expect(isNavTab("machine")).toBe(true);
    expect(isNavTab("events")).toBe(true);
    // Settings has its own window: not a sidebar entry.
    expect(isNavTab("settings")).toBe(false);
    expect(isNavTab("nope")).toBe(false);
  });

  it("builds the breadcrumb", () => {
    expect(breadcrumbs("labs", "Juice Shop", title)).toEqual(["LABS", "Juice Shop"]);
    expect(breadcrumbs("labs", null, title)).toEqual(["LABS"]);
    expect(breadcrumbs("settings", "ignored", title)).toEqual(["SETTINGS"]);
    // Regression: Servers and Cloud read "This machine / …", which they aren't.
    expect(breadcrumbs("cloud", null, title)).toEqual(["CLOUD"]);
    expect(breadcrumbs("server", null, title)).toEqual(["SERVER"]);
  });
});

describe("engineSummary", () => {
  const report = (patch: Partial<SystemReport>) =>
    ({
      docker: { installed: true, version: "Docker version 29.5.3, build d1c06ef" },
      dockerRunning: true,
      dockerEngine: "orbstack",
      ...patch,
      ...hypervisors(patch.vmProviders ?? []),
    }) as unknown as SystemReport;

  it("names the running engine with its version", () => {
    expect(engineSummary(report({})).engine).toBe("OrbStack 29.5.3");
    expect(engineSummary(report({ docker: { installed: true, version: null } })).engine).toBe("OrbStack");
  });

  it("has no engine line while Docker is down or unidentified", () => {
    expect(engineSummary(report({ dockerRunning: false })).engine).toBeNull();
    expect(engineSummary(report({ dockerEngine: null })).engine).toBeNull();
  });

  it("names the first local hypervisor that can run", () => {
    const vmProviders = [
      { provider: "proxmox", remote: true, available: true, hypervisor: null },
      { provider: "virtualbox", remote: false, available: true, hypervisor: false },
      { provider: "qemu", remote: false, available: true, hypervisor: true },
    ] as SystemReport["vmProviders"];
    expect(engineSummary(report({ vmProviders })).hypervisor).toBe("QEMU");
    expect(engineSummary(report({})).hypervisor).toBeNull();
    // Settings' choice comes first when it is ready; one that isn't falls back to the first ready.
    const two = [...vmProviders, { provider: "utm", remote: false, available: true, hypervisor: true }] as typeof vmProviders;
    expect(engineSummary(report({ vmProviders: two }), "utm").hypervisor).toBe("UTM");
    expect(engineSummary(report({ vmProviders: two }), "virtualbox").hypervisor).toBe("QEMU");
  });
});

describe("activeLabs", () => {
  const labs = ["a", "b", "c", "d"].map((id) => ({ id, slug: id, title: id.toUpperCase(), category: "web" }));
  const status = (running: boolean) => ({ running }) as LabStatus;

  it("lists deploying, busy and scanned-running labs, in catalogue order", () => {
    const launch: ActiveOperation = { labId: "b", op: "launch", machine: null, deploying: true, step: null };
    const op: ActiveOperation = { labId: "c", op: "pause", machine: null, deploying: false, step: "Saving state" };
    const out = active(
      labs,
      new Map([
        ["b", launch],
        ["c", op],
      ]),
      new Set(["d"]),
      {},
    );
    expect(out.map((l) => l.id)).toEqual(["b", "c", "d"]);
    expect(out[0].op).toBe(launch);
    expect(out[1].op).toBe(op);
    expect(out[2].op).toBeNull();
  });

  it("keeps the labs the list doesn't have (the catalogue unreachable), by id", () => {
    const op: ActiveOperation = { labId: "lab-goad", op: "launch", machine: "SRV02", deploying: true, step: "Configure SRV02" };
    const out = active([], new Map([["lab-goad", op]]), new Set(["lab-invoice", "lab-gone"]), { "lab-gone": status(false) });
    expect(out.map((l) => [l.id, l.title, l.slug])).toEqual([
      ["lab-goad", "Goad", ""],
      ["lab-invoice", "Invoice", ""],
    ]);
    expect(out[0].op).toBe(op);
  });

  it("opens an imported lab the list doesn't have yet by its id", () => {
    const imported: ActiveOperation = { labId: "local-invoice-portal-api", op: "launch", machine: null, deploying: true, step: null };
    const out = active([], new Map([[imported.labId, imported]]), new Set(["lab-invoice"]), {});
    expect(out.map((l) => [l.id, l.slug])).toEqual([
      ["lab-invoice", ""],
      ["local-invoice-portal-api", "local-invoice-portal-api"],
    ]);
  });

  it("lets a lab's own status overrule the workload scan", () => {
    const out = active(labs, new Map(), new Set(["a", "d"]), { a: status(false), d: status(true) });
    expect(out.map((l) => l.id)).toEqual(["d"]);
  });
});

describe("shortcutFor", () => {
  it("toggles the palette with Cmd/Ctrl+K, even while typing", () => {
    expect(shortcutFor(key("k", { metaKey: true }), true, true)).toBe("palette");
    expect(shortcutFor(key("K", { ctrlKey: true }), false, false)).toBe("palette");
    expect(shortcutFor(key("k"), false, false)).toBeNull();
  });

  it("opens Settings with Ctrl+, outside macOS only", () => {
    expect(shortcutFor(key(",", { ctrlKey: true }), false, false)).toBe("settings");
    expect(shortcutFor(key(",", { metaKey: true }), true, false)).toBeNull();
  });

  it("jumps to the lab search with a bare / outside text fields", () => {
    expect(shortcutFor(key("/"), true, false)).toBe("findLab");
    expect(shortcutFor(key("/"), true, true)).toBeNull();
    expect(shortcutFor(key("/", { altKey: true }), true, false)).toBeNull();
  });

  it("treats inputs, text areas and editable content as typing", () => {
    expect(isTyping(null)).toBe(false);
    expect(isTyping({ tagName: "INPUT" } as unknown as Element)).toBe(true);
    expect(isTyping({ tagName: "TEXTAREA" } as unknown as Element)).toBe(true);
    expect(isTyping({ tagName: "DIV", isContentEditable: true } as unknown as Element)).toBe(true);
    expect(isTyping({ tagName: "BUTTON", isContentEditable: false } as unknown as Element)).toBe(false);
  });
});

// Odd inputs: sets in another order, missing labs, half-known engines, unusual keys.
describe("shell model: edges", () => {
  const labs: SidebarLab[] = ["a", "b", "c"].map((id) => ({ id, slug: id, title: id, category: "Web" }));
  const op = (labId: string, o: ActiveOperation["op"] = "pause"): ActiveOperation => ({ labId, op: o, machine: null, deploying: o === "launch", step: null });
  const status = (running: boolean) => ({ running }) as LabStatus;
  const report = (patch: Partial<SystemReport>) =>
    ({
      docker: { installed: true, version: null },
      dockerRunning: true,
      dockerEngine: null,
      ...patch,
      ...hypervisors(patch.vmProviders ?? []),
    }) as SystemReport;

  describe("activeLabs: edges", () => {
    it("lists labs in catalogue order whatever the order of the operations", () => {
      const out = active(
        labs,
        new Map([
          ["c", op("c", "launch")],
          ["a", op("a")],
        ]),
        new Set(),
        {},
      );
      expect(out.map((l) => l.id)).toEqual(["a", "c"]);
      expect(out[0].op?.op).toBe("pause");
      expect(out[1].op?.op).toBe("launch");
    });

    it("an operation lists a lab even when its status says stopped; a running status alone never does", () => {
      const out = active(labs, new Map([["a", op("a", "shutdown")]]), new Set(), { a: status(false), b: status(true) });
      expect(out.map((l) => l.id)).toEqual(["a"]);
    });

    it("a scanned lab without a status yet is listed, whether it runs not known", () => {
      const out = active(labs, new Map(), new Set(["b"]), {});
      expect(out.map((l) => [l.id, l.runs])).toEqual([["b", "unknown"]]);
    });

    it("a scanned lab whose read failed is listed as unknown; with Docker down, not at all", () => {
      const scan = new Set(["a", "b"]);
      const out = active(
        labs,
        new Map(),
        scan,
        {},
        { a: { code: "runnerUnreachable", message: "unreachable" }, b: { code: "dockerNotRunning", message: "Docker is down" } },
      );
      expect(out.map((l) => [l.id, l.runs])).toEqual([["a", "unknown"]]);
    });

    it("Docker down drops a lab an older status said runs", () => {
      expect(active(labs, new Map(), new Set(["a"]), { a: status(true) }, { a: { code: "dockerNotRunning", message: "Docker is down" } })).toEqual([]);
    });
  });

  describe("engineSummary: edges", () => {
    it("reads a prerelease version, none from a bare major, and names Podman", () => {
      expect(engineSummary(report({ docker: { installed: true, version: "Docker version 29.5.3-rc1, build x" }, dockerEngine: "docker-desktop" })).engine).toBe(
        "Docker Desktop 29.5.3",
      );
      expect(engineSummary(report({ docker: { installed: true, version: "Docker version 29" }, dockerEngine: "docker-desktop" })).engine).toBe(
        "Docker Desktop",
      );
      expect(engineSummary(report({ docker: { installed: true, version: "29.5.3" }, dockerEngine: "podman" })).engine).toBe("Podman 29.5.3");
    });

    it("counts an unprobed hypervisor (Hyper-V) as ready, names an unknown one by its id, and skips remote ones", () => {
      const hyperv = { provider: "hyperv", remote: false, available: true, hypervisor: null } as SystemReport["vmProviders"][number];
      const esxi = { provider: "vmware_esxi", remote: true, available: true, hypervisor: null } as SystemReport["vmProviders"][number];
      const odd = { provider: "weird", remote: false, available: true, hypervisor: true } as unknown as SystemReport["vmProviders"][number];
      expect(engineSummary(report({ vmProviders: [esxi, hyperv] })).hypervisor).toBe("Hyper-V");
      expect(engineSummary(report({ vmProviders: [odd] })).hypervisor).toBe("weird");
      expect(engineSummary(report({ vmProviders: [esxi] })).hypervisor).toBeNull();
    });
  });

  describe("navigation and shortcuts: edges", () => {
    it("the Labs breadcrumb falls back to the screen when the lab title is empty", () => {
      expect(breadcrumbs("labs", "", title)).toEqual(["LABS"]);
      expect(breadcrumbs("labs", null, title)).toEqual(["LABS"]);
    });

    it("Settings is a screen but not a sidebar tab; a coming-soon tab still is one", () => {
      expect(isNavTab("settings")).toBe(false);
      expect(isNavTab("events")).toBe(true);
      expect(isNavTab("")).toBe(false);
    });

    it("Alt with / or K is nothing, Cmd+, counts as Settings off a Mac, Ctrl+, on a Mac does not", () => {
      expect(shortcutFor(key("/", { altKey: true }), false, false)).toBeNull();
      expect(shortcutFor(key("k", { altKey: true }), false, false)).toBeNull();
      expect(shortcutFor(key(",", { metaKey: true }), false, false)).toBe("settings");
      expect(shortcutFor(key(",", { ctrlKey: true }), true, false)).toBeNull();
      // On a Mac the palette is Cmd+K only (Ctrl+K is the text fields' "delete to end of line").
      expect(shortcutFor(key("K", { ctrlKey: true, altKey: true }), true, true)).toBeNull();
      expect(shortcutFor(key("K", { metaKey: true, altKey: true }), true, true)).toBe("palette");
      expect(shortcutFor(key("k", { metaKey: true }), false, false)).toBeNull();
    });
  });
});
