// @vitest-environment jsdom
import { render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";
import { AttackBoxRows } from "@/features/settings/attack-box-rows";
import { getAttackSize, setAttackSize } from "@/lib/settings";
import { installTauri } from "@/test/tauri";
import { button, flush } from "@/test/ui";

// The attack box's size: each part blank keeps the box's own, a whole number within bounds is
// saved (memory in GB here, MB in the core), anything else is said and not saved.

describe("the attack box size setting", () => {
  it("keeps the box's own size by default, saves the parts given, and refuses one out of bounds", async () => {
    setAttackSize({ cpus: null, memoryMb: null, diskGb: null });
    installTauri();
    const onSaved = vi.fn();
    const user = userEvent.setup();
    render(<AttackBoxRows onSaved={onSaved} />);
    await flush();
    const cpus = screen.getByLabelText("CPUs");
    const memory = screen.getByLabelText("Memory");
    expect((cpus as HTMLInputElement).value).toBe("");
    expect(button(/^save$/i).hasAttribute("disabled")).toBe(true);

    await user.type(cpus, "4");
    await user.type(memory, "8");
    await user.click(button(/^save$/i));
    expect(getAttackSize()).toEqual({ cpus: 4, memoryMb: 8192, diskGb: null });
    expect(onSaved).toHaveBeenCalled();
    expect(button(/^save$/i).hasAttribute("disabled")).toBe(true);

    await user.type(screen.getByLabelText("Disk (VM)"), "10");
    expect(screen.getByText(/Whole numbers only/)).toBeTruthy();
    expect(button(/^save$/i).hasAttribute("disabled")).toBe(true);
    expect(getAttackSize().diskGb).toBe(null);

    await user.clear(cpus);
    await user.clear(screen.getByLabelText("Disk (VM)"));
    await user.click(button(/^save$/i));
    expect(getAttackSize()).toEqual({ cpus: null, memoryMb: 8192, diskGb: null });
  });
});
