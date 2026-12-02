// @vitest-environment jsdom
import { renderHook } from "@testing-library/react";
import { describe, expect, it } from "vitest";
import { useLabTools } from "@/features/labs/lab-detail/use-lab-tools";
import { installTauri } from "@/test/tauri";
import { flush } from "@/test/ui";

describe("useLabTools", () => {
  it("asks in the lab's declared runtime, the backend reading the form it was started in", async () => {
    const tool = { name: "shell", image: null, addresses: [{ network: "lab", ip: "10.30.0.252" }], publish: null };
    const calls = installTauri({ lab_tools: () => [tool] });
    const { result } = renderHook(() => useLabTools("dual", true, "DOCKER"));
    await flush();
    expect(calls.find((c) => c.cmd === "lab_tools")?.args).toEqual({ id: "dual", runtime: "DOCKER" });
    expect(result.current).toEqual([tool]);
  });

  it("reads nothing while the lab is down", async () => {
    const calls = installTauri({ lab_tools: () => [] });
    renderHook(() => useLabTools("dual", false, "VM"));
    await flush();
    expect(calls.some((c) => c.cmd === "lab_tools")).toBe(false);
  });
  it("never shows another lab's tools, and keeps a lab's across a stop and a start", async () => {
    const tool = (name: string) => ({ name, image: null, addresses: [], publish: null });
    let slow = false;
    installTauri({ lab_tools: (a) => (slow ? new Promise(() => {}) : [tool(String(a?.id))]) });
    const { result, rerender } = renderHook(({ id, running }) => useLabTools(id, running, "DOCKER"), { initialProps: { id: "a", running: true } });
    await flush();
    expect(result.current).toEqual([tool("a")]);
    slow = true;
    rerender({ id: "b", running: true });
    await flush();
    expect(result.current).toEqual([]);
    rerender({ id: "a", running: false });
    rerender({ id: "a", running: true });
    await flush();
    expect(result.current).toEqual([tool("a")]);
  });
});
