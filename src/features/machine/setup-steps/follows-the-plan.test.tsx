// @vitest-environment jsdom
import { cleanup, render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it } from "vitest";
import { providerLabel } from "@/features/machine/hypervisors";
import { ENGINE_STEPS, PlanStep, PlanSteps, installHyperv, radioWith, setupShape, turnOnWsl } from "@/features/machine/machine-test-kit";
import { offersHyperv, type MachineStep } from "@/features/machine/setup-steps/steps";
import type { SetupAction } from "@/lib/tauri";
import { SETUP_SHAPES } from "@/lib/tauri/generated/SetupShapes";
import { answersDialog, commands, dialogsAsked, installTauri } from "@/test/tauri";
import { button, flush } from "@/test/ui";
import { agreeToInstall } from "@/test/install-consent";

// The setup window renders the core's plan: each machine here is one the core built, with the
// setup options it worked out for it (Rust's `machine::setup::shapes`, written by `cargo test`), so
// what the window offers is held to the core's plan itself, not to a stand-in of it.

const text = () => document.body.textContent;

describe("the setup window follows the core's plan", () => {
  it("turns WSL 2 on on a bare Windows, then offers the restart the plan asks for", async () => {
    const calls = installTauri();
    const user = userEvent.setup();
    render(<PlanStep step="virtualization" report={setupShape("bareWindows")} />);
    await turnOnWsl(user);
    expect(calls.find((c) => c.cmd === "install_dependency")?.args).toMatchObject({ dependency: "wsl" });
    cleanup();
    render(<PlanStep step="virtualization" report={setupShape("windowsWslWaitsForRestart")} />);
    expect(text()).toContain("Restart your computer to finish the install.");
    expect(button(/restart computer/i)).toBeTruthy();
  });

  it("installs the engine the plan installs, starts the one it starts, switches to the one it switches to", async () => {
    const calls = installTauri();
    const user = userEvent.setup();
    render(<PlanSteps steps={ENGINE_STEPS} report={setupShape("bareDebian")} />);
    await user.click(button(/install docker engine/i));
    await agreeToInstall(user);
    await flush();
    expect(calls.find((c) => c.cmd === "install_dependency")?.args).toMatchObject({ dependency: "docker" });
    cleanup();
    render(<PlanSteps steps={ENGINE_STEPS} report={setupShape("windowsDockerStopped")} />);
    await user.click(button(/start docker desktop/i));
    await flush();
    expect(calls.find((c) => c.cmd === "docker_start_engine")?.args).toMatchObject({ engine: "docker-desktop" });
    cleanup();
    render(<PlanSteps steps={ENGINE_STEPS} report={setupShape("macTwoEngines")} />);
    await user.click(radioWith("Docker Desktop"));
    await user.click(button(/use docker desktop/i));
    await flush();
    expect(calls.find((c) => c.cmd === "docker_use_engine")?.args).toMatchObject({ engine: "docker-desktop" });
  });

  it("on a Linux without apt or dnf, asks the player to install each tool themselves instead of offering a failing install", async () => {
    installTauri();
    const user = userEvent.setup();
    // Arch: neither apt nor dnf (Fedora installs through dnf since 1.9.0).
    const arch = setupShape("bareArch");
    render(<PlanSteps steps={ENGINE_STEPS} report={arch} />);
    expect(text()).toContain("This distribution isn't supported by the guided setup yet: install Docker Engine yourself, then re-check.");
    expect(screen.queryByRole("button", { name: /install docker engine/i })).toBeNull();
    cleanup();
    render(<PlanStep step="vm" report={arch} />);
    await user.click(radioWith("VirtualBox"));
    expect(radioWith("VirtualBox").textContent).toContain("Install it yourself.");
    expect(text()).toContain("install VirtualBox yourself, then re-check.");
    expect(screen.queryByRole("button", { name: /install virtualbox/i })).toBeNull();
    expect(button(/get virtualbox/i)).toBeTruthy();
  });

  it("turns Hyper-V on, which the plan offers instead of a link, then asks for the restart that starts it", async () => {
    const calls = installTauri();
    const user = userEvent.setup();
    // Picked on the hypervisor's step, turned on in Hyper-V's own step.
    render(<PlanSteps steps={["vm", "hyperv"]} report={setupShape("bareWindows")} />);
    await user.click(radioWith("Hyper-V"));
    await installHyperv(user, calls);
    cleanup();
    render(<PlanSteps steps={["vm", "hyperv"]} report={setupShape("windowsHypervWaitsForRestart")} />);
    await user.click(radioWith("Hyper-V"));
    expect(text()).toContain("Hyper-V is turned on. Restart your computer to finish the install.");
    await user.click(button(/restart computer/i));
    await flush();
    // Asked in the system's own dialog first, as WSL 2's restart is.
    expect(dialogsAsked(calls)[0]?.message).toContain("open apps close without saving");
    expect(calls.find((c) => c.cmd === "machine_restart")?.args).toEqual({ reason: "Cyber CTF: restarting to finish turning on Hyper-V.", feature: "hyperv" });
  });

  it("restarts for Hyper-V only on the system dialog's yes", async () => {
    const calls = installTauri({ "plugin:dialog|message": answersDialog(false) });
    const user = userEvent.setup();
    render(<PlanSteps steps={["vm", "hyperv"]} report={setupShape("windowsHypervWaitsForRestart")} />);
    await user.click(radioWith("Hyper-V"));
    await user.click(button(/restart computer/i));
    await flush();
    expect(dialogsAsked(calls)).toHaveLength(1);
    expect(commands(calls)).not.toContain("machine_restart");
  });

  it("says libvirt waits for a new login once the player joined its group, as the plan does", () => {
    installTauri();
    render(<PlanStep step="vm" report={setupShape("debianLibvirtAwaitsRelogin")} />);
    expect(text()).toContain("You were added to the libvirt group since you logged in: log out and back in (or restart) for it to apply.");
  });

  it("offers the restart libvirt's new group waits for, and the VM test waits for it instead of failing", async () => {
    const calls = installTauri();
    const user = userEvent.setup();
    render(<PlanStep step="vm" report={setupShape("debianLibvirtAwaitsRelogin")} />);
    await user.click(button(/restart computer/i));
    await flush();
    expect(dialogsAsked(calls)[0]?.message).toContain("Open apps close without saving");
    expect(commands(calls)).toContain("machine_reboot");
    cleanup();
    const test = installTauri();
    render(<PlanStep step="vm-test" report={setupShape("debianLibvirtAwaitsRelogin")} />);
    await flush();
    expect(text()).toContain("log out and back in (or restart) for it to apply");
    expect(button(/restart computer/i)).toBeTruthy();
    expect(commands(test)).not.toContain("machine_selftest");
  });

  it("offers the restart Docker Desktop's kvm group waits for on Linux, asked first, instead of a start", async () => {
    const calls = installTauri();
    const user = userEvent.setup();
    render(<PlanSteps steps={ENGINE_STEPS} report={setupShape("debianDesktopWaitsForKvm")} />);
    await user.click(radioWith("Docker Desktop"));
    expect(text()).toContain("Your account joined the kvm group after this session started. Restart your computer so Docker Desktop can use KVM.");
    expect(screen.queryByRole("button", { name: /start docker desktop/i })).toBeNull();
    await user.click(button(/restart computer/i));
    await flush();
    expect(dialogsAsked(calls)[0]?.message).toContain("Open apps close without saving");
    expect(commands(calls)).toContain("machine_reboot");
    expect(commands(calls)).not.toContain("machine_restart");
  });

  it("restarts for the kvm group only on the system dialog's yes", async () => {
    const calls = installTauri({ "plugin:dialog|message": answersDialog(false) });
    const user = userEvent.setup();
    render(<PlanSteps steps={ENGINE_STEPS} report={setupShape("debianDesktopWaitsForKvm")} />);
    await user.click(radioWith("Docker Desktop"));
    await user.click(button(/restart computer/i));
    await flush();
    expect(dialogsAsked(calls)).toHaveLength(1);
    expect(commands(calls)).not.toContain("machine_reboot");
  });

  it("says why an installed hypervisor can't run, as the plan does", () => {
    installTauri();
    render(<PlanStep step="vm" report={setupShape("debianLibvirtWithoutKvm")} />);
    expect(text()).toContain("KVM isn't available on this machine (no /dev/kvm)");
    expect(radioWith("libvirt").textContent).toContain("Installed, but it can't run here.");
  });

  it("offers what Vagrant needs as the plan lists it: Vagrant first, then the plugin and VMware's utility", async () => {
    const calls = installTauri();
    const user = userEvent.setup();
    render(<PlanStep step="vagrant" report={setupShape("macDockerWithoutVagrant")} />);
    expect(Array.from(document.querySelectorAll(".btn-jewel")).map((b) => b.textContent)).toEqual(["Install Vagrant"]);
    cleanup();
    render(<PlanStep step="vagrant" report={setupShape("macVmwareWithoutItsParts")} />);
    // The plan's own hypervisor is VMware here (installed), its two parts left.
    expect(document.querySelectorAll('[data-requirement="todo"]')).toHaveLength(2);
    await user.click(button(/install plugin/i));
    await flush();
    expect(calls.find((c) => c.cmd === "install_vagrant_plugin")?.args).toMatchObject({ plugin: "vagrant-vmware-desktop" });
    await user.click(button(/^install$/i));
    await agreeToInstall(user);
    await flush();
    expect(calls.filter((c) => c.cmd === "install_dependency").at(-1)?.args).toMatchObject({ dependency: "vmware-utility" });
  });

  // Every hypervisor of every machine the core built: the VM step (and, for Hyper-V, its own step
  // drawn after it) offers what the plan says gets it.
  for (const [name, report] of Object.entries(SETUP_SHAPES)) {
    it(`offers each hypervisor as the plan gets it on ${name}`, async () => {
      installTauri();
      const user = userEvent.setup();
      const steps: MachineStep[] = offersHyperv(report) ? ["vm", "hyperv"] : ["vm"];
      render(<PlanSteps steps={steps} report={structuredClone(report)} />);
      for (const option of report.setup.hypervisors) {
        const status = report.vmProviders.find((p) => p.provider === option.provider);
        if (!status) throw new Error(`${option.provider} has no status`);
        const label = providerLabel(status, report.os);
        await user.click(radioWith(label));
        expect(offered(label), `${name}: ${label}`).toBe(expected(option.get[0], label));
      }
    });
  }
});

/** What the VM step offers for the hypervisor `label` right now. */
function offered(label: string): string {
  if (screen.queryByRole("button", { name: new RegExp(`^install ${label}$`, "i") })) return "install";
  if (text().includes("Restart your computer to finish the install.")) return "restart";
  if (text().includes(`install ${label} yourself`)) return "distribution";
  if (text().includes(`Install ${label}, then re-check.`) || text().includes(`offers ${label} only on its own page`)) return "vendor";
  if (text().includes("log out and back in (or restart) for it to apply")) return "relogin";
  if (screen.queryByRole("button", { name: /^let virtualbox use it$/i })) return "shareVirtualization";
  if (text().includes("Installed, but it can't run here.")) return "blocked";
  return "nothing";
}

/** What the plan's first action for a hypervisor makes the VM step offer. */
function expected(action: SetupAction | undefined, label: string): string {
  if (!action) return "nothing";
  if (action.kind === "manual") return action.reason;
  if (action.kind === "install" || action.kind === "restart" || action.kind === "blocked" || action.kind === "relogin" || action.kind === "shareVirtualization")
    return action.kind;
  throw new Error(`${label}: a hypervisor gets no ${action.kind}`);
}
