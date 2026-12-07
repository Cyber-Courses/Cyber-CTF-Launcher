// @vitest-environment jsdom
import { screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";
import { EMPTY_HOST } from "@/features/servers/host-setup";
import { argsOf, failsWith, go, renderSetup } from "@/features/servers/host-setup/setup-test-kit";
import { OVFTOOL_RECHECK_MS } from "@/features/servers/host-setup/ovftool-step";
import type { Arch, Os, OvftoolCheck, OvftoolPlaced, SystemReport } from "@/lib/tauri";
import { INSTALLS_OFF, readyReport } from "@/test/fixtures";
import { installTauri, type Call, type Handler } from "@/test/tauri";
import { button, flush } from "@/test/ui";

const FUSION = "https://support.broadcom.com/group/ecx/productdownloads?subfamily=VMware%20Fusion&freeDownloads=true";
const WORKSTATION = "https://support.broadcom.com/group/ecx/productdownloads?subfamily=VMware%20Workstation%20Pro&freeDownloads=true";
const STANDALONE = "https://developer.broadcom.com/tools/open-virtualization-format-ovf-tool/latest";
const PICKED = "/Users/player/Downloads/VMware OVF Tool";

/** This machine with Vagrant and its ESXi plugin, on `os`/`arch`. */
function esxiReport(os: Os, arch: Arch): SystemReport {
  const r = readyReport();
  return {
    ...r,
    os,
    arch,
    vmProviders: r.vmProviders.map((p) => (p.provider === "vmware_esxi" ? { ...p, pluginInstalled: true } : p)),
  };
}

/** The core's answer to the OVF Tool check: none found, but for `check`. */
const ovftoolFound = (check: Partial<OvftoolCheck>) => ({
  ovftool_check: (): OvftoolCheck => ({ tool: { installed: false, version: null }, location: null, ...check }),
});

/** The ESXi setup's OVF Tool step, after its other tools, on `report`. */
async function ovftoolStep(report: SystemReport, user = userEvent.setup()) {
  const handlers = await renderSetup({ ...EMPTY_HOST, provider: "vmware_esxi" }, report);
  await go(user, /^continue$/i);
  expect(screen.getByRole("heading", { level: 2 }).textContent).toBe("Tools on this machine");
  await go(user, /^continue$/i);
  expect(screen.getByRole("heading", { level: 2 }).textContent).toBe("VMware OVF Tool");
  return { user, handlers };
}

const opened = (calls: Call[]) => argsOf(calls, "plugin:opener|open_url").map((a) => a?.url);

/** The core's answer to the picked folder, and the folder the dialog gives (null: cancelled). */
function placing(answer: OvftoolPlaced | Handler, picked: string | null = PICKED) {
  return installTauri({
    "plugin:dialog|open": () => picked,
    ovftool_place: typeof answer === "function" ? answer : () => answer,
  });
}

describe("the OVF Tool step", () => {
  it("offers VMware Fusion and the standalone download on a Mac, each at Broadcom", async () => {
    const calls = installTauri();
    const { user } = await ovftoolStep(esxiReport("macos", "aarch64"));
    await go(user, /get vmware fusion \(includes ovf tool\)/i);
    await go(user, /get the standalone ovf tool/i);
    expect(opened(calls)).toEqual([FUSION, STANDALONE]);
    expect(screen.queryByRole("button", { name: /workstation/i })).toBeNull();
  });

  it("offers VMware Workstation on an x64 PC, Windows or Linux", async () => {
    for (const os of ["windows", "linux"] as const) {
      const calls = installTauri();
      const { user } = await ovftoolStep(esxiReport(os, "x86_64"));
      await go(user, /get vmware workstation \(includes ovf tool\)/i);
      expect(opened(calls)).toEqual([WORKSTATION]);
      expect(screen.queryByRole("button", { name: /fusion/i })).toBeNull();
      document.body.innerHTML = "";
    }
  });

  it("offers no hypervisor where VMware has none (Linux on Arm): the standalone tool still", async () => {
    installTauri();
    await ovftoolStep(esxiReport("linux", "aarch64"));
    expect(screen.queryByRole("button", { name: /includes ovf tool/i })).toBeNull();
    expect(button(/get the standalone ovf tool/i)).toBeTruthy();
    expect(button(/use a downloaded ovf tool/i)).toBeTruthy();
  });

  it("places the folder the player picks, says where, and checks the machine again", async () => {
    const path = "/Users/player/Library/Application Support/org.cyberctf.desktop/tools/ovftool/ovftool";
    const calls = placing({ outcome: "placed", path, needsRosetta: false });
    const { user, handlers } = await ovftoolStep(esxiReport("macos", "aarch64"));
    await go(user, /use a downloaded ovf tool/i);
    expect(argsOf(calls, "plugin:dialog|open")[0]).toMatchObject({ options: { directory: true, multiple: false } });
    expect(argsOf(calls, "ovftool_place")).toEqual([{ folder: PICKED }]);
    expect(screen.getByRole("status").textContent).toBe(`OVF Tool copied into Cyber CTF's tools folder: ${path}`);
    expect(handlers.onRefresh).toHaveBeenCalled();
  });

  it("says Rosetta is needed when the placed tool is built for Intel Macs only", async () => {
    placing({ outcome: "placed", path: "/x/ovftool", needsRosetta: true });
    const { user } = await ovftoolStep(esxiReport("macos", "aarch64"));
    await go(user, /use a downloaded ovf tool/i);
    expect(screen.getByRole("status").textContent).toContain("softwareupdate --install-rosetta");
  });

  it("says why a folder was refused, naming the team that signed it, and checks nothing again", async () => {
    placing({ outcome: "refused", reason: "notVmware", detail: "ABCDE12345" });
    const { user, handlers } = await ovftoolStep(esxiReport("macos", "aarch64"));
    await go(user, /use a downloaded ovf tool/i);
    expect(screen.getByRole("status").textContent).toBe("It's signed by team ABCDE12345, not by VMware (EG7KH642X6), so it wasn't used.");
    expect(handlers.onRefresh).not.toHaveBeenCalled();
  });

  it.each([
    ["noTool", null, /no ovftool program in that folder/],
    ["noLibraries", null, /not its lib folder/],
    ["tooLarge", null, /far more than the OVF Tool/],
    ["unsigned", "ovftool: code object is not signed at all", /isn't validly signed \(ovftool: code object is not signed at all\)/],
    ["notVmware", null, /isn't signed by VMware/],
  ] as const)("says the refusal %s", async (reason, detail, says) => {
    placing({ outcome: "refused", reason, detail });
    const { user } = await ovftoolStep(esxiReport("macos", "aarch64"));
    await go(user, /use a downloaded ovf tool/i);
    expect(screen.getByRole("status").textContent).toMatch(says);
  });

  it("says a failed placement, and asks nothing when the picker is cancelled", async () => {
    placing(failsWith("No space left on device"));
    const { user } = await ovftoolStep(esxiReport("macos", "aarch64"));
    await go(user, /use a downloaded ovf tool/i);
    expect(screen.getByRole("status").textContent).toBe("No space left on device");
    document.body.innerHTML = "";
    const calls = placing({ outcome: "placed", path: "/x", needsRosetta: false }, null);
    const next = await ovftoolStep(esxiReport("macos", "aarch64"));
    await go(next.user, /use a downloaded ovf tool/i);
    expect(argsOf(calls, "ovftool_place")).toEqual([]);
    expect(screen.queryByRole("status")).toBeNull();
  });

  it("can't place a tool when the computer's policy turns tool installs off", async () => {
    installTauri(INSTALLS_OFF);
    await ovftoolStep(esxiReport("macos", "aarch64"));
    await flush(30);
    expect(button(/use a downloaded ovf tool/i).hasAttribute("disabled")).toBe(true);
  });

  it("shows the version found and where, and no ways to get another", async () => {
    const path = "/Applications/VMware Fusion.app/Contents/Library/VMware OVF Tool/ovftool";
    installTauri(ovftoolFound({ tool: { installed: true, version: "VMware ovftool 5.0.0" }, location: { source: "fusion", path, needsRosetta: false } }));
    await ovftoolStep(esxiReport("macos", "aarch64"));
    expect(screen.getByText(`VMware ovftool 5.0.0 · VMware Fusion's copy: ${path}`)).toBeTruthy();
    expect(screen.queryByRole("button", { name: /ovf tool/i })).toBeNull();
  });

  it("says the copy found needs Rosetta when it can't run without it", async () => {
    const path = "/Users/p/Library/Application Support/org.cyberctf.desktop/tools/ovftool/ovftool";
    installTauri(ovftoolFound({ location: { source: "managed", path, needsRosetta: true } }));
    await ovftoolStep(esxiReport("macos", "aarch64"));
    expect(screen.getByText(new RegExp(`Found at ${path.replace(/\./g, "\\.")}, but it's built for Intel Macs`))).toBeTruthy();
  });

  it("asks the core for the OVF Tool for ESXi only, never for another server", async () => {
    const calls = installTauri();
    await renderSetup({ ...EMPTY_HOST, provider: "proxmox" }, esxiReport("macos", "aarch64"));
    await flush(30);
    expect(argsOf(calls, "ovftool_check")).toEqual([]);
    document.body.innerHTML = "";
    const esxi = installTauri();
    await ovftoolStep(esxiReport("macos", "aarch64"));
    expect(argsOf(esxi, "ovftool_check").length).toBeGreaterThan(0);
  });

  it("tells Linux how to run Workstation's .bundle installer", async () => {
    installTauri();
    await ovftoolStep(esxiReport("linux", "x86_64"));
    expect(screen.getByText("sudo sh VMware-Workstation-*.bundle")).toBeTruthy();
    document.body.innerHTML = "";
    installTauri();
    await ovftoolStep(esxiReport("windows", "x86_64"));
    expect(screen.queryByText(/\.bundle/)).toBeNull();
  });

  it("waits on Continue until the OVF Tool is found, then finds it on its own", async () => {
    vi.useFakeTimers({ shouldAdvanceTime: true });
    try {
      let installed = false;
      const calls = installTauri({
        ovftool_check: (): OvftoolCheck => ({ tool: { installed, version: installed ? "VMware ovftool 9.1.1" : null }, location: null }),
      });
      await ovftoolStep(esxiReport("linux", "x86_64"), userEvent.setup({ advanceTimers: vi.advanceTimersByTime.bind(vi) }));
      expect(button(/^continue$/i).hasAttribute("disabled")).toBe(true);
      expect(screen.getByText("Checking every few seconds…")).toBeTruthy();
      const before = argsOf(calls, "ovftool_check").length;
      installed = true;
      await vi.advanceTimersByTimeAsync(OVFTOOL_RECHECK_MS);
      await flush(10);
      expect(argsOf(calls, "ovftool_check").length).toBeGreaterThan(before);
      expect(screen.getByText("VMware ovftool 9.1.1")).toBeTruthy();
      expect(button(/^continue$/i).hasAttribute("disabled")).toBe(false);
      expect(screen.queryByRole("button", { name: /ovf tool/i })).toBeNull();
    } finally {
      vi.useRealTimers();
    }
  });

  it("looks again when the window comes back", async () => {
    let installed = false;
    installTauri({ ovftool_check: (): OvftoolCheck => ({ tool: { installed, version: installed ? "VMware ovftool 9.1.1" : null }, location: null }) });
    await ovftoolStep(esxiReport("windows", "x86_64"));
    installed = true;
    window.dispatchEvent(new Event("focus"));
    await flush(10);
    expect(button(/^continue$/i).hasAttribute("disabled")).toBe(false);
  });
});
