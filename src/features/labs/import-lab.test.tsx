// @vitest-environment jsdom
import { screen } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { importThroughButton } from "@/features/labs/import-lab-test-kit";
import { runOptions } from "@/lib/dev-mock/labs";
import type { LocalLab, Runtime } from "@/lib/tauri";
import { installTauri, rejects, type Handler } from "@/test/tauri";
import { flush } from "@/test/ui";

// Importing a lab from a folder: it runs as its spec says, where the player picks when there is a
// choice. The failures are in lab-failures.test.tsx.

const FOLDER = "/labs/ad";
vi.mock("@tauri-apps/plugin-dialog", () => ({ open: () => Promise.resolve("/labs/ad") }));

const folderLab = (runtime: Runtime): LocalLab => ({ id: "local-ad", name: "ad", runtime, options: runOptions(runtime), place: null });
const noHosts = () => ({ default: null, hosts: [] });

/** Picks the folder through the Import button, the backend answering as `over` says. */
async function importLab(over: Record<string, Handler>) {
  const calls = installTauri(over);
  const user = await importThroughButton();
  return { user, launched: () => calls.filter((c) => c.cmd === "lab_launch_local").map((c) => c.args) };
}

beforeEach(() => {
  localStorage.clear();
});

describe("importing a lab from a folder", () => {
  it("asks where a lab of VMs runs, and imports it on the server picked", async () => {
    const { user, launched } = await importLab({ lab_local: () => folderLab("VM") });
    expect(launched()).toEqual([]);
    const dialog = screen.getByRole("dialog");
    expect(dialog.textContent).toContain("Where should it run?");
    expect(dialog.textContent).not.toContain("Container");
    await user.click(screen.getByRole("radio", { name: /proxmox|pve/i }));
    await user.click(screen.getByRole("button", { name: "Start" }));
    await flush();
    expect(launched()).toMatchObject([{ path: FOLDER, choice: { here: false, host: "pve" } }]);
  });

  it("imports nothing when the question is closed", async () => {
    const { user, launched } = await importLab({ lab_local: () => folderLab("VM") });
    await user.click(screen.getByRole("button", { name: "Cancel" }));
    await flush();
    expect(launched()).toEqual([]);
    expect(screen.getByRole("button", { name: /Import a lab/ }).hasAttribute("disabled")).toBe(false);
  });

  it("imports a lab of containers at once when there is nowhere else to run it", async () => {
    const { launched } = await importLab({ lab_local: () => folderLab("DOCKER"), server_list: noHosts });
    expect(screen.queryByRole("dialog")).toBeNull();
    expect(launched()).toMatchObject([{ path: FOLDER, choice: { here: true, host: null, provider: null } }]);
  });

  it("says why a folder can't be imported, and starts nothing", async () => {
    const { launched } = await importLab({ lab_local: rejects({ code: "other", message: "no isoloom.yml in /labs/ad" }) });
    expect(screen.getByRole("alert").textContent).toContain("no isoloom.yml");
    expect(launched()).toEqual([]);
  });
});
