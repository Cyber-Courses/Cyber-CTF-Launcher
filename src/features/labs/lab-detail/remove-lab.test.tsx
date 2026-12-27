// @vitest-environment jsdom
import { screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, describe, expect, it, vi } from "vitest";
import { importedLab } from "@/features/labs/imported-labs";
import { renderLabPage } from "@/features/labs/lab-detail/lab-detail-test-kit";
import { containerMachine, labStatus, testLab, upStatus } from "@/features/labs/labs-test-kit";
import { getLastRun, setLastRun } from "@/features/labs/runs/last-run";
import type { LabStatus } from "@/lib/tauri";
import { TOAST_EVENT, type Toast } from "@/lib/toast";
import { answersDialog, commands, dialogsAsked, installTauri, rejects, type Handler } from "@/test/tauri";
import { flush } from "@/test/ui";

// Delete, on the page of an imported lab that isn't up: the app's copy of the lab and what it
// keeps for it go, once asked; the player lands back on the list, told. A lab that is up has the
// header's own Delete, which takes its machines first; a catalogue lab that isn't up has none:
// its files here are the app's business.

const supplier = importedLab({
  id: "local-supplier-portal",
  name: "supplier-portal",
  runtime: "DOCKER",
  metadata: { title: "Supplier portal", description: null, category: null, difficulty: null, capabilities: [], launchMinutes: null },
  objectives: null,
  problems: [],
});

const running: LabStatus = upStatus([containerMachine("api")], { url: "http://127.0.0.1:8080" });

/** The toasts shown meanwhile. */
const toasts: Toast[] = [];
const onToast = (e: Event) => toasts.push((e as CustomEvent<Toast>).detail);
window.addEventListener(TOAST_EVENT, onToast);
afterEach(() => {
  toasts.length = 0;
});

/** The page of `lab` in `status`, its first reads in, with `overrides` of the core's answers. */
async function openPage(lab = supplier, status: LabStatus = labStatus(), overrides: Partial<Record<string, Handler>> = {}) {
  const calls = installTauri({ lab_status: () => status, busy_labs: () => [], active_operations: () => [], lab_remove: () => ({ left: [] }), ...overrides });
  const page = renderLabPage(lab, { status, loggedIn: true });
  await flush(40);
  return { calls, page };
}

const removeButton = () => screen.getByRole("button", { name: /^delete$/i });

describe("Remove lab", () => {
  it("is offered for a stopped imported lab, asks first naming the lab and keeping its folder, then lands back on the list", async () => {
    setLastRun(supplier.id);
    const { calls, page } = await openPage();
    expect((removeButton() as HTMLButtonElement).disabled).toBe(false);

    await userEvent.click(removeButton());
    await flush();

    const [asked] = dialogsAsked(calls);
    expect(asked.title).toBe("Remove Supplier portal from this computer?");
    expect(asked.message).toMatch(/deletes its copy of the lab.*run records, generated files and deploy logs/);
    expect(asked.message).toMatch(/The folder you imported it from is kept as it is\./);
    expect(calls.find((c) => c.cmd === "plugin:dialog|message")?.args?.buttons).toEqual({ OkCancelCustom: ["Delete", "Cancel"] });
    expect(calls.filter((c) => c.cmd === "lab_remove").map((c) => c.args)).toEqual([{ id: "local-supplier-portal" }]);
    // Back on the list, told; the imported labs read again (its row goes), its recency forgotten.
    expect(page.onBack).toHaveBeenCalledTimes(1);
    expect(toasts.map((t) => [t.title, t.body, t.tone])).toEqual([["Supplier portal removed", "The folder you imported it from is untouched.", "ok"]]);
    expect(commands(calls)).toContain("imported_labs");
    expect(getLastRun(supplier.id)).toBeNull();
    expect(commands(calls)).not.toContain("lab_installed");
  });

  it("does nothing on Cancel", async () => {
    const { calls, page } = await openPage(supplier, labStatus(), { "plugin:dialog|message": answersDialog(false) });
    await userEvent.click(removeButton());
    await flush();
    expect(dialogsAsked(calls)).toHaveLength(1);
    expect(commands(calls)).not.toContain("lab_remove");
    expect(page.onBack).not.toHaveBeenCalled();
  });

  it("is not offered while the lab runs, is parked, deploys or left machines: only the header's own Delete, where it has one", async () => {
    const cases: [string, LabStatus, Partial<Record<string, Handler>>, number][] = [
      ["running", running, {}, 1],
      ["parked", labStatus({ parked: "shutdown", machines: [containerMachine("api", "exited")] }), {}, 1],
      ["interrupted", labStatus({ machines: [containerMachine("api", "exited")] }), {}, 0],
      [
        "deploying",
        labStatus(),
        {
          busy_labs: () => [supplier.id],
          active_operations: () => [{ labId: supplier.id, op: "launch", machine: null, deploying: true, step: null }],
        },
        0,
      ],
    ];
    for (const [what, status, overrides, deletes] of cases) {
      const { calls, page } = await openPage(supplier, status, overrides);
      expect(screen.queryAllByRole("button", { name: /^delete$/i }), what).toHaveLength(deletes);
      expect(commands(calls), what).not.toContain("lab_remove");
      page.unmount();
    }
  });

  it("says a partial removal in a dialog naming what stayed, and still lands back on the list", async () => {
    const left = [{ path: "/data/runs/cyberctf-local-supplier-portal", error: "Resource busy (os error 16)" }];
    const { calls, page } = await openPage(supplier, labStatus(), { lab_remove: () => ({ left }) });
    await userEvent.click(removeButton());
    await flush();
    const [, said] = dialogsAsked(calls);
    expect(said.title).toBe("Supplier portal removed, but some files stayed");
    expect(said.message).toMatch(/delete them by hand:\n\n\/data\/runs\/cyberctf-local-supplier-portal: Resource busy \(os error 16\)$/);
    expect(toasts).toEqual([]);
    expect(page.onBack).toHaveBeenCalledTimes(1);
  });

  it("stays on the page and says why when the core refuses", async () => {
    const { page } = await openPage(supplier, labStatus(), {
      lab_remove: rejects({
        code: "labRunningHere",
        message: "This lab is still running on this machine (or its machines are still there). Stop it, then try again.",
      }),
    });
    document.hasFocus = () => true;
    await userEvent.click(removeButton());
    await flush();
    expect(page.onBack).not.toHaveBeenCalled();
    expect(toasts.map((t) => [t.title, t.tone])).toEqual([["Couldn't remove the lab", "fail"]]);
    expect(toasts[0].body).toMatch(/still running on this machine/);
    expect((removeButton() as HTMLButtonElement).disabled).toBe(false);
  });

  it("closes an imported lab's page once a running lab's Delete took its files, and stays when it didn't get to them", async () => {
    for (const [reached, backs] of [
      [true, 1],
      [false, 0],
    ] as const) {
      const onDelete = vi.fn(() => Promise.resolve(reached));
      installTauri({ lab_status: () => running, busy_labs: () => [], active_operations: () => [] });
      const page = renderLabPage(supplier, { status: running, loggedIn: true, onDelete });
      await flush(40);
      await userEvent.click(removeButton());
      await flush();
      expect(onDelete).toHaveBeenCalledTimes(1);
      expect(page.onBack, String(reached)).toHaveBeenCalledTimes(backs);
      page.unmount();
    }
  });

  it("isn't offered for a catalogue lab that isn't up, whose files here are never the player's to mind", async () => {
    const { calls } = await openPage(testLab("lab-s3", { title: "Leaky bucket" }), labStatus(), { lab_installed: () => true });
    expect(screen.queryByRole("button", { name: /^delete$/i })).toBeNull();
    expect(screen.queryByText("On this computer")).toBeNull();
    expect(commands(calls)).not.toContain("lab_installed");
  });
});
