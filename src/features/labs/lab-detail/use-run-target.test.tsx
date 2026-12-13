// @vitest-environment jsdom
import { act, renderHook } from "@testing-library/react";
import { beforeEach, describe, expect, it } from "vitest";
import { useRunTarget } from "@/features/labs/lab-detail/use-run-target";
import type { LabRuntimeInfo } from "@/features/labs/use-labs";
import { getDockerEngine, getLocalVmForm, getPortMode, getVmProvider, setLocalVmForm, setPortMode, setVmProvider } from "@/lib/settings";
import type { DockerEngine, LabRunOptions, LabRunPath, Provider } from "@/lib/tauri";
import { installTauri } from "@/test/tauri";
import { flush } from "@/test/ui";

// The launch picker's steps: a remembered choice skips its step, Back walks to the step before,
// and "Don't ask again" saves what the path chose.

const path = (_target: string, provider: Provider): LabRunPath => ({ provider });
/** A dual-form lab's run options here: Docker, and one VM per machine on VirtualBox and QEMU. */
const options: LabRunOptions = {
  docker: path("compose", "virtualbox"),
  vms: [path("vagrant", "virtualbox"), path("vagrant", "qemu")],
  servers: [],
  cloudDocker: [],
  cloudVm: [],
  cloudContainer: [],
  cloudServices: [],
  refused: [],
  emulated: false,
  portsFixed: false,
};
const source = { repository: "CyberCTF/lab", commit: "0123456789abcdef0123456789abcdef01234567" };
const dualForm: LabRuntimeInfo = { runtime: "DOCKER", architectures: [], providers: ["virtualbox", "qemu"], docker: true, vm: true, ...source };
const ready: Provider[] = ["virtualbox", "qemu"];

async function picker(engines: DockerEngine[] = [], over: Partial<LabRunOptions> = {}) {
  installTauri({ lab_run_options: () => ({ ...options, ...over }) });
  const hook = renderHook(() => useRunTarget({ id: "lab-t", runtime: dualForm }, ready, engines.at(0) ?? null, engines));
  await act(() => flush());
  return hook.result;
}

beforeEach(() => {
  localStorage.clear();
});

describe("useRunTarget's steps", () => {
  it("offers a container lab one VM form here, one VM per machine, then asks its hypervisor; Back returns to the places", async () => {
    const run = await picker();
    expect(run.current.vmForms).toEqual([{ kind: "local-vms", provider: "virtualbox" }]);
    act(() => {
      run.current.steps.pickPlatform({ kind: "vm" });
    });
    expect(run.current.steps.step).toBe("hypervisor");
    expect(run.current.steps.isLastStep).toBe(true);
    expect(run.current.runOn.kind).toBe("local-vms");
    act(() => {
      run.current.steps.back();
    });
    expect(run.current.steps.step).toBe("platform");
  });

  it("skips the hypervisor step for the one Settings remembers", async () => {
    setVmProvider("qemu");
    const run = await picker();
    act(() => {
      run.current.steps.pickPlatform({ kind: "vm" });
    });
    expect(run.current.steps.step).toBe("platform");
    expect(run.current.runOn).toEqual({ kind: "local-vms", provider: "qemu" });
  });

  it("remembers a VM per machine, the one VM form there is", async () => {
    expect(getLocalVmForm()).toBeNull();
    setLocalVmForm("vms");
    const run = await picker();
    act(() => {
      run.current.steps.pickPlatform({ kind: "vm" });
    });
    expect(run.current.steps.step).toBe("hypervisor");
    expect(run.current.runOn.kind).toBe("local-vms");
  });

  it("asks for the ports after the engine, unless they are remembered: the engine step ends the path then", async () => {
    const run = await picker(["docker-desktop", "orbstack"]);
    act(() => {
      run.current.steps.pickPlatform({ kind: "containers" });
    });
    expect(run.current.steps.step).toBe("engine");
    expect(run.current.steps.isLastStep).toBe(false);
    act(() => {
      run.current.steps.pickEngine("orbstack");
    });
    expect(run.current.steps.step).toBe("ports");

    setPortMode("default");
    const remembered = await picker(["docker-desktop", "orbstack"]);
    act(() => {
      remembered.current.steps.pickPlatform({ kind: "containers" });
    });
    expect(remembered.current.steps.isLastStep).toBe(true);
    act(() => {
      remembered.current.steps.pickEngine("orbstack");
    });
    expect(remembered.current.steps.step).toBe("engine");
  });
});

describe("useRunTarget, a lab whose every published port is fixed", () => {
  it("has no ports step: the engine (or the place) ends the path, and no ports are sent or saved", async () => {
    const run = await picker(["docker-desktop", "orbstack"], { portsFixed: true });
    act(() => {
      run.current.steps.pickPlatform({ kind: "containers" });
    });
    expect(run.current.steps.isLastStep).toBe(true);
    act(() => {
      run.current.steps.pickEngine("orbstack");
      run.current.setPorts("default");
      run.current.dontAskAgain.set(true);
    });
    expect(run.current.steps.step).toBe("engine");
    expect(run.current.chosen()).toEqual({ kind: "local", ports: undefined, engine: "orbstack" });
    act(() => {
      run.current.dontAskAgain.commit();
    });
    expect(getPortMode()).toBeNull();
    expect(getDockerEngine()).toBe("orbstack");
  });
});

describe("useRunTarget's Don't ask again", () => {
  it("saves the container path's ports and engine on Start, only when checked", async () => {
    const run = await picker(["docker-desktop", "orbstack"]);
    act(() => {
      run.current.steps.pickPlatform({ kind: "containers" });
      run.current.steps.pickEngine("orbstack");
      run.current.setPorts("default");
    });
    act(() => {
      run.current.dontAskAgain.commit();
    });
    expect(getPortMode()).toBeNull();
    act(() => {
      run.current.dontAskAgain.set(true);
    });
    act(() => {
      run.current.dontAskAgain.commit();
    });
    expect(getPortMode()).toBe("default");
    expect(getDockerEngine()).toBe("orbstack");
  });

  it("saves the VM path's form, and its hypervisor when there was one to choose", async () => {
    const run = await picker();
    act(() => {
      run.current.steps.pickPlatform({ kind: "vm" });
    });
    act(() => {
      run.current.steps.pickHypervisor("qemu");
      run.current.dontAskAgain.set(true);
    });
    act(() => {
      run.current.dontAskAgain.commit();
    });
    expect(getLocalVmForm()).toBe("vms");
    expect(getVmProvider()).toBe("qemu");
  });
});
