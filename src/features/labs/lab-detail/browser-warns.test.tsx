// @vitest-environment jsdom
import { renderHook, render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";
import { BrowserWarnsDialog } from "@/features/labs/lab-detail/browser-warns-dialog";
import { useLabScreen } from "@/features/labs/lab-detail/use-lab-screen";
import { installTauri, settled } from "@/test/tauri";

// A server's web console the browser will warn about (its self-signed certificate) waits for the
// player: the page says so with the fingerprint to compare, and opens it only once confirmed.

const WARNS = { server: "My Proxmox", fingerprint: "75:28:84:B2" };

describe("a web console the browser will warn about", () => {
  it("waits for the player, then opens confirmed, or not at all when cancelled", async () => {
    const calls = installTauri({ screen_open_native: (a) => (a?.confirmed ? null : WARNS) });
    const { result } = renderHook(() => useLabScreen("lab-p", "Supplier portal API", "DOCKER"));
    result.current.openNative("database");
    await settled();
    expect(result.current.pending).toEqual({ ...WARNS, machine: "database" });
    result.current.confirmNative();
    await settled();
    const opens = calls.filter((c) => c.cmd === "screen_open_native").map((c) => c.args?.confirmed);
    expect(opens).toEqual([false, true]);
    expect(result.current.pending).toBeNull();
    result.current.openNative("database");
    await settled();
    result.current.cancelNative();
    await settled();
    expect(result.current.pending).toBeNull();
    // Cancelled: nothing confirms a console no longer asked about.
    result.current.confirmNative();
    await settled();
    expect(calls.filter((c) => c.cmd === "screen_open_native")).toHaveLength(3);
  });

  it("shows the server and the fingerprint to compare, Cancel first", async () => {
    const onOpen = vi.fn();
    const onCancel = vi.fn();
    const user = userEvent.setup();
    render(<BrowserWarnsDialog warns={WARNS} onOpen={onOpen} onCancel={onCancel} />);
    expect(screen.getByRole("dialog", { name: /My Proxmox/ })).toBeTruthy();
    expect(screen.getByText(WARNS.fingerprint)).toBeTruthy();
    const buttons = screen.getAllByRole("button").map((b) => b.textContent);
    expect(buttons).toEqual(["Cancel", "Open in browser"]);
    await user.click(screen.getByRole("button", { name: "Open in browser" }));
    expect(onOpen).toHaveBeenCalledOnce();
    await user.click(screen.getByRole("button", { name: "Cancel" }));
    expect(onCancel).toHaveBeenCalledOnce();
  });
});
