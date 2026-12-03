// @vitest-environment jsdom
import { screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";
import { startableEngine } from "@/features/labs/lab-detail/start-engine-button";
import type { Lab } from "@/features/labs/use-labs";
import { renderLabPage } from "@/features/labs/lab-detail/lab-detail-test-kit";
import { setupShape } from "@/features/machine/machine-test-kit";
import { installTauri } from "@/test/tauri";
import { button, flush } from "@/test/ui";

// A container lab that can only run here while no engine answers: the header offers the engine's
// start (or its setup) instead of a Start lab that would fail at once.

const lab: Lab = {
  id: "lab-invoice",
  slug: "invoice-portal-api",
  title: "Invoice portal API",
  description: "A billing portal exposes a REST API guarded by a static key.",
  question: null,
  difficulty: 1,
  category: "Web",
  runtime: { runtime: "DOCKER", architectures: ["x86_64"], providers: [] },
  skills: [],
};

/** No server saved: containers here are the lab's only place. */
const noServers = { server_list: () => ({ default: null, hosts: [] }), busy_labs: () => [], active_operations: () => [] };
const startLab = () => screen.queryByRole("button", { name: /start lab/i });

describe("a container lab while no engine answers", () => {
  it("offers to start the installed engine instead of the lab, then reads the machine again", async () => {
    const calls = installTauri(noServers);
    const onRecheck = vi.fn();
    const user = userEvent.setup();
    renderLabPage(lab, { dockerRunning: false, readyVms: [], startableEngine: "docker-desktop", onRecheck });
    await flush(30);
    expect(startLab()).toBeNull();
    await user.click(button(/start docker desktop/i));
    await flush();
    expect(calls.find((c) => c.cmd === "docker_start_engine")?.args).toMatchObject({ engine: "docker-desktop" });
    expect(onRecheck).toHaveBeenCalledOnce();
  });

  it("opens the engine's setup when no engine is installed", async () => {
    const calls = installTauri(noServers);
    const user = userEvent.setup();
    renderLabPage(lab, { dockerRunning: false, readyVms: [], startableEngine: null });
    await flush(30);
    expect(startLab()).toBeNull();
    await user.click(button(/set up a container engine/i));
    await flush();
    expect(calls.find((c) => c.cmd === "machine_open_setup")?.args).toMatchObject({ step: "docker" });
  });

  it("keeps Start lab while the engine answers, or with a server to run it on", async () => {
    installTauri(noServers);
    const first = renderLabPage(lab, { readyVms: [], startableEngine: "docker-desktop" });
    await flush(30);
    expect(startLab()).toBeTruthy();
    first.unmount();
    // The dev mock's servers: Start asks where, and a server needs no engine here.
    installTauri({ busy_labs: () => [], active_operations: () => [] });
    renderLabPage(lab, { dockerRunning: false, readyVms: [], startableEngine: "docker-desktop" });
    await flush(30);
    expect(startLab()).toBeTruthy();
  });

  it("starts the engine the core's plan starts: its own, else the first installed one", () => {
    expect(startableEngine(setupShape("windowsDockerStopped"))).toBe("docker-desktop");
    const none = setupShape("bareWindows");
    expect(startableEngine(none)).toBeNull();
  });
});
