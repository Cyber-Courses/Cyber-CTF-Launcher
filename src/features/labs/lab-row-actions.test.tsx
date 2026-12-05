// @vitest-environment jsdom
import { render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";
import { RowAction } from "@/features/labs/lab-row-actions";
import type { Park } from "@/lib/tauri";

const running = (parks: Park | null, doing: string | null = null) => ({
  running: true,
  parked: false as const,
  busy: doing !== null,
  doing,
  setup: null,
  connectCloud: false,
  parks,
});

// Regression: a running lab's one visible action in a list (the Overview's, the Labs page's) was
// a red Delete, the most destructive thing to do to it.
describe("a running lab's row actions", () => {
  it("offers what keeps its machines first, and Delete as a quiet icon, asked first", async () => {
    const user = userEvent.setup();
    const onPark = vi.fn();
    const onStop = vi.fn();
    render(<RowAction state={running("shutdown")} loggedIn onStop={onStop} onPark={onPark} />);
    await user.click(screen.getByRole("button", { name: "Shut down" }));
    expect(onPark).toHaveBeenCalledWith("shutdown");
    await user.click(screen.getByRole("button", { name: "Delete" }));
    expect(onStop).toHaveBeenCalledOnce();
    expect(screen.getByRole("button", { name: "Delete" }).textContent).toBe("");
  });

  it("pauses a lab that can only pause, and says Delete outlined for one that can't be kept", async () => {
    const user = userEvent.setup();
    const onPark = vi.fn();
    const { unmount } = render(<RowAction state={running("pause")} loggedIn onStop={vi.fn()} onPark={onPark} />);
    await user.click(screen.getByRole("button", { name: "Pause" }));
    expect(onPark).toHaveBeenCalledWith("pause");
    unmount();
    render(<RowAction state={running(null)} loggedIn onStop={vi.fn()} onPark={onPark} />);
    expect(screen.getAllByRole("button").map((b) => b.textContent)).toEqual(["Delete"]);
  });

  it("says what it is doing while busy", () => {
    render(<RowAction state={running("shutdown", "Shutting down…")} loggedIn onStop={vi.fn()} onPark={vi.fn()} />);
    const buttons = screen.getAllByRole("button");
    expect(buttons.map((b) => b.textContent)).toEqual(["Shutting down…"]);
    expect(buttons[0]).toHaveProperty("disabled", true);
  });
});
