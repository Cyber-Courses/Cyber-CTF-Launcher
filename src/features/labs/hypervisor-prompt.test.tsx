// @vitest-environment jsdom
import { act, fireEvent, render, screen } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";

const setVmProvider = vi.fn();
vi.mock("@/lib/settings", () => ({ setVmProvider: (p: unknown) => setVmProvider(p) as unknown }));
vi.mock("@/lib/i18n", () => ({ useT: () => (key: string) => key }));

import { HypervisorPrompt, askHypervisor } from "@/features/labs/hypervisor-prompt";

const question = { title: "GOAD Light", ready: ["utm", "qemu"] as ("utm" | "qemu")[], os: "macos" };

async function asked() {
  render(<HypervisorPrompt />);
  let pending!: Promise<string | null>;
  await act(async () => {
    pending = askHypervisor(question);
    await Promise.resolve();
  });
  return { pending };
}

describe("the hypervisor question at a VM lab's start", () => {
  beforeEach(() => {
    setVmProvider.mockClear();
  });

  it("starts on the first ready hypervisor and answers the one picked, saving nothing", async () => {
    const { pending } = await asked();
    const rows = screen.getAllByRole("radio");
    expect(rows).toHaveLength(2);
    expect(rows[0].getAttribute("aria-checked")).toBe("true");
    fireEvent.click(rows[1]);
    fireEvent.click(screen.getByText("labs.ports.startLab"));
    expect(await pending).toBe("qemu");
    expect(setVmProvider).not.toHaveBeenCalled();
  });

  it("saves the pick when asked to use it for every VM lab", async () => {
    const { pending } = await asked();
    fireEvent.click(screen.getByRole("switch"));
    fireEvent.click(screen.getByText("labs.ports.startLab"));
    expect(await pending).toBe("utm");
    expect(setVmProvider).toHaveBeenCalledWith("utm");
  });

  it("answers no start on Cancel", async () => {
    const { pending } = await asked();
    fireEvent.click(screen.getByText("labs.ports.cancel"));
    expect(await pending).toBeNull();
  });
});
