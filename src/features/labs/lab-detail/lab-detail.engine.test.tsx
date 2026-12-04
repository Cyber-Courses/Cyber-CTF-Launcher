// @vitest-environment jsdom
import { screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";
import { startableEngine } from "@/features/labs/lab-detail/start-engine-button";
import type { Lab } from "@/features/labs/use-labs";
import { renderLabPage } from "@/features/labs/lab-detail/lab-detail-test-kit";
import { setupShape } from "@/features/machine/machine-test-kit";
import { installTauri, rejectWith } from "@/test/tauri";
import { refreshStatus } from "@/features/labs/lab-store";
import { button, flush } from "@/test/ui";
import { must } from "@/components/test-support";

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

  it("says how the start goes under the header, not in it", async () => {
    installTauri({ ...noServers, docker_start_engine: () => new Promise(() => undefined) });
    const user = userEvent.setup();
    renderLabPage(lab, { dockerRunning: false, readyVms: [], startableEngine: "docker-desktop" });
    await flush(30);
    await user.click(button(/start docker desktop/i));
    await flush();
    const note = screen.getByTestId("install-hint");
    expect(note.textContent).toMatch(/Starting Docker Desktop/);
    expect(note.closest("header")).toBeNull();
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

  // Regression: with somewhere else to run it, Start asked where, and Container (its engine
  // stopped) started the lab at once, which failed on `docker info`.
  it("starts the engine first when Container is picked while it is stopped, then the lab", async () => {
    // The dev mock's servers: Start asks where.
    const calls = installTauri({ busy_labs: () => [], active_operations: () => [] });
    const user = userEvent.setup();
    const { onStart } = renderLabPage(lab, { dockerRunning: false, readyVms: [], startableEngine: "docker-desktop" });
    await flush(30);
    await user.click(must(startLab()));
    await flush(10);
    await user.click(screen.getByRole("radio", { name: /container/i }));
    await user.click(button(/^\s*start$/i));
    await flush();
    expect(calls.find((c) => c.cmd === "docker_start_engine")?.args).toMatchObject({ engine: "docker-desktop" });
    expect(onStart).toHaveBeenCalledWith(expect.objectContaining({ kind: "local" }));
  });

  it("doesn't start the lab when its engine's start failed", async () => {
    installTauri({ busy_labs: () => [], active_operations: () => [], docker_start_engine: () => rejectWith("it didn't start") });
    const user = userEvent.setup();
    const { onStart } = renderLabPage(lab, { dockerRunning: false, readyVms: [], startableEngine: "docker-desktop" });
    await flush(30);
    await user.click(must(startLab()));
    await flush(10);
    await user.click(screen.getByRole("radio", { name: /container/i }));
    await user.click(button(/^\s*start$/i));
    await flush();
    expect(onStart).not.toHaveBeenCalled();
  });

  it("says nothing failed when the read only found Docker down: the header offers to start it", async () => {
    vi.spyOn(console, "warn").mockImplementation(() => undefined);
    installTauri({ ...noServers, lab_status: () => rejectWith({ code: "dockerNotRunning", message: "Docker isn't running" }) });
    await refreshStatus(lab);
    renderLabPage(lab, { dockerRunning: false, readyVms: [], startableEngine: "docker-desktop" });
    await flush(30);
    expect(screen.queryByText(/Couldn’t read the state/)).toBeNull();
    expect(button(/start docker desktop/i)).toBeTruthy();
  });

  it("starts the engine the core's plan starts: its own, else the first installed one", () => {
    expect(startableEngine(setupShape("windowsDockerStopped"))).toBe("docker-desktop");
    const none = setupShape("bareWindows");
    expect(startableEngine(none)).toBeNull();
  });
});
