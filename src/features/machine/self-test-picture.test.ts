import { describe, expect, it } from "vitest";
import { testPicture } from "@/features/machine/self-test-picture";
import type { SelfTestEvent } from "@/lib/tauri";

const at = (step: string, state: SelfTestEvent["state"]) => ({ [step]: { step, state, label: step, detail: "" } as SelfTestEvent });
const states = (kind: "docker" | "vm", events: Partial<Record<string, SelfTestEvent>>) =>
  testPicture(kind, events, kind === "vm" ? ["vm"] : ["a", "b"], "test").machines.map((m) => m.state);

describe("testPicture", () => {
  it("draws the VM test as one machine, the container test as two, on the test's network", () => {
    const vm = testPicture("vm", at("boot", "running"), ["test-vm"], "test");
    expect(vm.machines.map((m) => [m.name, m.interfaces])).toEqual([["test-vm", [{ network: "test", ip: "" }]]]);
    expect(vm.networks).toEqual([{ name: "test", subnet: "", internal: false }]);
    expect(testPicture("docker", at("start", "running"), ["a", "b"], "test").machines).toHaveLength(2);
  });

  it("builds itself as the run goes: the network alone until the step that makes the machines", () => {
    const before = testPicture("docker", { ...at("engine", "ok"), ...at("pull", "running") }, ["a", "b"], "test");
    expect(before.machines).toEqual([]);
    expect(before.networks).toEqual([{ name: "test", subnet: "", internal: false }]);
    expect(testPicture("vm", at("box", "ok"), ["vm"], "test").machines).toEqual([]);
  });

  it("follows the run: starting, running, off while cleaned up, then gone again", () => {
    expect(states("vm", at("boot", "running"))).toEqual(["starting"]);
    expect(states("vm", at("boot", "ok"))).toEqual(["running"]);
    expect(states("vm", { ...at("boot", "ok"), ...at("cleanup", "running") })).toEqual(["exited"]);
    expect(states("vm", { ...at("boot", "ok"), ...at("cleanup", "ok") })).toEqual([]);
    expect(states("docker", { ...at("start", "ok"), ...at("cleanup", "ok") })).toEqual([]);
    expect(states("docker", at("start", "ok"))).toEqual(["running", "running"]);
  });

  it("a machine that failed to start isn't drawn as running", () => {
    expect(states("vm", at("boot", "fail"))).toEqual(["exited"]);
  });
});
