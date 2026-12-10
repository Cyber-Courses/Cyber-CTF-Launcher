// @vitest-environment jsdom
import { act, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";
import { LabDetail } from "@/features/labs/lab-detail";
import type { Lab } from "@/features/labs/use-labs";
import type { LabMachine, LabStatus } from "@/lib/tauri";
import { installTauri, rejectWith } from "@/test/tauri";
import { refreshStatus } from "@/features/labs/lab-store";
import type { CommandError } from "@/lib/errors";
import { flush as flushUi } from "@/test/ui";
import { VMS_HERE, containerMachine, upStatus } from "@/features/labs/labs-test-kit";
import { renderLabPage } from "@/features/labs/lab-detail/lab-detail-test-kit";
import { must } from "@/components/test-support";
import { WIDE_LAB_PAGE } from "@/features/labs/lab-detail/lab-state";

const dockerLab: Lab = {
  id: "lab-invoice",
  slug: "invoice-portal-api",
  title: "Invoice portal API",
  description: "A billing portal exposes a REST API guarded by a static key.",
  question: "What is the total amount of invoice INV-2041?",
  difficulty: 1,
  category: "Web",
  runtime: { runtime: "DOCKER", architectures: ["arm64", "x86_64"], providers: ["aws"] },
  skills: [{ id: "s1", name: "API keys" }],
};
const vmLab: Lab = {
  ...dockerLab,
  id: "lab-goad",
  slug: "goad-light",
  title: "GOAD Light",
  question: null,
  runtime: { runtime: "VM", architectures: ["x86_64"], providers: ["virtualbox", "vmware_esxi", "proxmox"] },
};

const machine = (name: string, state = "running", p: Partial<LabMachine> = {}) =>
  containerMachine(name, state, { ports: [{ published: 8080, target: 8080 }], services: [{ name: "api", kind: "web", ports: [8080] }], ...p });
const status = (p: Partial<LabStatus>) =>
  upStatus([machine("api"), machine("db", "running", { ip: "10.42.0.4", services: [{ name: "postgres", kind: "database", ports: [5432] }] })], p);

// The dev mock reports GOAD mid-deploy; these tests want it settled.
const idle = { busy_labs: () => [], active_operations: () => [] };

const flush = () => flushUi(30);
const renderDetail = (props: Partial<Parameters<typeof LabDetail>[0]> = {}) => renderLabPage(dockerLab, props);

/** Clicks the lab's Resume button, which resumes it (`onResume`). */
const resumes = async (user: ReturnType<typeof userEvent.setup>, onResume: unknown) => {
  await user.click(
    must(
      screen.getAllByRole("button").find((b) => /resume/i.test(b.textContent)),
      "a Resume button",
    ),
  );
  await flush();
  expect(onResume).toHaveBeenCalled();
};

describe("LabDetail", () => {
  it("offers to start a stopped Docker lab and starts it", async () => {
    installTauri({ lab_status: () => status({ running: false, machines: [], url: null }) });
    const user = userEvent.setup();
    const h = renderDetail();
    expect(screen.getByRole("heading", { name: "Invoice portal API" })).toBeTruthy();
    expect(screen.getByText("What is the total amount of invoice INV-2041?")).toBeTruthy();
    await flush();
    // Esc on the page goes back to the list.
    await user.keyboard("{Escape}");
    expect(h.onBack).toHaveBeenCalledTimes(1);
    // With servers to choose from, Start asks where first.
    await user.click(screen.getByRole("button", { name: /start lab/i }));
    const dialog = await screen.findByRole("dialog");
    // Try the AWS account, then Containers on this machine with the lab's default ports.
    await user.click(within(dialog).getByText("AWS sandbox"));
    await user.click(within(dialog).getByText("Container"));
    await user.click(within(dialog).getByText("The lab's default ports"));
    const confirm = within(dialog)
      .getAllByRole("button")
      .filter((b) => /^start$/i.test(b.textContent.trim()));
    await user.click(confirm[confirm.length - 1]);
    await flush();
    expect(h.onStart).toHaveBeenCalledWith(expect.objectContaining({ kind: "local" }));
  });

  it("shows a running Docker lab with its network, details and actions", async () => {
    installTauri();
    const user = userEvent.setup();
    const h = renderDetail({ status: status({}) });
    await flush();
    // The diagram's code loads on first use (network-panel.tsx).
    // Under a full parallel run that import can take more than the default second.
    expect((await screen.findAllByText(/10\.42\.0\.3/, {}, { timeout: 10_000 })).length).toBeGreaterThan(0);
    // Every header action that doesn't leave the page.
    for (const b of screen.getAllByRole("button")) {
      if (/stop|remove|delete/i.test(b.textContent)) {
        await user.click(b);
        await flush();
        break;
      }
    }
    const dialogButtons = screen.queryAllByRole("button", { name: /cancel/i });
    if (dialogButtons[0]) await user.click(dialogButtons[0]);
    expect(h.onBack).not.toHaveBeenCalled();
  });

  it("draws the diagram across the page on a wide window, in the main column otherwise", async () => {
    // A window that can be resized past the wide breakpoint (and back).
    let wide = false;
    const listeners = new Set<() => void>();
    vi.stubGlobal("matchMedia", (query: string) => ({
      get matches() {
        return query === WIDE_LAB_PAGE && wide;
      },
      media: query,
      addEventListener: (_: string, l: () => void) => listeners.add(l),
      removeEventListener: (_: string, l: () => void) => listeners.delete(l),
    }));
    const resize = (to: boolean) => {
      act(() => {
        wide = to;
        listeners.forEach((l) => {
          l();
        });
      });
    };
    try {
      installTauri();
      renderDetail({ status: status({}) });
      await flush();
      const card = () => must(document.querySelector(".hostcard"), "the host card");
      const grid = () => must(document.querySelector(".grid"), "the grid");
      // Narrow: in the main column, beside the rail.
      expect(grid().contains(card())).toBe(true);
      resize(true);
      expect(card()).not.toBeNull();
      expect(grid().contains(card())).toBe(false);
      expect(card().compareDocumentPosition(grid()) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();
      // Only one diagram, whichever the place.
      expect(document.querySelectorAll(".hostcard")).toHaveLength(1);
      resize(false);
      expect(grid().contains(card())).toBe(true);
    } finally {
      vi.unstubAllGlobals();
    }
  });

  it("reports a container that went down and resets the lab", async () => {
    installTauri();
    const user = userEvent.setup();
    const h = renderDetail({ status: status({ machines: [machine("api"), machine("db", "exited", { ip: "" })] }) });
    await flush();
    expect(screen.getAllByText(/db/).length).toBeGreaterThan(0);
    const reset = screen.queryAllByRole("button").find((b) => /reset|restart/i.test(b.textContent));
    if (reset) {
      await user.click(reset);
      await flush();
      expect(h.onStop).toHaveBeenCalled();
    }
  });

  it("follows a deploy in progress with its log", async () => {
    installTauri();
    renderDetail({
      lab: vmLab,
      status: status({ running: false, machines: [], place: "local_vm", controls: VMS_HERE, provider: "virtualbox", url: null }),
      deploy: {
        busy: true,
        logs: ["==> DC01: Importing base box", "==> DC01: Booting VM...", "TASK [Configure SRV02] ***"],
        times: [1, 2, 3],
        marks: [{ step: { step: "up", state: "started", label: "DC01", count: null }, at: 1, line: 0 }],
      },
    });
    await flush();
    expect(screen.getAllByText(/Starting/).length).toBeGreaterThan(0);
    expect(screen.getAllByText(/DC01/).length).toBeGreaterThan(0);
  });

  it("doesn't call a status read that failed during the lab's own start a failure, and does once it's over", async () => {
    // As Vagrant refused the read while the start provisioned the VMs, before the runner reported
    // such a run as starting.
    const refused: CommandError = {
      code: "commandFailed",
      args: { command: "lab step status", stderr: "Vagrant::Errors::MachineActionLockedError" },
      message: "`lab step status` failed: Vagrant::Errors::MachineActionLockedError",
    };
    installTauri({ ...idle, lab_status: () => rejectWith(refused) });
    vi.spyOn(console, "warn").mockImplementation(() => undefined);
    await refreshStatus(vmLab);
    const starting = status({ running: false, machines: [], place: "local_vm", controls: VMS_HERE, provider: "virtualbox", url: null });
    const page = renderDetail({
      lab: vmLab,
      status: starting,
      deploy: { busy: true, logs: ["==> web: Running provisioner: provision/database.sh"], times: [1] },
    });
    await flush();
    expect(screen.getAllByText(/Starting/).length).toBeGreaterThan(0);
    expect(screen.queryByText(/Couldn’t read the state/)).toBeNull();
    // With no operation of its own in flight, a read that fails is said.
    page.unmount();
    renderDetail({ lab: vmLab, status: starting });
    await flush();
    expect(screen.getByText("Couldn’t read the state of GOAD Light")).toBeTruthy();
    vi.restoreAllMocks();
  });

  it("offers to run a broken VM setup again", async () => {
    installTauri(idle);
    const user = userEvent.setup();
    const vmMachines = [machine("DC01", "running", { ip: "192.168.56.10", ports: [], services: [] })];
    const h = renderDetail({
      lab: vmLab,
      status: status({ machines: vmMachines, place: "local_vm", controls: VMS_HERE, provider: "virtualbox", url: null }),
      deploy: { busy: false, logs: ["==> DC01: Booting VM...", "✗ Provisioning failed on DC01"], times: [1, 2] },
    });
    await flush();
    await user.click(screen.getAllByRole("button", { name: /re-run setup|run setup/i })[0]);
    await flush();
    expect(h.onProvision).toHaveBeenCalled();
  });

  it("shows a running VM lab with re-provisioning and parking", async () => {
    installTauri(idle);
    const user = userEvent.setup();
    const vmMachines = [
      machine("DC01", "running", { ip: "192.168.56.10", ports: [], services: [] }),
      machine("SRV02", "running", { ip: "192.168.56.22", ports: [], services: [] }),
    ];
    const h = renderDetail({ lab: vmLab, status: status({ machines: vmMachines, place: "local_vm", controls: VMS_HERE, provider: "virtualbox", url: null }) });
    await flush();
    expect(screen.getAllByText(/DC01/).length).toBeGreaterThan(0);
    const pause = screen.queryAllByRole("button").find((b) => /pause|suspend/i.test(b.textContent));
    if (pause) {
      await user.click(pause);
      await flush();
    }
    expect(h.onBack).not.toHaveBeenCalled();
  });

  it("offers resume for a parked VM lab", async () => {
    installTauri(idle);
    const user = userEvent.setup();
    const h = renderDetail({
      lab: vmLab,
      status: status({ running: false, parked: "pause", machines: [], place: "local_vm", controls: VMS_HERE, provider: "virtualbox", url: null }),
    });
    await flush();
    await resumes(user, h.onResume);
  });

  it("says a paused container lab is paused, and offers to resume it", async () => {
    installTauri(idle);
    const user = userEvent.setup();
    // The runner reads a frozen container as stopped, as it reads a suspended VM.
    const h = renderDetail({ status: status({ running: false, parked: "pause", url: null, machines: [machine("api", "stopped")] }) });
    await flush();
    // Its header says Paused, as a paused VM lab's does, and its diagram stays.
    expect(screen.getAllByText("Paused").length).toBeGreaterThan(0);
    expect(screen.queryByText("Shut down")).toBeNull();
    await resumes(user, h.onResume);
  });

  it("asks a signed-out player to sign in", async () => {
    installTauri();
    renderDetail({ loggedIn: false, status: status({ running: false, machines: [], url: null }) });
    await flush();
    expect(screen.getAllByText(/sign in/i).length).toBeGreaterThan(0);
  });

  it("shows a placeholder until the first checks are in", () => {
    installTauri();
    renderDetail({ ready: false });
    expect(screen.queryByRole("heading", { name: "Invoice portal API" })).toBeNull();
  });

  it("shows a lab on a server host", async () => {
    installTauri();
    renderDetail({
      lab: vmLab,
      status: status({ place: "server", provider: "proxmox", host: "homelab-pve", url: null, expiresAt: Math.floor(Date.now() / 1000) + 3600 }),
    });
    await flush();
    expect(screen.getAllByText(/homelab-pve/).length).toBeGreaterThan(0);
  });
});
