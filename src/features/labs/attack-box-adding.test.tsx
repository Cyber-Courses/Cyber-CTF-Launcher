// @vitest-environment jsdom
import { render, renderHook, screen } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";
import { AttackBoxPanel } from "@/features/labs/attack-box-panel";
import { useAttackBox, type AttackBox } from "@/features/labs/use-attack-box";
import type { AttackStatus } from "@/lib/tauri";
import { installTauri } from "@/test/tauri";
import { flush } from "@/test/ui";

const up: AttackStatus = {
  reachable: true,
  added: true,
  running: true,
  ip: "10.41.0.249",
  labNetwork: "default",
  networks: [],
  defaultNetwork: "default",
  vm: false,
  machine: "attackbox",
  console: null,
};

const box = (): AttackBox => ({
  status: up,
  busy: false,
  log: [],
  start: async () => {},
  stop: async () => {},
  vm: false,
  name: "kalilinux/kali-rolling",
  networks: [],
  network: null,
  defaultNetwork: "default",
  setNetwork: () => {},
  signIn: null,
});

describe("the attack box while the lab's own operation adds it", () => {
  /** Regression: back on the page of a lab whose launch was adding its box, the card said "starts
   *  with the lab" and called a Hyper-V lab's Kali VM a container: the add was the other page's. */
  it("shows the box being added, as what the lab runs as, with nothing read meanwhile", async () => {
    const calls = installTauri({ attack_box_status: () => up });
    const { result } = renderHook(() => useAttackBox("ab-adding", { running: true, holding: true, runtime: "DOCKER", asVms: true, adding: true }));
    await flush();
    expect(result.current.busy).toBe(true);
    expect(result.current.vm).toBe(true);
    expect(calls.some((c) => c.cmd === "attack_box_status")).toBe(false);
  });

  /** Regression: a container lab's box ran before the lab's start was done, and its card offered
   *  the shell while the page still said "Starting". */
  it("offers no way in until the lab's start is done", () => {
    const b = box();
    const { rerender } = render(<AttackBoxPanel box={b} running={false} host={null} onShell={() => {}} shellReady />);
    expect(screen.queryByRole("button", { name: /shell/i })).toBeNull();
    rerender(<AttackBoxPanel box={b} running host={null} onShell={() => {}} shellReady />);
    expect(screen.getByRole("button", { name: /shell/i })).toBeTruthy();
  });

  /** A Hyper-V box's screen shows in VMConnect only: the same Open screen button as any box's,
   *  opening it there, and no second button. */
  it("opens the screen in the hypervisor's app where only it shows the box", () => {
    const open = vi.fn();
    const b: AttackBox = { ...box(), vm: true, name: "Kali Linux" };
    render(<AttackBoxPanel box={b} running host={null} native={{ app: "Hyper-V", open, opening: false }} />);
    screen.getByRole("button", { name: /Open screen/ }).click();
    expect(open).toHaveBeenCalledOnce();
    expect(screen.queryByRole("button", { name: /in Hyper-V/ })).toBeNull();
  });
});
