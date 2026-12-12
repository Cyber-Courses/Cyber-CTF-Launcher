// @vitest-environment jsdom
import { act, cleanup, fireEvent, render, screen } from "@testing-library/react";
import { listen } from "@tauri-apps/api/event";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { ManagedSection } from "@/features/settings/managed-section";
import { AboutSection } from "@/features/settings/about-section";
import { AccountSection } from "@/features/settings/account-section";
import { AppearanceSection } from "@/features/settings/appearance-section";
import { AttackBoxRows, AttackImageRow } from "@/features/settings/attack-box-rows";
import { HypervisorRow } from "@/features/settings/hypervisor-row";
import { InstalledToolsPanel } from "@/features/settings/installed-tools-panel";
import { LabPortsRow } from "@/features/settings/lab-ports-row";
import { SharedFolderControl } from "@/features/machine/shared-folder";
import { readOnboarded, markOnboarded } from "@/lib/onboarded-flag";
import { must } from "@/components/test-support";
import { openCustomImage, toggleFailingSharedFolder } from "@/features/settings/settings-test-kit";
import { allowMyAccount } from "@/features/machine/machine-test-kit";
import { getLocalePreference, setLocalePreference } from "@/lib/i18n";
import { getAttackImage, getAutoAttackBox, getPortMode, getVmProvider, getVmProviderAsk, setAttackImage, setVmProvider } from "@/lib/settings";
import type { ProviderStatus, SystemReport } from "@/lib/tauri";
import { INSTALLS_OFF, INSTALLS_OFF_NOTE, hypervisorStatus, readyReport } from "@/test/fixtures";
import { answersDialog, deployingOps, dialogsAsked, installTauri, stream, rejectWith, type Call } from "@/test/tauri";
import { button, flush } from "@/test/ui";

// A plain function, not a `vi.fn`: a spy's bookkeeping on a rejected answer fails the test.
const updater = vi.hoisted(() => ({ calls: 0, answer: (): Promise<unknown> => Promise.resolve(null) }));
vi.mock("@tauri-apps/plugin-updater", () => ({
  check: () => {
    updater.calls++;
    return updater.answer();
  },
}));

const text = () => document.body.textContent;
/** The arguments of the first system dialog asked. */
const dialogArgs = (calls: Call[]) => calls.find((c) => c.cmd === "plugin:dialog|message")?.args;
const radioWith = (s: string) =>
  must(
    screen.getAllByRole("radio").find((r) => r.textContent.includes(s)),
    `a radio with ${s}`,
  );

/** The About section (no report or agent) after Check for updates, once the check answered. */
async function checkForUpdates() {
  const user = userEvent.setup();
  render(<AboutSection version="1.4.0" report={null} agent={null} updates="inApp" />);
  await user.click(button(/check for updates/i));
  await flush();
  return user;
}

/** A clipboard that takes what is copied, to read back. */
function stubClipboard() {
  const writeText = vi.fn<(s: string) => Promise<void>>(() => Promise.resolve());
  Object.defineProperty(navigator, "clipboard", { value: { writeText }, configurable: true });
  return writeText;
}

describe("AboutSection", () => {
  beforeEach(() => {
    updater.calls = 0;
    updater.answer = () => Promise.resolve(null);
  });

  it("shows the version, the system and the install id", () => {
    installTauri();
    render(
      <AboutSection
        version="1.4.0"
        report={readyReport()}
        agent={{ installId: "c0ffee", name: "mbp", arch: "arm64", capabilities: [], state: "online" }}
        updates="inApp"
      />,
    );
    expect(text()).toContain("v1.4.0");
    expect(text()).toContain("macos aarch64");
    expect(text()).toContain("c0ffee");
    expect(text()).toMatch(/install automatically/);
  });

  it.each([
    ["policy", "Your organization manages updates on this computer."],
    ["homebrew", "Installed with Homebrew, which updates it: run brew upgrade."],
    ["linuxPackage", "Installed as a system package: your package manager (apt) updates it."],
    ["microsoftStore", "Installed from the Microsoft Store, which keeps it up to date."],
  ] as const)("says who updates the app when it is %s, with no update button", (updates, says) => {
    installTauri();
    render(<AboutSection version="1.4.0" report={null} agent={null} updates={updates} />);
    expect(text()).toContain(says);
    expect(screen.queryByRole("button", { name: /check for updates/i })).toBeNull();
  });

  it("shows a placeholder without a version, report or agent", () => {
    installTauri();
    render(<AboutSection version={null} report={null} agent={null} updates="inApp" />);
    expect(text()).toContain("…");
    expect(text()).not.toMatch(/System|Install ID/);
  });

  it("says when the app is up to date, with the time of the check", async () => {
    installTauri();
    updater.answer = () => Promise.resolve(null);
    await checkForUpdates();
    expect(updater.calls).toBe(1);
    expect(text()).toMatch(/latest version, checked at/);
  });

  it("says when the update server can't be reached", async () => {
    installTauri();
    updater.answer = () => Promise.reject(new Error("offline"));
    await checkForUpdates();
    expect(text()).toMatch(/Couldn’t reach the update server/);
    // Retry stays possible.
    expect(button(/check for updates/i).hasAttribute("disabled")).toBe(false);
  });

  // A stop is an operation of the app's own and isn't a deploy: the update waits all the same
  // (installing would cut its teardown off).
  it.each([
    ["deploying", deployingOps(() => ["web-sqli"])],
    ["only stopping", () => [{ labId: "web-sqli", op: "stop", machine: null, deploying: false, step: null }]],
  ])("holds an update back while a lab is %s", async (_, operations) => {
    installTauri({ busy_labs: () => ["web-sqli"], active_operations: operations });
    const downloadAndInstall = vi.fn(async () => {});
    updater.answer = () => Promise.resolve({ version: "1.5.0", downloadAndInstall });
    await checkForUpdates();
    expect(text()).toContain("Wait until your labs finish starting, stopping or pausing");
    expect(button(/install update/i).hasAttribute("disabled")).toBe(true);
    expect(downloadAndInstall).not.toHaveBeenCalled();
  });

  it("installs an available update and restarts", async () => {
    const calls = installTauri({ busy_labs: () => [], active_operations: () => [] });
    const downloadAndInstall = vi.fn(async () => {});
    updater.answer = () => Promise.resolve({ version: "1.5.0", downloadAndInstall });
    const user = await checkForUpdates();
    expect(text()).toContain("Version 1.5.0 is available.");
    expect(text()).toContain("Update available");
    await user.click(button(/install update/i));
    await flush();
    expect(downloadAndInstall).toHaveBeenCalledOnce();
    expect(text()).toMatch(/Version 1.5.0 is installed/);
    expect(calls.filter((c) => c.cmd === "restart_app")).toHaveLength(1);
    // The fallback restarts again.
    await user.click(button(/restart now/i));
    await flush();
    expect(calls.filter((c) => c.cmd === "restart_app")).toHaveLength(2);
  });

  it("installs once when Install update is clicked twice before the first click is answered", async () => {
    // Regression: the button stays enabled while the running labs are asked, so a double click
    // downloaded and installed the update twice at once.
    const calls = installTauri({ busy_labs: () => [], active_operations: () => [] });
    const downloadAndInstall = vi.fn(async () => {});
    updater.answer = () => Promise.resolve({ version: "1.5.0", downloadAndInstall });
    await checkForUpdates();
    const install = button(/install update/i);
    fireEvent.click(install);
    fireEvent.click(install);
    await flush();
    expect(downloadAndInstall).toHaveBeenCalledOnce();
    expect(calls.filter((c) => c.cmd === "restart_app")).toHaveLength(1);
  });

  it("offers the update again when its install fails", async () => {
    const calls = installTauri({ busy_labs: () => [], active_operations: () => [] });
    updater.answer = () => Promise.resolve({ version: "1.5.0", downloadAndInstall: () => Promise.reject(new Error("bad signature")) });
    const user = await checkForUpdates();
    await user.click(button(/install update/i));
    await flush();
    expect(text()).toContain("Version 1.5.0 is available.");
    expect(button(/install update/i).hasAttribute("disabled")).toBe(false);
    expect(calls.map((c) => c.cmd)).not.toContain("restart_app");
  });

  it("copies English diagnostics for a bug report", async () => {
    installTauri();
    // After the user: user-event puts in a clipboard of its own.
    const user = userEvent.setup();
    const writeText = stubClipboard();
    setAttackImage("kalilinux/kali-rolling");
    setVmProvider("virtualbox");
    const report: SystemReport = { ...readyReport(), dockerEngine: null };
    render(
      <AboutSection
        version="1.4.0"
        report={report}
        agent={{ installId: "c0ffee", name: "mbp", arch: "arm64", capabilities: [], state: "online" }}
        updates="inApp"
      />,
    );
    await user.click(button(/^\s*copy$/i));
    await flush();
    const copied = writeText.mock.calls[0][0];
    expect(copied).toContain("Cyber CTF v1.4.0");
    expect(copied).toContain("OS: macos aarch64");
    expect(copied).toContain("Docker: running (unknown engine)");
    expect(copied).toContain("Vagrant: installed, Terraform: installed");
    expect(copied).toContain("Hypervisors ready: virtualbox");
    expect(copied).toContain("Attack box: kalilinux/kali-rolling");
    expect(copied).toContain("VM provider: virtualbox");
    expect(copied).toContain("Install ID: c0ffee");
    expect(text()).toContain("Copied");
  });

  it("copies what it knows on a machine without a report or sign-in", async () => {
    installTauri();
    // After the user: user-event puts in a clipboard of its own.
    const user = userEvent.setup();
    const writeText = stubClipboard();
    render(<AboutSection version={null} report={null} agent={null} updates="inApp" />);
    await user.click(button(/^\s*copy$/i));
    await flush();
    const copied = writeText.mock.calls[0][0];
    expect(copied).toContain("Cyber CTF (unknown version)");
    expect(copied).not.toContain("OS:");
    expect(copied).toContain("VM provider: automatic");
    expect(copied).toContain("Not signed in");
  });

  it("describes a stopped or missing Docker and no hypervisor in the diagnostics", async () => {
    installTauri();
    // After the user: user-event puts in a clipboard of its own.
    const user = userEvent.setup();
    const writeText = stubClipboard();
    const base = readyReport();
    const stopped: SystemReport = {
      ...base,
      dockerRunning: false,
      vagrant: { installed: false, version: null },
      terraform: { installed: false, version: null },
      vmProviders: [],
      readyHypervisors: [],
    };
    const { unmount } = render(<AboutSection version="1" report={stopped} agent={null} updates="inApp" />);
    await user.click(button(/^\s*copy$/i));
    await flush();
    expect(writeText.mock.calls[0][0]).toContain("Docker: installed, not running");
    expect(writeText.mock.calls[0][0]).toContain("Vagrant: not installed, Terraform: not installed");
    expect(writeText.mock.calls[0][0]).toContain("Hypervisors ready: none");
    unmount();
    render(<AboutSection version="1" report={{ ...stopped, docker: { installed: false, version: null } }} agent={null} updates="inApp" />);
    await user.click(button(/^\s*copy$/i));
    await flush();
    expect(writeText.mock.calls[1][0]).toContain("Docker: not installed");
  });

  // Regression: the "Copied" timer outlived the section and fired after this file's environment
  // was torn down (`ReferenceError: window is not defined` from about-section.tsx in CI).
  it("leaves no timer behind once the section is gone after a copy", async () => {
    installTauri();
    stubClipboard();
    vi.useFakeTimers({ toFake: ["setTimeout", "clearTimeout"] });
    try {
      const { unmount } = render(<AboutSection version="1" report={null} agent={null} updates="inApp" />);
      fireEvent.click(button(/^\s*copy$/i));
      await act(async () => {
        for (let i = 0; i < 5; i++) await Promise.resolve();
      });
      expect(text()).toContain("Copied");
      expect(vi.getTimerCount()).toBeGreaterThan(0);
      unmount();
      expect(vi.getTimerCount()).toBe(0);
    } finally {
      vi.useRealTimers();
    }
  });

  it("stays quiet when the clipboard is unavailable", async () => {
    installTauri();
    const user = userEvent.setup();
    Object.defineProperty(navigator, "clipboard", { value: { writeText: vi.fn(() => Promise.reject(new Error("denied"))) }, configurable: true });
    render(<AboutSection version="1" report={null} agent={null} updates="inApp" />);
    await user.click(button(/^\s*copy$/i));
    await flush();
    expect(text()).not.toContain("Copied");
  });

  it("offers the tutorial again once it was done or skipped", async () => {
    installTauri();
    localStorage.setItem("cyberctf.tutorial", "done");
    const user = userEvent.setup();
    render(<AboutSection version="1" report={null} agent={null} updates="inApp" />);
    expect(screen.getByText("Offer the guided first lab again, on Overview.")).toBeTruthy();
    await user.click(button(/^\s*Reset$/));
    expect(localStorage.getItem("cyberctf.tutorial")).toBeNull();
    // Nothing left to reset: it says where the offer is.
    expect(screen.getByText("It is offered on Overview.")).toBeTruthy();
    expect(button(/^\s*Reset$/).hasAttribute("disabled")).toBe(true);
  });

  it("replays the onboarding in the main window", async () => {
    installTauri();
    const heard = vi.fn();
    await listen("cyberctf:replay-onboarding", heard);
    markOnboarded();
    localStorage.setItem("cyberctf.tutorial", "dismissed");
    const user = userEvent.setup();
    render(<AboutSection version="1" report={null} agent={null} updates="inApp" />);
    await user.click(button(/replay/i));
    await flush();
    expect(readOnboarded()).toBe(false);
    // The tutorial, part of the first run, is offered again with it.
    expect(localStorage.getItem("cyberctf.tutorial")).toBeNull();
    expect(heard).toHaveBeenCalledOnce();
  });
});

/* ------------------------------------------------------------------ hypervisor */

const hv = (over: Partial<ProviderStatus>): ProviderStatus => hypervisorStatus(over);
const withProviders = (vmProviders: ProviderStatus[], over: Partial<SystemReport> = {}): SystemReport => ({ ...readyReport(), vmProviders, ...over });

describe("HypervisorRow", () => {
  const props = { onSaved: vi.fn(), onNavigate: vi.fn(), onRefresh: vi.fn() };
  beforeEach(() => {
    props.onSaved.mockReset();
    props.onNavigate.mockReset();
    props.onRefresh.mockReset();
  });

  it("says it is checking until the report is in", () => {
    installTauri();
    render(<HypervisorRow report={null} {...props} />);
    expect(text()).toContain("Checking hypervisors…");
  });

  it("points to the Machine page when no hypervisor is installed", async () => {
    installTauri();
    const user = userEvent.setup();
    render(<HypervisorRow report={withProviders([hv({ hypervisor: false, available: false }), hv({ provider: "vmware_esxi", remote: true })])} {...props} />);
    expect(text()).toContain("No hypervisor is installed");
    await user.click(button(/set one up/i));
    expect(props.onNavigate).toHaveBeenCalledWith("machine");
  });

  it("follows the hypervisor setting changed elsewhere (Reset on Launch defaults, another window)", async () => {
    // Regression (#131): the row kept its own copy of the setting, so a Reset left the radio and
    // "VM labs run on …" on the old hypervisor.
    installTauri();
    setVmProvider("vmware_desktop");
    render(<HypervisorRow report={withProviders([hv({}), hv({ provider: "vmware_desktop" })])} {...props} />);
    await flush();
    const checked = () => screen.getAllByRole("radio").find((r) => r.getAttribute("aria-checked") === "true")?.textContent;
    expect(checked()).toMatch(/VMware/);
    act(() => {
      setVmProvider(null);
    });
    expect(checked()).toMatch(/Automatic/);
  });

  // Regression: one ready hypervisor was a radio list of one.
  it("says the single ready hypervisor, with no choice to make", () => {
    installTauri();
    render(<HypervisorRow report={withProviders([hv({})])} {...props} />);
    expect(text()).toContain("VM labs and the VM test run on VirtualBox.");
    expect(text()).not.toContain("Automatic");
    expect(text()).toContain("Ready to run VM labs");
    expect(screen.queryByRole("radio")).toBeNull();
  });

  it("picks a hypervisor among several, and goes back to automatic", async () => {
    installTauri();
    const user = userEvent.setup();
    const report = withProviders([hv({}), hv({ provider: "vmware_desktop", plugin: "vagrant-vmware-desktop" })], { os: "windows" });
    render(<HypervisorRow report={report} {...props} />);
    expect(text()).toContain("Uses VirtualBox, the first ready hypervisor.");
    // No Vagrant add-on names: a ready hypervisor is ready, however Vagrant reaches it.
    expect(text()).not.toContain("vagrant-vmware-desktop");
    const radios = () => screen.getAllByRole("radio");
    // Ask each time, Automatic, then one row per hypervisor.
    expect(radios()).toHaveLength(4);
    expect(screen.getByRole("radio", { name: /automatic/i }).getAttribute("aria-checked")).toBe("true");
    await user.click(screen.getByRole("radio", { name: /VMware Workstation/ }));
    expect(getVmProvider()).toBe("vmware_desktop");
    expect(props.onSaved).toHaveBeenCalledOnce();
    expect(text()).toContain("run on VMware Workstation");
    await user.click(screen.getByRole("radio", { name: /automatic/i }));
    expect(getVmProvider()).toBeNull();
    expect(text()).toContain("run on VirtualBox");
  });

  it("asks at each VM lab's start when told to, until a hypervisor is picked again", async () => {
    installTauri();
    const user = userEvent.setup();
    setVmProvider("virtualbox");
    render(<HypervisorRow report={withProviders([hv({}), hv({ provider: "qemu" })])} {...props} />);
    await user.click(screen.getByRole("radio", { name: /ask each time/i }));
    expect([getVmProviderAsk(), getVmProvider()]).toEqual([true, null]);
    expect(text()).toContain("Each VM lab asks which hypervisor to run on.");
    expect(screen.getByRole("radio", { name: /automatic/i }).getAttribute("aria-checked")).toBe("false");
    await user.click(screen.getByRole("radio", { name: /QEMU/ }));
    expect([getVmProviderAsk(), getVmProvider()]).toEqual([false, "qemu"]);
  });

  it("falls back to automatic when the saved hypervisor is no longer ready", () => {
    installTauri();
    setVmProvider("parallels");
    render(<HypervisorRow report={withProviders([hv({}), hv({ provider: "qemu" })])} {...props} />);
    expect(screen.getByRole("radio", { name: /automatic/i }).getAttribute("aria-checked")).toBe("true");
  });

  it("offers no add-on install the policy turns off", async () => {
    installTauri(INSTALLS_OFF);
    const report = withProviders([hv({ provider: "vmware_desktop", available: false, plugin: "vagrant-vmware-desktop", pluginInstalled: false })]);
    render(<HypervisorRow report={report} {...props} />);
    await flush();
    expect(button(/install add-on/i).hasAttribute("disabled")).toBe(true);
  });

  it("installs a missing Vagrant add-on, streaming its log, then re-checks", async () => {
    const calls = installTauri({ install_vagrant_plugin: (a) => (stream(a, "Installing the 'vagrant-vmware-desktop' plugin"), null) });
    const user = userEvent.setup();
    const report = withProviders([hv({ provider: "vmware_desktop", available: false, plugin: "vagrant-vmware-desktop", pluginInstalled: false })]);
    render(<HypervisorRow report={report} {...props} />);
    expect(text()).toContain("None of the installed hypervisors can run VM labs yet.");
    expect(text()).toContain("Installed · needs the Vagrant add-on vagrant-vmware-desktop");
    expect(text()).toContain("VMware Fusion");
    await user.click(button(/install add-on/i));
    await flush();
    expect(calls.find((c) => c.cmd === "install_vagrant_plugin")?.args).toMatchObject({ plugin: "vagrant-vmware-desktop" });
    expect(text()).toContain("Installing the 'vagrant-vmware-desktop' plugin");
    expect(text()).toContain("✓ Installed");
    expect(props.onRefresh).toHaveBeenCalledOnce();
  });

  it("lets a Windows account that may not manage Hyper-V join Hyper-V Administrators (#185)", async () => {
    const calls = installTauri({ hyperv_join_admins: () => null });
    const user = userEvent.setup();
    const hyperv = hv({ provider: "hyperv", available: false, reason: { code: "hypervNeedsAdmin" }, accountLacks: "hypervAdmin" });
    render(<HypervisorRow report={withProviders([hyperv], { os: "windows" })} {...props} />);
    expect(text()).toContain("Vagrant drives Hyper-V only for an administrator or a member of Hyper-V Administrators");
    await allowMyAccount(user, calls, props.onRefresh);
  });

  it("offers no Hyper-V rights where Hyper-V is off or Vagrant missing", () => {
    installTauri();
    render(<HypervisorRow report={withProviders([hv({ provider: "hyperv", available: false, hypervisor: false })], { os: "windows" })} {...props} />);
    expect(screen.queryByRole("button", { name: /allow my account/i })).toBeNull();
    cleanup();
    const noVagrant = withProviders([hv({ provider: "hyperv", available: false })], { os: "windows" });
    render(<HypervisorRow report={{ ...noVagrant, vagrant: { ...noVagrant.vagrant, installed: false } }} {...props} />);
    expect(screen.queryByRole("button", { name: /allow my account/i })).toBeNull();
  });

  it("shows a declined Hyper-V rights prompt in the log", async () => {
    installTauri({
      // As the core rejects: the error's code and its message.
      hyperv_join_admins: () => {
        rejectWith({ code: "other", message: "The Windows permission prompt was declined" });
      },
    });
    const user = userEvent.setup();
    render(<HypervisorRow report={withProviders([hv({ provider: "hyperv", available: false, accountLacks: "hypervAdmin" })], { os: "windows" })} {...props} />);
    await user.click(button(/allow my account/i));
    await flush();
    expect(text()).toContain("✗ The Windows permission prompt was declined");
  });

  it("offers Allow my account only when the core says the account lacks the right, not for any Hyper-V that isn't ready", () => {
    // Regression: the webview took any installed Hyper-V that wasn't ready for a missing right,
    // so Vagrant missing, say, offered Allow my account for the wrong problem.
    render(
      <HypervisorRow
        report={withProviders([hv({ provider: "hyperv", available: false, reason: { code: "vagrantMissing" } })], { os: "windows" })}
        {...props}
      />,
    );
    expect(screen.queryByRole("button", { name: /allow my account/i })).toBeNull();
  });

  it("shows a failed add-on install in the log", async () => {
    installTauri({
      install_vagrant_plugin: () => {
        rejectWith("gem install failed");
      },
    });
    const user = userEvent.setup();
    render(<HypervisorRow report={withProviders([hv({ provider: "qemu", available: false, plugin: "vagrant-qemu", pluginInstalled: false })])} {...props} />);
    await user.click(button(/install add-on/i));
    await flush();
    expect(text()).toContain("✗ gem install failed");
    expect(props.onRefresh).toHaveBeenCalledOnce();
  });

  it("can't install an add-on before Vagrant, and explains other not-ready hypervisors", () => {
    installTauri();
    const report = withProviders(
      [
        hv({ provider: "qemu", available: false, plugin: "vagrant-qemu", pluginInstalled: false }),
        hv({ provider: "libvirt", available: false, reason: { code: "noKvm" } }),
        hv({ provider: "hyperv", available: false }),
      ],
      { vagrant: { installed: false, version: null } },
    );
    render(<HypervisorRow report={report} {...props} />);
    expect(button(/install add-on/i).hasAttribute("disabled")).toBe(true);
    expect(text()).toContain("no /dev/kvm");
    expect(text()).toContain("Installed · not ready for VM labs");
  });
});

/* ------------------------------------------------------------------ attack box */

describe("AttackBoxRows", () => {
  it("picks a preset image and saves it", async () => {
    installTauri({ image_download_size: () => 2_500_000_000 });
    const onSaved = vi.fn();
    const user = userEvent.setup();
    render(<AttackImageRow onSaved={onSaved} />);
    await flush();
    expect(text()).toContain("2.5 GB");
    await user.click(radioWith("kalilinux/kali-rolling"));
    expect(getAttackImage()).toBe("kalilinux/kali-rolling");
    expect(onSaved).toHaveBeenCalled();
  });

  it("leaves the focus on the Custom row when the arrow keys pass onto it, and gives it to the field when it is picked", async () => {
    // Regression (#131): arrowing past the last preset focused the custom field, whose caret the
    // arrows then moved: only Shift+Tab got back out.
    installTauri();
    const user = userEvent.setup();
    render(<AttackImageRow onSaved={vi.fn()} />);
    await flush();
    const radios = screen.getAllByRole("radio");
    const custom = must(radios.at(-1), "the Custom row");
    must(radios.at(-2), "the last preset").focus();
    await user.keyboard("{ArrowDown}");
    expect(custom.getAttribute("aria-checked")).toBe("true");
    expect(document.activeElement).toBe(custom);
    await user.click(must(radios[0], "the first preset"));
    await user.click(custom);
    expect(document.activeElement?.tagName).toBe("INPUT");
  });

  it("shows the pinned default by its repository, not its digest", async () => {
    installTauri();
    render(<AttackImageRow onSaved={vi.fn()} />);
    await flush();
    expect(text()).toContain("cyberctf/attack-box (pinned)");
    expect(text()).not.toContain("sha256:");
    expect(screen.getByTitle(/^cyberctf\/attack-box@sha256:/)).toBeTruthy();
  });

  it("saves a custom image only when it changed", async () => {
    const { user, onSaved, field, save } = await openCustomImage();
    expect(save().hasAttribute("disabled")).toBe(true);
    await user.type(field(), "  ghcr.io/me/box:1  ");
    await user.click(save());
    expect(getAttackImage()).toBe("ghcr.io/me/box:1");
    expect(onSaved).toHaveBeenCalledOnce();
    expect(save().hasAttribute("disabled")).toBe(true);
  });

  it("opens with the custom field filled when the saved image is not a preset", () => {
    installTauri();
    setAttackImage("ghcr.io/me/box:1");
    render(<AttackImageRow onSaved={vi.fn()} />);
    expect(screen.getByDisplayValue("ghcr.io/me/box:1")).toBeTruthy();
  });

  it("turns the auto-start off and on", async () => {
    installTauri();
    const onSaved = vi.fn();
    const user = userEvent.setup();
    render(<AttackBoxRows onSaved={onSaved} />);
    await flush();
    const toggle = screen.getByRole("switch", { name: /start the attack box/i });
    expect(toggle.getAttribute("aria-checked")).toBe("true");
    await user.click(toggle);
    expect(getAutoAttackBox()).toBe(false);
    expect(toggle.getAttribute("aria-checked")).toBe("false");
    await user.click(toggle);
    expect(getAutoAttackBox()).toBe(true);
    expect(onSaved).toHaveBeenCalledTimes(2);
  });
});

/* ------------------------------------------------------------------ shared folder */

describe("SharedFolderControl", () => {
  it("renders nothing until the setting is read", () => {
    installTauri({ shared_folder_get: () => new Promise(() => {}) });
    const { container } = render(<SharedFolderControl />);
    expect(container.textContent).toBe("");
  });

  it("turns sharing on, showing the folder and its mount point", async () => {
    const calls = installTauri();
    const onSaved = vi.fn();
    const user = userEvent.setup();
    render(<SharedFolderControl onSaved={onSaved} />);
    await flush();
    expect(text()).toContain("/shared");
    expect(text()).not.toContain("/Users/player/CyberCTF");
    await user.click(screen.getByRole("switch"));
    await flush();
    expect(calls.find((c) => c.cmd === "shared_folder_set")?.args).toEqual({ enabled: true, path: "/Users/player/CyberCTF" });
    expect(text()).toContain("/Users/player/CyberCTF");
    expect(onSaved).toHaveBeenCalledOnce();
  });

  it("changes the folder from the picker, and keeps it when the picker is cancelled", async () => {
    let picked: string | null = "/Users/player/loot";
    const calls = installTauri({
      shared_folder_get: () => ({ enabled: true, path: "/Users/player/CyberCTF", mountPoint: "/shared" }),
      "plugin:dialog|open": () => picked,
    });
    const user = userEvent.setup();
    render(<SharedFolderControl framed />);
    await flush();
    await user.click(button(/change/i));
    await flush();
    expect(calls.find((c) => c.cmd === "plugin:dialog|open")?.args).toMatchObject({ options: { directory: true, defaultPath: "/Users/player/CyberCTF" } });
    expect(calls.find((c) => c.cmd === "shared_folder_set")?.args).toEqual({ enabled: true, path: "/Users/player/loot" });
    expect(text()).toContain("/Users/player/loot");
    picked = null;
    await user.click(button(/change/i));
    await flush();
    expect(calls.filter((c) => c.cmd === "shared_folder_set")).toHaveLength(1);
  });

  it("opens the folder, and shows why when it can't", async () => {
    let fail = false;
    const calls = installTauri({
      shared_folder_get: () => ({ enabled: true, path: "/p", mountPoint: "/shared" }),
      shared_folder_open: () => {
        if (fail) rejectWith("folder is gone");
        return null;
      },
    });
    const user = userEvent.setup();
    render(<SharedFolderControl />);
    await flush();
    await user.click(screen.getByTitle(/open the folder/i));
    await flush();
    expect(calls.map((c) => c.cmd)).toContain("shared_folder_open");
    expect(text()).not.toContain("folder is gone");
    fail = true;
    await user.click(screen.getByTitle(/open the folder/i));
    await flush();
    expect(text()).toContain("folder is gone");
  });

  it("shows a failed save and keeps the old state", async () => {
    await toggleFailingSharedFolder();
    expect(text()).toContain("permission denied");
    expect(screen.getByRole("switch").getAttribute("aria-checked")).toBe("false");
  });
});

/* ------------------------------------------------------------------ installed tools */

describe("InstalledToolsPanel", () => {
  afterEach(() => vi.restoreAllMocks());

  it("is hidden when Cyber CTF installed nothing", async () => {
    installTauri({ installed_tools: () => [] });
    const { container } = render(<InstalledToolsPanel />);
    await flush();
    expect(container.textContent).toBe("");
  });

  it("is hidden when the list can't be read", async () => {
    vi.spyOn(console, "warn").mockImplementation(() => {});
    installTauri({
      installed_tools: () => {
        rejectWith("no state file");
      },
    });
    const { container } = render(<InstalledToolsPanel />);
    await flush();
    expect(container.textContent).toBe("");
  });

  it("offers no removal the policy turns off, and says why", async () => {
    installTauri({
      installed_tools: () => [{ dependency: "vagrant", name: "Vagrant", at: Math.floor(Date.now() / 1000) - 3600 }],
      ...INSTALLS_OFF,
    });
    render(<InstalledToolsPanel />);
    await flush();
    expect(text()).toContain(INSTALLS_OFF_NOTE);
    expect(button(/remove/i).hasAttribute("disabled")).toBe(true);
  });

  it("removes a tool only once the system dialog confirms it, then re-reads the list", async () => {
    let yes = false;
    let tools = [
      { dependency: "vagrant", name: "Vagrant", at: Math.floor(Date.now() / 1000) - 3600 },
      { dependency: "docker", name: "Docker Desktop", at: Math.floor(Date.now() / 1000) - 60 },
    ];
    const calls = installTauri({
      "plugin:dialog|message": (a) => answersDialog(yes)(a),
      installed_tools: () => tools,
      uninstall_dependency: (a) => {
        stream(a, "Removed Vagrant");
        tools = tools.filter((t) => t.dependency !== a?.dependency);
        return null;
      },
    });
    const user = userEvent.setup();
    render(<InstalledToolsPanel />);
    await flush();
    expect(text()).toContain("2 installed");
    expect(text()).toContain("Docker Desktop");
    expect(text()).toContain("Vagrant");
    // Cancel first: nothing is removed.
    await user.click(screen.getAllByRole("button", { name: /remove/i })[0]);
    await flush();
    expect(dialogsAsked(calls).map((d) => d.title)).toEqual(["Remove Vagrant?"]);
    expect(dialogArgs(calls)).toMatchObject({ kind: "warning", buttons: { OkCancelCustom: ["Remove", "Cancel"] } });
    expect(calls.map((c) => c.cmd)).not.toContain("uninstall_dependency");
    yes = true;
    await user.click(screen.getAllByRole("button", { name: /remove/i })[0]);
    await flush();
    expect(calls.find((c) => c.cmd === "uninstall_dependency")?.args).toMatchObject({ dependency: "vagrant" });
    expect(text()).toContain("Removing Vagrant…");
    expect(text()).toContain("Removed Vagrant");
    expect(text()).toContain("1 installed");
    expect(calls.filter((c) => c.cmd === "installed_tools")).toHaveLength(2);
  });

  it("names a tool as the core does (Docker Engine on Linux), not by the browser's guess, and shows a failed removal", async () => {
    // Regression: the panel guessed Docker Engine or Desktop from the user agent.
    vi.spyOn(navigator, "userAgent", "get").mockReturnValue("Mozilla/5.0 (Macintosh; Intel Mac OS X 14_0)");
    installTauri({
      installed_tools: () => [{ dependency: "docker", name: "Docker Engine", at: Math.floor(Date.now() / 1000) }],
      uninstall_dependency: () => {
        rejectWith("apt is locked");
      },
    });
    const user = userEvent.setup();
    render(<InstalledToolsPanel />);
    await flush();
    expect(text()).toContain("Docker Engine");
    await user.click(screen.getByRole("button", { name: /remove/i }));
    await user.click(must(screen.getAllByRole("button", { name: /^remove$/i }).at(-1), "the confirming Remove"));
    await flush();
    expect(text()).toContain("✗ apt is locked");
    expect(text()).toContain("Docker Engine");
  });
});

/* ------------------------------------------------------------------ account */

describe("AccountSection", () => {
  it("says it is checking while auth is unknown", () => {
    installTauri();
    render(<AccountSection auth={null} agent={null} onAuthChange={vi.fn()} />);
    expect(text()).toContain("Checking…");
  });

  it("shows the signed-in player and this machine's agent", () => {
    installTauri();
    render(
      <AccountSection
        auth={{ loggedIn: true, name: "Ada Lovelace", email: "ada@example.com" }}
        agent={{ installId: "x", name: "ada-pc", arch: "x86_64", capabilities: ["docker", "vagrant"], state: "online" }}
        onAuthChange={vi.fn()}
      />,
    );
    expect(text()).toContain("Ada Lovelace");
    expect(text()).toContain("ada@example.com");
    expect(text()).toContain("AL");
    expect(text()).toContain("ada-pc");
    expect(text()).toContain("runs containers, VMs");
  });

  it("names a player without a name, and says it is reading the machine's agent", () => {
    installTauri();
    render(
      <AccountSection
        auth={{ loggedIn: true, name: null, email: null }}
        agent={{ installId: "x", name: "pc", arch: "arm64", capabilities: [], state: "online" }}
        onAuthChange={vi.fn()}
      />,
    );
    expect(text()).toContain("Signed in");
    expect(text()).not.toContain("runs");
    cleanup();
    render(<AccountSection auth={{ loggedIn: true, name: "A", email: null }} agent={null} onAuthChange={vi.fn()} />);
    expect(text()).toContain("Checking…");
    expect(text()).not.toContain("Online");
  });

  // Regression: every signed-in machine read "Online", even with the website agent turned off by
  // the policy or still registering.
  it.each([
    ["online", "Online", null],
    ["registering", "Registering…", null],
    ["offByPolicy", "Offline", "Your organization turned off launching labs from the website on this computer."],
  ] as const)("shows the agent %s as it is", (state, pill, note) => {
    installTauri();
    render(
      <AccountSection
        auth={{ loggedIn: true, name: "A", email: null }}
        agent={{ installId: "x", name: "pc", arch: "arm64", capabilities: [], state }}
        onAuthChange={vi.fn()}
      />,
    );
    expect(text()).toContain(pill);
    for (const other of ["Online", "Registering…", "Offline"].filter((p) => p !== pill)) expect(text()).not.toContain(other);
    if (note) expect(text()).toContain(note);
  });

  it("signs out", async () => {
    const calls = installTauri();
    const onAuthChange = vi.fn();
    const user = userEvent.setup();
    render(<AccountSection auth={{ loggedIn: true, name: "A", email: null }} agent={null} onAuthChange={onAuthChange} />);
    await user.click(button(/sign out/i));
    await flush();
    expect(calls.map((c) => c.cmd)).toContain("auth_logout");
    expect(onAuthChange).toHaveBeenCalledWith(expect.objectContaining({ loggedIn: false }));
  });

  it("shows a keychain error when signed out", () => {
    installTauri();
    render(<AccountSection auth={{ loggedIn: false, name: null, email: null, keychainError: "Keychain locked" }} agent={null} onAuthChange={vi.fn()} />);
    expect(text()).toContain("Keychain locked");
    expect(text()).not.toContain("Sign in with your Cyber account");
  });

  it("signs in, and shows why a sign-in failed", async () => {
    let fail = true;
    installTauri({
      auth_login: () => {
        if (fail) rejectWith("browser closed");
        return { loggedIn: true, name: "Ada", email: null };
      },
    });
    const onAuthChange = vi.fn();
    const user = userEvent.setup();
    render(<AccountSection auth={{ loggedIn: false, name: null, email: null }} agent={null} onAuthChange={onAuthChange} />);
    expect(text()).toContain("Sign in with your Cyber account");
    await user.click(button(/^sign in$/i));
    await flush();
    expect(text()).toContain("browser closed");
    fail = false;
    await user.click(button(/^sign in$/i));
    await flush();
    expect(onAuthChange).toHaveBeenCalledWith(expect.objectContaining({ loggedIn: true, name: "Ada" }));
  });
});

/* ------------------------------------------------------------------ appearance and ports */

describe("AppearanceSection", () => {
  afterEach(() => {
    act(() => {
      setLocalePreference("system");
    });
  });

  it("switches the theme and says it saved", async () => {
    installTauri();
    const user = userEvent.setup();
    render(<AppearanceSection />);
    const light = screen.getByRole("radio", { name: "Light" });
    await user.click(light);
    expect(light.getAttribute("aria-checked")).toBe("true");
    expect(text()).toContain("Light uses warm paper tones");
    // Picking the current theme again changes nothing.
    await user.click(light);
    expect(light.getAttribute("aria-checked")).toBe("true");
  });

  it("switches the language, translating the section at once", async () => {
    installTauri();
    const user = userEvent.setup();
    render(<AppearanceSection />);
    expect(getLocalePreference()).toBe("system");
    const select = screen.getByRole("combobox");
    expect(select.querySelectorAll("option")).toHaveLength(7);
    await user.selectOptions(select, "fr");
    expect(getLocalePreference()).toBe("fr");
    expect(text()).not.toContain("Theme");
    await user.selectOptions(screen.getByRole("combobox"), "system");
    expect(getLocalePreference()).toBe("system");
    expect(text()).toContain("Theme");
  });
});

describe("LabPortsRow", () => {
  it("describes and saves each port mode", async () => {
    installTauri();
    const onSaved = vi.fn();
    const user = userEvent.setup();
    render(<LabPortsRow onSaved={onSaved} />);
    expect(text()).toContain("Asks before each container lab starts");
    await user.click(screen.getByRole("radio", { name: "Random" }));
    expect(getPortMode()).toBe("random");
    expect(text()).toContain("free random port");
    await user.click(screen.getByRole("radio", { name: "Default" }));
    expect(getPortMode()).toBe("default");
    expect(text()).toContain("like CTFd on 8000");
    await user.click(screen.getByRole("radio", { name: "Ask" }));
    expect(getPortMode()).toBeNull();
    expect(onSaved).toHaveBeenCalledTimes(3);
  });
});

describe("ManagedSection", () => {
  it("lists what the policy turns off, each with its setting", () => {
    render(<ManagedSection policy={["DisableToolInstalls", "RefusePrivilegedLabs"]} />);
    expect(screen.getByRole("heading", { name: "Managed by your organization" })).toBeTruthy();
    expect(text()).toContain("One-click tool installs");
    expect(text()).toContain("DisableToolInstalls");
    expect(text()).toContain("Labs with privileged machines");
    expect(text()).toContain("RefusePrivilegedLabs");
    expect(text()).not.toContain("In-app updates");
  });

  it("shows nothing when nothing is managed", () => {
    const { container } = render(<ManagedSection policy={[]} />);
    expect(container.textContent).toBe("");
  });
});
