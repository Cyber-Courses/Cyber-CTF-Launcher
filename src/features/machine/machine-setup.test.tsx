// @vitest-environment jsdom
import { render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";
import { MachineSetup } from "@/features/machine/machine-setup";
import { machineSteps } from "@/features/machine/setup-steps";
import { Onboarding } from "@/features/onboarding/onboarding";
import type { ProviderStatus, SystemReport } from "@/lib/tauri";
import { getLastTest, getVmProvider, setLastTest, setVmProvider } from "@/lib/settings";
import { freshDebian, freshReport, hypervisorStatus as hv, hypervisors, readyReport, stoppedDockerReport, withNeeds } from "@/test/fixtures";
import { must } from "@/components/test-support";
import { installTauri } from "@/test/tauri";
import { button, clickEverything, flush } from "@/test/ui";
import { installDockerDesktop } from "@/features/machine/machine-test-kit";
import { agreeToInstall } from "@/test/install-consent";
import { radioWith } from "@/features/machine/machine-test-kit";

/** Picks `name` on "Add a provider"'s first step and goes on to its own. */
async function addPick(user: ReturnType<typeof userEvent.setup>, name: string) {
  await user.click(radioWith(name));
  await user.click(button(/^continue$/i));
  await flush();
}

/** A Debian machine with Vagrant and VirtualBox's package missing: "Add a provider" open, the
 *  VirtualBox install started from it (and held running by the test's `install_dependency`). */
async function installingVirtualbox(user: ReturnType<typeof userEvent.setup>) {
  const vbox = hv({ provider: "virtualbox", hypervisor: false, available: false });
  const report = withNeeds({ ...freshDebian(), vagrant: { installed: true, version: "2.4.9" }, vmProviders: [vbox] });
  const { rerender } = render(<MachineSetup report={report} onRefresh={vi.fn()} onClose={vi.fn()} startAt={{ step: "add", nonce: 1 }} />);
  await flush();
  await addPick(user, "VirtualBox");
  await user.click(button(/install virtualbox/i));
  await agreeToInstall(user);
  await flush();
  return { vbox, report, rerender };
}

const enabled = () => screen.queryAllByRole("button").filter((b) => !b.hasAttribute("disabled"));
const text = (b: HTMLElement = document.body) => b.textContent.trim();
/** The path chooser's button on the row named `path` (Set up, or Review once the path is done). */
const pathButton = (path: string) => must(screen.getByText(path).closest("div.flex")?.querySelector("button"), `the ${path} path's button`);

/** Presses the forward button (Get started, Continue, Skip this step) until there is none; the
 *  names of the steps' forward buttons, in order. */
async function walk(user: ReturnType<typeof userEvent.setup>, max = 14) {
  const pressed: string[] = [];
  for (let n = 0; n < max; n++) {
    const forward = enabled().find((b) => /^(get started|continue|next)/i.test(text(b)));
    if (!forward) break;
    pressed.push(text(forward));
    await user.click(forward);
    await flush();
  }
  return pressed;
}

const MACHINES: [string, SystemReport][] = [
  ["a ready Mac", readyReport()],
  ["a fresh Mac", freshReport("macos")],
  ["a fresh Windows PC", freshReport("windows")],
  ["a fresh Linux box", freshReport("linux")],
  ["a Linux box whose Docker is stopped", stoppedDockerReport()],
];

describe("MachineSetup window", () => {
  it("waits for the machine check", () => {
    installTauri();
    render(<MachineSetup report={null} onRefresh={vi.fn()} onClose={vi.fn()} />);
    expect(screen.queryByRole("heading")).toBeNull();
  });

  it("walks a ready machine's container path from where it stands to the end, and closes", async () => {
    installTauri();
    const user = userEvent.setup();
    const onClose = vi.fn();
    render(<MachineSetup report={readyReport()} onRefresh={vi.fn()} onClose={onClose} />);
    await flush();
    // The choice of path first: each lab type, where this machine stands on it.
    expect(screen.getByText("What do you want to run?")).toBeTruthy();
    await user.click(pathButton("Container labs"));
    await flush();
    // Package manager and engine are in: the path opens at the test, which runs on its own.
    expect(text()).toContain("Step 4 of 6");
    expect(text()).toContain("Container test");
    const pressed = await walk(user);
    expect(pressed).toEqual(["Continue", "Continue"]);
    expect(text()).toContain("You’re set up");
    await user.click(screen.getByRole("button", { name: /done|start/i }));
    expect(onClose).toHaveBeenCalled();
    // And back again.
    await user.click(screen.getByRole("button", { name: /back/i }));
    await flush();
  });

  it("a reopened setup on a machine with Docker installed and tested starts past the Docker steps", async () => {
    installTauri();
    setLastTest("docker", "ok");
    const user = userEvent.setup();
    render(<MachineSetup report={readyReport()} onRefresh={vi.fn()} onClose={vi.fn()} />);
    await flush();
    // Nothing left on that path: its row says so, and Review goes straight to the summary.
    expect(pathButton("Container labs").textContent).toMatch(/review/i);
    await user.click(pathButton("Container labs"));
    await flush();
    expect(text()).toContain("You’re set up");
    expect(text()).toContain("Tested and ready to run.");
    expect(text()).not.toContain("Container engine");
    // Only the container path's outcome: VM labs were not this walk.
    expect(text()).not.toContain("VM labs");
    // Back still reaches the steps, done as they are.
    await user.click(screen.getByRole("button", { name: /back/i }));
    await flush();
    expect(text()).toContain("Step 5 of 6");
    expect(text()).toContain("Attack box");
  });

  it("each path lists only its own steps", async () => {
    installTauri();
    const user = userEvent.setup();
    const report = freshReport("linux");
    const { rerender } = render(<MachineSetup report={report} onRefresh={vi.fn()} onClose={vi.fn()} />);
    await flush();
    // The container path on a fresh box: the package manager, the engine's choice and its setup,
    // its test, the attack box.
    await user.click(pathButton("Container labs"));
    await flush();
    expect(text()).toContain("Step 1 of 6");
    expect(text()).not.toContain("Virtual machines");
    expect(text()).not.toContain("Cloud labs");
    // Its own steps, opened directly.
    rerender(<MachineSetup report={report} onRefresh={vi.fn()} onClose={vi.fn()} startAt={{ step: "vm", nonce: 1 }} />);
    expect(text()).toContain("Step 2 of 5");
    expect(text()).toContain("Virtual machines");
    expect(text()).not.toContain("Container engine");
  });

  it("offers this machine's providers only: container labs and VM labs, nothing about the cloud", async () => {
    installTauri();
    render(<MachineSetup report={freshReport("macos")} onRefresh={vi.fn()} onClose={vi.fn()} />);
    await flush();
    expect(text()).toContain("Container labs");
    expect(text()).toContain("Containers on this machine, with the attack box next to them.");
    expect(text()).toContain("VM labs");
    expect(text()).not.toMatch(/cloud/i);
    expect(screen.getAllByRole("button", { name: /^set up$/i })).toHaveLength(2);
  });

  it("Add a provider lists what this Mac can run but doesn't have, and installs one with its log", async () => {
    const calls = installTauri();
    const user = userEvent.setup();
    // An Intel Mac, as the backend lists its hypervisors: VirtualBox and VMware, not UTM.
    const mac = freshReport("macos");
    const intelMac = { ...mac, vmProviders: mac.vmProviders.filter((p) => p.provider !== "utm") };
    render(<MachineSetup report={intelMac} onRefresh={vi.fn()} onClose={vi.fn()} startAt={{ step: "add", nonce: 1 }} />);
    await flush();
    expect(text()).toContain("Add a provider");
    // Not the lab-type guide.
    expect(text()).not.toContain("What do you want to run?");
    // This Mac's engines, none found; its hypervisors, none installed.
    expect(text()).toMatch(/Container engines.*Docker Desktop.*OrbStack.*Colima.*Hypervisors.*VirtualBox.*VMware Fusion/);
    expect(text()).not.toContain("UTM");
    // The first step only picks: nothing installs or links out before a provider is chosen.
    expect(screen.queryByRole("button", { name: /install|get /i })).toBeNull();
    expect(button(/^continue$/i).hasAttribute("disabled")).toBe(true);
    // The recommended engine installs from its own step; the others link out.
    await addPick(user, "Docker Desktop");
    expect(text()).not.toContain("OrbStack");
    await installDockerDesktop(user, calls);
    expect(text()).toContain("Installed");
    await user.click(button(/^\s*back$/i));
    await addPick(user, "OrbStack");
    expect(button(/get orbstack/i)).toBeTruthy();
    await user.click(button(/^\s*back$/i));
    await addPick(user, "VirtualBox");
    await user.click(button(/install virtualbox/i));
    await agreeToInstall(user);
    await flush();
    expect(calls.filter((c) => c.cmd === "install_dependency").at(-1)?.args).toMatchObject({ dependency: "virtualbox" });
  });

  it("Add a provider says so when everything this machine can run is installed", async () => {
    installTauri();
    const onClose = vi.fn();
    const user = userEvent.setup();
    const report = {
      ...readyReport(),
      dockerEngines: ["docker-desktop", "orbstack", "colima"].map((e) => ({ engine: e, context: e, running: true, current: e === "docker-desktop" })),
    };
    report.vmProviders = report.vmProviders.map((p) => (p.remote ? p : { ...p, hypervisor: true }));
    render(<MachineSetup report={report as SystemReport} onRefresh={vi.fn()} onClose={onClose} startAt={{ step: "add", nonce: 1 }} />);
    await flush();
    expect(text()).toContain("Everything macOS can run is installed.");
    expect(screen.queryByRole("button", { name: /install|get /i })).toBeNull();
    await user.click(button(/^done$/i));
    expect(onClose).toHaveBeenCalledOnce();
  });

  it("an engine installed from the picker goes on to its own test step, then Use by default", async () => {
    const calls = installTauri();
    const user = userEvent.setup();
    const onRefresh = vi.fn();
    const before = { ...readyReport(), dockerEngines: [{ engine: "docker-desktop", context: "desktop-linux", running: true, current: true }] } as SystemReport;
    const { rerender } = render(<MachineSetup report={before} onRefresh={onRefresh} onClose={vi.fn()} startAt={{ step: "add", nonce: 1 }} />);
    await flush();
    expect(text()).toMatch(/OrbStack.*Colima/);
    expect(text()).not.toContain("Docker Desktop");
    await addPick(user, "OrbStack");
    // The machine check finds OrbStack (the player installed it from its site and re-checked).
    const after = {
      ...before,
      dockerEngines: [...before.dockerEngines, { engine: "orbstack" as const, context: "orbstack", running: true, current: false }],
    };
    rerender(<MachineSetup report={after} onRefresh={onRefresh} onClose={vi.fn()} startAt={{ step: "add", nonce: 1 }} />);
    await flush();
    expect(text()).toContain("Installed. Continue to test it.");
    expect(screen.queryByRole("button", { name: /^test$/i })).toBeNull();
    // The test is a step of its own, run as it opens.
    await user.click(button(/^continue$/i));
    await flush();
    expect(calls.find((c) => c.cmd === "machine_selftest")?.args).toMatchObject({ kind: "docker", context: "orbstack" });
    expect(getLastTest("docker", "orbstack")?.result).toBe("ok");
    // Not the current engine: the container labs' own record is untouched.
    expect(getLastTest("docker")).toBeNull();
    await user.click(button(/use by default/i));
    await flush();
    expect(calls.find((c) => c.cmd === "docker_use_engine")?.args).toEqual({ engine: "orbstack" });
    expect(onRefresh).toHaveBeenCalled();
  });

  it("a hypervisor installed from the picker asks for Vagrant and its plugin on their own step, then its test step, and becomes the default", async () => {
    const calls = installTauri();
    const user = userEvent.setup();
    const libvirt = hv({ provider: "libvirt", hypervisor: false, available: false, plugin: "vagrant-libvirt", pluginInstalled: false });
    const before = withNeeds({ ...freshDebian(), vmProviders: [libvirt] });
    const { rerender } = render(<MachineSetup report={before} onRefresh={vi.fn()} onClose={vi.fn()} startAt={{ step: "add", nonce: 1 }} />);
    await flush();
    await addPick(user, "libvirt");
    await user.click(button(/install libvirt/i));
    await agreeToInstall(user);
    await flush();
    expect(calls.find((c) => c.cmd === "install_dependency")?.args).toMatchObject({ dependency: "libvirt" });
    // Installed: on to the next step, Vagrant and the plugin, with nothing to test yet. The
    // hypervisor's install log stays on its own step.
    const installed = withNeeds({ ...before, vmProviders: [{ ...libvirt, hypervisor: true }] });
    rerender(<MachineSetup report={installed} onRefresh={vi.fn()} onClose={vi.fn()} startAt={{ step: "add", nonce: 1 }} />);
    await flush();
    expect(screen.queryByRole("button", { name: /install vagrant/i })).toBeNull();
    await user.click(button(/^continue$/i));
    await flush();
    expect(button(/install vagrant/i)).toBeTruthy();
    expect(button(/^continue$/i)).toHaveProperty("disabled", true);
    // Vagrant and the plugin in: the test, on that hypervisor, then the Settings choice.
    const ready = withNeeds({
      ...installed,
      vagrant: { installed: true, version: "2.4.3" },
      vmProviders: [{ ...libvirt, hypervisor: true, available: true, pluginInstalled: true }],
    });
    rerender(<MachineSetup report={ready} onRefresh={vi.fn()} onClose={vi.fn()} startAt={{ step: "add", nonce: 1 }} />);
    await flush();
    await user.click(button(/^continue$/i));
    await flush();
    expect(calls.find((c) => c.cmd === "machine_selftest")?.args).toMatchObject({ kind: "vm", provider: "libvirt" });
    await user.click(button(/use by default/i));
    expect(getVmProvider()).toBe("libvirt");
  });

  it("a hypervisor whose install is still running can't go on to its test, even once the check sees it", async () => {
    // The install never ends here: its package is in, its setup still asks for the password.
    installTauri({ install_dependency: () => new Promise(() => {}) });
    const { vbox, report: before, rerender } = await installingVirtualbox(userEvent.setup());
    const seen = withNeeds({ ...before, vmProviders: [{ ...vbox, hypervisor: true, available: true }] });
    rerender(<MachineSetup report={seen} onRefresh={vi.fn()} onClose={vi.fn()} startAt={{ step: "add", nonce: 1 }} />);
    await flush();
    expect(button(/^continue$/i)).toHaveProperty("disabled", true);
  });

  it('keeps an install running in "Add a provider" when a Fix swaps the window to the guided steps', async () => {
    // Regression (#129): each view had its own setup flow, so a Fix arriving mid-install dropped
    // its log, its "Installing…" and the hold on the steps, and a second install could start.
    const calls = installTauri({ install_dependency: () => new Promise(() => {}) });
    const { report, rerender } = await installingVirtualbox(userEvent.setup());
    rerender(<MachineSetup report={report} onRefresh={vi.fn()} onClose={vi.fn()} startAt={{ step: "vagrant", nonce: 2 }} />);
    await flush();
    expect(button(/back$/i)).toHaveProperty("disabled", true);
    expect(calls.filter((c) => c.cmd === "install_dependency")).toHaveLength(1);
  });

  it('prefetches the container test\'s image on the engine "Add a provider" adds, not the current one', async () => {
    // Regression (#129): the window's prefetch pulled on the current engine, then the test pulled
    // again on the one added.
    const calls = installTauri();
    const user = userEvent.setup();
    const before = { ...readyReport(), dockerEngines: [{ engine: "docker-desktop", context: "desktop-linux", running: true, current: true }] } as SystemReport;
    const { rerender } = render(<MachineSetup report={before} onRefresh={vi.fn()} onClose={vi.fn()} startAt={{ step: "add", nonce: 1 }} />);
    await flush();
    await addPick(user, "OrbStack");
    const prefetched = () => calls.filter((c) => c.cmd === "machine_selftest_prefetch").map((c) => c.args);
    expect(prefetched()).toEqual([]);
    const after = { ...before, dockerEngines: [...before.dockerEngines, { engine: "orbstack" as const, context: "orbstack", running: true, current: false }] };
    rerender(<MachineSetup report={after} onRefresh={vi.fn()} onClose={vi.fn()} startAt={{ step: "add", nonce: 1 }} />);
    await flush();
    expect(prefetched()).toEqual([{ kind: "docker", provider: null, context: "orbstack" }]);
  });

  for (const [name, report] of MACHINES) {
    it(`shows what ${name} needs at each step`, async () => {
      const calls = installTauri({ system_check: () => report });
      const user = userEvent.setup();
      const onRefresh = vi.fn();
      for (const [n, step] of machineSteps(report).entries()) {
        const { unmount } = render(<MachineSetup report={report} onRefresh={onRefresh} onClose={vi.fn()} startAt={{ step, nonce: n + 1 }} />);
        await flush();
        await clickEverything(user, { skip: /^(back|continue|done)$/i, max: 10 });
        unmount();
      }
      expect(calls.length).toBeGreaterThan(0);
    });
  }

  it("opens at a requested step, on its path", async () => {
    installTauri();
    render(<MachineSetup report={readyReport()} onRefresh={vi.fn()} onClose={vi.fn()} startAt={{ step: "vagrant", nonce: 1 }} />);
    await flush();
    expect(text()).toContain("Step 3 of 5");
    expect(text()).toContain("Vagrant");
  });

  it("a row's Fix sets up that hypervisor, and its test runs on it, whatever else is ready", async () => {
    // Regression: the window opened at the Vagrant step for whichever hypervisor its own rule
    // picked (one already ready), the test ran on the default, the flow ended "ready", and the
    // Machine page said "Needs setup" again.
    const calls = installTauri();
    const user = userEvent.setup();
    setVmProvider("utm");
    const fusion = (over: Partial<ProviderStatus>) =>
      hv({ provider: "vmware_desktop", available: false, plugin: "vagrant-vmware-desktop", pluginInstalled: false, utility: "missing", ...over });
    const mac = (vmware: ProviderStatus): SystemReport =>
      withNeeds({ ...readyReport(), os: "macos", arch: "aarch64", ...hypervisors([hv({ provider: "utm", plugin: "vagrant_utm" }), vmware]) });
    const startAt = { step: "vagrant", provider: "vmware_desktop" as const, nonce: 1 };
    const { rerender } = render(<MachineSetup report={mac(fusion({}))} onRefresh={vi.fn()} onClose={vi.fn()} startAt={startAt} />);
    await flush();
    expect(text()).toContain("VMware Fusion add-on for Vagrant");
    expect(text()).toContain("Vagrant VMware Utility");
    expect(button(/^continue$/i).hasAttribute("disabled")).toBe(true);
    // Both installed and the service answering: on to the test, on VMware.
    rerender(
      <MachineSetup
        report={mac(fusion({ available: true, pluginInstalled: true, utility: "running" }))}
        onRefresh={vi.fn()}
        onClose={vi.fn()}
        startAt={startAt}
      />,
    );
    await flush();
    await user.click(button(/^continue$/i));
    await flush();
    expect(calls.find((c) => c.cmd === "machine_selftest")?.args).toMatchObject({ kind: "vm", provider: "vmware_desktop" });
    expect(getVmProvider()).toBe("utm");
  });

  it("the chooser counts the VM path for the hypervisor its steps show, not Settings' choice", async () => {
    // Regression: the chooser judged the steps "done" on Settings' choice (ready) while the
    // steps' bodies showed the core's pick (its plugin missing): the path read set up and opened
    // at its summary, where the Vagrant step would have asked for the plugin.
    installTauri();
    const user = userEvent.setup();
    setVmProvider("virtualbox");
    setLastTest("vm", "ok");
    const libvirt = hv({ provider: "libvirt", available: false, plugin: "vagrant-libvirt", pluginInstalled: false });
    const linux = withNeeds({ ...freshDebian(), vagrant: { installed: true, version: "2.4.3" }, ...hypervisors([libvirt, hv({ provider: "virtualbox" })]) });
    expect(linux.setup.hypervisor).toBe("libvirt");
    render(<MachineSetup report={linux} onRefresh={vi.fn()} onClose={vi.fn()} />);
    await flush();
    expect(text(pathButton("VM labs"))).toBe("Set up");
    await user.click(pathButton("VM labs"));
    await flush();
    expect(text()).toContain("libvirt add-on for Vagrant");
  });
});

describe("Onboarding", () => {
  it("walks from welcome to done on a ready machine", async () => {
    installTauri();
    const user = userEvent.setup();
    const onComplete = vi.fn();
    render(<Onboarding onComplete={onComplete} />);
    await flush();
    const pressed = await walk(user);
    expect(pressed[0]).toMatch(/get started/i);
    await clickEverything(user, { skip: /skip setup|back/i, max: 10 });
    await flush();
    expect(onComplete).toHaveBeenCalled();
  });

  it("signs in from the sign-in step and reports a failed sign-in", async () => {
    let fail = true;
    installTauri({
      auth_status: () => ({ loggedIn: false, name: null, email: null }),
      auth_login: () => {
        if (fail) {
          fail = false;
          throw new Error("timed out waiting for the browser");
        }
        return { loggedIn: true, name: "Player", email: "p@example.com" };
      },
      system_check: () => freshReport("linux"),
    });
    const user = userEvent.setup();
    render(<Onboarding onComplete={vi.fn()} />);
    await flush();
    await user.click(screen.getByRole("button", { name: /get started/i }));
    await flush();
    const signIn = () =>
      must(
        enabled().find((b) => /sign in|log in/i.test(text(b))),
        "the sign-in button",
      );
    await user.click(signIn());
    await flush();
    expect(screen.getAllByText(/timed out/).length).toBeGreaterThan(0);
    await user.click(signIn());
    await flush();
    expect(screen.getAllByText(/Player/).length).toBeGreaterThan(0);
    await walk(user);
  });

  it("can be skipped", async () => {
    installTauri();
    const user = userEvent.setup();
    const onComplete = vi.fn();
    render(<Onboarding onComplete={onComplete} />);
    await user.click(screen.getByRole("button", { name: /skip/i }));
    expect(onComplete).toHaveBeenCalled();
  });
});
