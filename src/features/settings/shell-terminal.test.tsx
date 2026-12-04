// @vitest-environment jsdom
import { render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";
import { ShellTerminalRow } from "@/features/settings/shell-terminal-row";
import { getAttackShellSystem, setAttackShellSystem } from "@/lib/settings";
import { installTauri } from "@/test/tauri";
import { flush } from "@/test/ui";

// Where the attack box's shell opens: in the app by default, the choice kept.

describe("the attack box shell setting", () => {
  it("is the app's shell window by default and keeps the choice of the system's terminal", async () => {
    setAttackShellSystem(false);
    const calls = installTauri();
    const onSaved = vi.fn();
    const user = userEvent.setup();
    render(<ShellTerminalRow onSaved={onSaved} />);
    await flush();
    expect(screen.getByRole("radio", { name: /In the app/ }).getAttribute("aria-checked")).toBe("true");
    await user.click(screen.getByText("In your terminal"));
    expect(getAttackShellSystem()).toBe(true);
    expect(onSaved).toHaveBeenCalled();
    expect(calls.find((c) => c.cmd === "settings_change")?.args).toMatchObject({ changes: [{ setting: "attackShell", value: "system" }] });
    await user.click(screen.getByText("In the app"));
    expect(getAttackShellSystem()).toBe(false);
  });
});
