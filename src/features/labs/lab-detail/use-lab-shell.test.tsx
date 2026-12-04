// @vitest-environment jsdom
import { act, renderHook } from "@testing-library/react";
import { afterEach, describe, expect, it } from "vitest";
import { useLabShell } from "@/features/labs/lab-detail/use-lab-shell";
import { setAttackShellSystem } from "@/lib/settings";
import { installTauri, rejectWith } from "@/test/tauri";
import { flush } from "@/test/ui";

// Where the attack box's shell opens: the app's own shell window unless Settings say the
// system's terminal.

describe("the attack box's shell", () => {
  afterEach(() => {
    setAttackShellSystem(false);
  });

  it("opens in the app's shell window by default", async () => {
    const calls = installTauri();
    const { result } = renderHook(() => useLabShell("lab-web", "Web", "DOCKER"));
    act(() => {
      result.current.open();
    });
    await flush();
    expect(calls.find((c) => c.cmd === "terminal_window")?.args).toEqual({ id: "lab-web", runtime: "DOCKER", title: "Web" });
    expect(calls.some((c) => c.cmd === "lab_attack_shell")).toBe(false);
  });

  it("opens in the system's terminal when Settings say so, and says why it couldn't", async () => {
    const calls = installTauri({ lab_attack_shell: () => rejectWith("couldn't open a terminal") });
    setAttackShellSystem(true);
    const { result } = renderHook(() => useLabShell("lab-goad", "GOAD", "VM"));
    act(() => {
      result.current.open();
    });
    await flush();
    expect(calls.find((c) => c.cmd === "lab_attack_shell")?.args).toEqual({ id: "lab-goad", runtime: "VM" });
    expect(calls.some((c) => c.cmd === "terminal_window")).toBe(false);
    expect(result.current.error).toBe("couldn't open a terminal");
  });
});
