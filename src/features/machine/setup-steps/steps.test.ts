import { describe, expect, it, vi } from "vitest";
import type { SystemReport } from "@/lib/tauri";
import type { MachineSetupState } from "@/features/machine/setup-steps/use-machine-setup";
import type { MessageKey, Vars } from "@/lib/i18n";
import { hypervisorStatus, linuxDockerReport, withNeeds } from "@/test/fixtures";

// steps.ts pulls icons and the setup hook's module only for types; no Tauri runtime needed.
vi.mock("@/lib/tauri", () => ({}));

const { canContinue, chosenEngine, chosenHypervisor, machineSteps, nextLabel, nextVariant, pathOf, pathSteps, stepMeta, wslState } =
  await import("@/features/machine/setup-steps/steps");

// Each hypervisor's `needs` as the core lists them for this report's Vagrant and plugins, and the
// setup's options as the core works them out.
const report = (over: Partial<SystemReport> = {}) =>
  withNeeds({
    ...linuxDockerReport(),
    vagrant: { installed: false },
    // Linux with nothing installed: VirtualBox and libvirt offered, neither set up.
    vmProviders: [
      { provider: "virtualbox", remote: false, hypervisor: false, available: false },
      { provider: "libvirt", remote: false, hypervisor: false, available: false },
    ],
    ...over,
  } as unknown as SystemReport);
const setup = (over: Partial<{ engine: string | null; hypervisor: string | null }> = {}) =>
  ({ engine: null, hypervisor: null, installs: { wslTurnedOn: false }, ...over }) as unknown as MachineSetupState;
/** A Linux machine with Vagrant in and no hypervisor listed, for the edges. */
const bareReport = (over: Partial<SystemReport> = {}) => report({ vagrant: { installed: true, version: null }, vmProviders: [], ...over });
type Hv = SystemReport["vmProviders"][number];
const hv = (p: Partial<Hv>): Hv => hypervisorStatus({ available: false, hypervisor: false, pluginInstalled: false, ...p });
// Labels as their keys, with the variables appended, so a test reads what was asked for.
const t = (key: MessageKey, vars?: Vars) => (vars ? `${key}:${JSON.stringify(vars)}` : key);
const ALL = machineSteps(bareReport({ os: "windows" }));

describe("machine setup steps", () => {
  it("a machine with no hypervisor can pass the VM steps, labelled as a skip", () => {
    // Regression: Continue stayed disabled on "Virtual machines" though the step calls a
    // hypervisor optional; the only way out was to abandon setup.
    expect(canContinue("vm", report(), setup())).toBe(true);
    expect(canContinue("vagrant", report(), setup())).toBe(true);
    expect(nextLabel("vm", report())).toBe("Skip for now");
    expect(nextLabel("vagrant", report())).toBe("Skip for now");
  });

  it("a failed test is passed by with a skip that names it, not a Continue", () => {
    const facts = (dockerTest: "fail" | "ok", vmTest: "fail" | "ok") => ({ installs: { wslTurnedOn: false }, dockerTest, vmTest });
    const r = report({
      vmProviders: [{ provider: "libvirt", remote: false, hypervisor: true, available: true, plugin: "vagrant-libvirt", pluginInstalled: true }],
    } as Partial<SystemReport>);
    expect(nextLabel("docker-test", r, undefined, facts("fail", "ok"))).toBe("Skip the container test");
    expect(nextLabel("vm-test", r, undefined, facts("ok", "fail"))).toBe("Skip the VM test");
    expect(nextLabel("vm-test", r, undefined, facts("ok", "ok"))).toBe("Continue");
  });

  it("with a hypervisor set up, Vagrant is still required", () => {
    const r = report({
      vmProviders: [{ provider: "libvirt", remote: false, hypervisor: true, available: false, plugin: "vagrant-libvirt", pluginInstalled: false }],
    } as Partial<SystemReport>);
    expect(nextLabel("vm", r)).toBe("Continue");
    expect(canContinue("vagrant", r, setup())).toBe(false);
  });

  it("a working engine without a tile (Podman) passes the engine step unless another was picked", () => {
    const podman = report({ dockerEngine: "podman" });
    expect(canContinue("engine", podman, setup())).toBe(true);
    expect(canContinue("engine", podman, setup({ engine: "docker-engine" }))).toBe(false);
    expect(canContinue("engine", report({ dockerRunning: false }), setup())).toBe(false);
  });

  it("the Windows engine step doesn't claim WSL 2 was enabled (the Machine page's Fix opens it directly)", () => {
    const windows = stepMeta("docker", report({ os: "windows" })).description;
    expect(windows).toContain("WSL 2");
    expect(windows).not.toMatch(/you enabled/i);
    expect(stepMeta("docker", report()).description).not.toContain("WSL");
  });

  it("the WSL step needs no confirmation when the check found it on, and can always be passed", () => {
    const win = (state: string | null) =>
      report({ os: "windows", dockerRunning: false, wsl: state ? { state, reopensAfterRestart: true } : null } as Partial<SystemReport>);
    expect(nextLabel("virtualization", win("ready"))).toBe("Continue");
    expect(nextLabel("virtualization", win("needsReboot"))).toBe("I’ll restart later");
    expect(nextLabel("virtualization", win("missing"))).toBe("Skip for now");
    expect(nextLabel("virtualization", win("unknown"))).toBe("I’ve done this");
    expect(nextLabel("virtualization", win(null))).toBe("I’ve done this");
    for (const s of ["ready", "needsReboot", "missing", "unknown", null]) expect(canContinue("virtualization", win(s), setup())).toBe(true);
    // Turned on here: a restart is due, unless the check already finds it on.
    const turnedOn = { installs: { wslTurnedOn: true } };
    expect(nextLabel("virtualization", win("missing"), undefined, turnedOn)).toBe("I’ll restart later");
    expect(wslState(win("unknown"), turnedOn)).toBe("needsReboot");
    expect(wslState(win("ready"), turnedOn)).toBe("ready");
    expect(wslState(null)).toBe("unknown");
  });

  it("keeps the jewel off a forward button that only moves past the step (one jewel per view)", () => {
    // No hypervisor: Skip for now is a way past, not the recommended action.
    for (const step of ["vm", "vagrant", "vm-test"] as const) expect(nextVariant(step, report(), setup()), step).toBe("secondary");
    // WSL: I've done this, I'll restart later and a skip beside Turn on WSL 2, the step's jewel.
    // Docker not running yet: a running engine would count WSL 2 as on (#224).
    const win = (state: string) => report({ os: "windows", dockerRunning: false, wsl: { state, reopensAfterRestart: true } } as Partial<SystemReport>);
    for (const state of ["unknown", "needsReboot", "missing"]) expect(nextVariant("virtualization", win(state), setup()), state).toBe("secondary");
    expect(nextVariant("virtualization", win("ready"), setup())).toBe("primary");
    // Continue while the step's own Install is still the thing to do: not the jewel either.
    const hypervisor = report({
      vmProviders: [{ provider: "libvirt", remote: false, hypervisor: true, available: false, plugin: "vagrant-libvirt", pluginInstalled: false }],
    } as Partial<SystemReport>);
    expect(nextVariant("vagrant", hypervisor, setup())).toBe("secondary");
    expect(nextVariant("engine", report({ dockerRunning: false }), setup())).toBe("secondary");
    // Set up: Continue is the next action.
    expect(nextVariant("engine", report(), setup())).toBe("primary");
    expect(nextVariant("vm", hypervisor, setup())).toBe("primary");
    // A hypervisor installed but not the one chosen ready: Continue passes, Install Vagrant is the jewel.
    const notReady = report({
      vmProviders: [
        { provider: "virtualbox", remote: false, hypervisor: true, available: false, plugin: null, pluginInstalled: true },
        { provider: "libvirt", remote: false, hypervisor: false, available: false, plugin: "vagrant-libvirt", pluginInstalled: false },
      ],
    } as Partial<SystemReport>);
    expect(canContinue("vagrant", notReady, setup({ hypervisor: "libvirt" }))).toBe(true);
    expect(nextVariant("vagrant", notReady, setup({ hypervisor: "libvirt" }))).toBe("secondary");
  });
});

describe("machine steps: per OS", () => {
  it("adds the virtualization step on Windows only, right after the package manager", () => {
    expect(machineSteps(bareReport({ os: "windows" }))[1]).toBe("virtualization");
    for (const r of [null, bareReport({ os: "macos" }), bareReport({ os: "linux" })]) expect(machineSteps(r)).not.toContain("virtualization");
  });

  it("adds Hyper-V's own step after the hypervisor's choice where Windows offers Hyper-V, and nowhere else", () => {
    const hyperv = hypervisorStatus({ provider: "hyperv", hypervisor: false, available: false });
    expect(pathSteps("vm", bareReport({ os: "windows", vmProviders: [hyperv] }))).toEqual(["pkgmgr", "vm", "hyperv", "vagrant", "vm-test"]);
    // Windows Home (no Hyper-V offered), and every other OS: no Hyper-V step.
    for (const r of [null, bareReport({ os: "windows" }), bareReport({ os: "linux" }), bareReport({ os: "macos" })])
      expect(machineSteps(r)).not.toContain("hyperv");
  });

  it("gives each lab type its own path, the package manager first in every one", () => {
    expect(pathSteps("docker", bareReport({ os: "linux" }))).toEqual(["pkgmgr", "docker", "engine", "docker-test", "attack"]);
    expect(pathSteps("docker", bareReport({ os: "windows" }))).toEqual(["pkgmgr", "virtualization", "docker", "engine", "docker-test", "attack"]);
    expect(pathSteps("vm", bareReport({ os: "windows" }))).toEqual(["pkgmgr", "vm", "vagrant", "vm-test"]);
    // No path shows another's steps: a learner after VM labs never meets Docker.
    for (const step of pathSteps("docker", null)) if (step !== "pkgmgr") expect(pathSteps("vm", null)).not.toContain(step);
    // Every path once, the shared step once: what the onboarding walks.
    expect(machineSteps(bareReport({ os: "linux" }))).toEqual(["pkgmgr", "docker", "engine", "docker-test", "attack", "vm", "vagrant", "vm-test"]);
  });

  it("knows which path a step opens, shared steps with the first", () => {
    expect(pathOf("docker-test")).toBe("docker");
    expect(pathOf("engine")).toBe("docker");
    expect(pathOf("virtualization")).toBe("docker");
    expect(pathOf("pkgmgr")).toBe("docker");
    expect(pathOf("vagrant")).toBe("vm");
    expect(pathOf("nope")).toBeNull();
  });

  it("nothing can continue before the machine report is in", () => {
    for (const step of ALL) expect(canContinue(step, null, setup()), step).toBe(false);
  });

  it("the package manager step waits for it; the test and attack steps never block", () => {
    expect(canContinue("pkgmgr", bareReport({ pkgManager: { name: "brew", installed: false, version: null } }), setup())).toBe(false);
    const bare = bareReport({ docker: { installed: false, version: null }, dockerRunning: false, vagrant: { installed: false, version: null } });
    for (const step of ["attack", "docker-test", "vm-test", "virtualization", "vm"] as const) expect(canContinue(step, bare, setup()), step).toBe(true);
  });

  it("the engine step needs the engine in use to be the one picked; its choice never waits", () => {
    expect(canContinue("engine", bareReport(), setup({ engine: "colima" }))).toBe(false);
    expect(canContinue("engine", bareReport(), setup({ engine: "docker-engine" }))).toBe(true);
    expect(canContinue("engine", bareReport({ dockerRunning: false }), setup())).toBe(false);
    expect(canContinue("docker", bareReport({ dockerRunning: false }), setup())).toBe(true);
  });

  it("the Vagrant step needs the plugin of the chosen hypervisor, and nothing without a hypervisor", () => {
    const vmware = hv({ provider: "vmware_desktop", hypervisor: true, plugin: "vagrant-vmware-desktop" });
    expect(canContinue("vagrant", bareReport({ vmProviders: [vmware] }), setup())).toBe(false);
    expect(canContinue("vagrant", bareReport({ vmProviders: [{ ...vmware, pluginInstalled: true }] }), setup())).toBe(true);
    expect(
      canContinue("vagrant", bareReport({ vagrant: { installed: false, version: null }, vmProviders: [{ ...vmware, pluginInstalled: true }] }), setup()),
    ).toBe(false);
    expect(canContinue("vagrant", bareReport({ vagrant: { installed: false, version: null }, vmProviders: [hv({})] }), setup())).toBe(true);
  });
});

describe("step words and picks", () => {
  it("the Windows virtualization step says Done; VM steps say Skip without a hypervisor and Continue with one", () => {
    expect(nextLabel("virtualization", bareReport({ os: "windows", dockerRunning: false }), t)).toBe("machine.steps.next.done");
    // Docker running proves WSL 2 works (#224): nothing to confirm (the core's plan has nothing left for it).
    expect(nextLabel("virtualization", bareReport({ os: "windows", dockerRunning: true }), t)).toBe("machine.steps.next.continue");
    for (const step of ["vm", "vagrant", "vm-test"] as const)
      expect(nextLabel(step, bareReport({ vmProviders: [hv({})] }), t), step).toBe("machine.steps.next.skip");
    const ready = bareReport({ vmProviders: [hv({ hypervisor: true })] });
    for (const step of ["vm", "vagrant", "vm-test"] as const) expect(nextLabel(step, ready, t), step).toBe("machine.steps.next.continue");
    expect(nextLabel("docker", bareReport({ vmProviders: [hv({})] }), t)).toBe("machine.steps.next.continue");
  });

  it("names the package manager, adds the macOS heads-up only there, and the Windows engine text only there", () => {
    expect(stepMeta("pkgmgr", bareReport({ pkgManager: { name: "brew", installed: false, version: null } }), t).description).toContain('"brew"');
    expect(stepMeta("pkgmgr", null, t).description).toContain("machine.steps.aPackageManager");
    // The attack step's Terminal note is its own small print, in its body, not stepMeta's.
    expect(stepMeta("attack", bareReport({ os: "macos" }), t).description).toBe("machine.steps.attack.description");
    expect(stepMeta("attack", bareReport({ os: "macos" }), t).note).toBeUndefined();
    expect(stepMeta("docker", bareReport({ os: "windows" }), t).description).toBe("machine.steps.docker.descriptionWindows");
    expect(stepMeta("vm-test", bareReport({ os: "macos" }), t).note).toBe("machine.steps.macLocalNetwork");
  });

  it("the engine is the pick, else the one in use, else the OS's recommended one; a pick this OS lacks falls to its first engine", () => {
    expect(chosenEngine(bareReport({ os: "windows", dockerEngine: null }), setup()).id).toBe("docker-desktop");
    expect(chosenEngine(bareReport({ os: "linux", dockerEngine: null }), setup()).id).toBe("docker-engine");
    expect(chosenEngine(bareReport({ os: "macos", dockerEngine: "colima" }), setup()).id).toBe("colima");
    expect(chosenEngine(bareReport({ os: "linux", dockerEngine: "colima" }), setup({ engine: "orbstack" })).id).toBe("docker-desktop");
  });

  it("the hypervisor is an installed one that can run, else an installed one, else an installable one, else none", () => {
    const stuck = hv({ provider: "libvirt", hypervisor: true, available: false, reason: { code: "noKvm" }, plugin: "vagrant-libvirt", pluginInstalled: true });
    const works = hv({ provider: "qemu", hypervisor: true, available: true });
    expect(chosenHypervisor(bareReport({ vmProviders: [stuck, works] }), setup())?.provider).toBe("qemu");
    expect(chosenHypervisor(bareReport({ vmProviders: [stuck] }), setup())?.provider).toBe("libvirt");
    expect(chosenHypervisor(bareReport({ vmProviders: [hv({ provider: "vmware_desktop" }), hv({ provider: "virtualbox" })] }), setup())?.provider).toBe(
      "virtualbox",
    );
    expect(chosenHypervisor(bareReport({ vmProviders: [] }), setup())).toBeUndefined();
    expect(chosenHypervisor(bareReport({ vmProviders: [stuck, works] }), setup({ hypervisor: "libvirt" }))?.provider).toBe("libvirt");
  });
});
