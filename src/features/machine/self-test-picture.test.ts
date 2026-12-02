import { describe, expect, it } from "vitest";
import { testPicture } from "@/features/machine/self-test-picture";
import type { SelfTestEvent } from "@/lib/tauri";

const at = (step: string, state: SelfTestEvent["state"]) => ({ [step]: { step, state, label: step, detail: "" } as SelfTestEvent });
const states = (kind: "docker" | "vm", events: Partial<Record<string, SelfTestEvent>>) =>
  testPicture(kind, events, kind === "vm" ? ["vm"] : ["a", "b"], "test").machines.map((m) => m.state);

describe("testPicture", () => {
  it("draws the VM test as one machine, the container test as two, on the test's network", () => {
    const vm = testPicture("vm", {}, ["test-vm"], "test");
    expect(vm.machines.map((m) => [m.name, m.interfaces])).toEqual([["test-vm", [{ network: "test", ip: "" }]]]);
    expect(vm.networks).toEqual([{ name: "test", subnet: "", internal: false }]);
    expect(testPicture("docker", {}, ["a", "b"], "test").machines).toHaveLength(2);
  });

  it("follows the run: not there, starting, running, then gone once cleaned up", () => {
    expect(states("vm", {})).toEqual(["created"]);
    expect(states("vm", at("boot", "running"))).toEqual(["starting"]);
    expect(states("vm", at("boot", "ok"))).toEqual(["running"]);
    expect(states("vm", { ...at("boot", "ok"), ...at("cleanup", "ok") })).toEqual(["exited"]);
    expect(states("docker", at("start", "ok"))).toEqual(["running", "running"]);
  });

  it("a machine that failed to start isn't drawn as running", () => {
    expect(states("vm", at("boot", "fail"))).toEqual(["exited"]);
  });
});
