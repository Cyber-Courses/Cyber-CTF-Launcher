// @vitest-environment jsdom
import { render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";
import { AppShell } from "@/components/app-shell";
import { Onboarding } from "@/features/onboarding/onboarding";
import type { SystemReport } from "@/lib/tauri";
import { readyReport, stoppedDockerReport } from "@/test/fixtures";
import { installTauri, settled } from "@/test/tauri";
import { button, flush } from "@/test/ui";

// The onboarding's last step offers the tutorial: a guided first lab, where its lab can run.

const signedOut = () => ({ loggedIn: false, name: null, email: null });
const tauri = (report: SystemReport) => installTauri({ auth_status: signedOut, system_check: () => report });

/** Walks the onboarding to its summary: every step skipped or continued. */
async function toSummary(user: ReturnType<typeof userEvent.setup>) {
  for (let step = 0; step < 12 && !screen.queryByText(/all set/i, { selector: "h1, h2" }); step++) {
    const next = screen.queryAllByRole("button").find((b) => /^(get started|skip for now|continue|next)$/i.test(b.textContent.trim()));
    if (!next) break;
    await user.click(next);
    await settled();
  }
}

describe("the onboarding's offer of a first lab", () => {
  it("ends the onboarding into the tutorial, its lab put in the Labs list", async () => {
    localStorage.removeItem("cyberctf.onboarded");
    const calls = tauri(readyReport());
    render(<AppShell />);
    await settled();
    const user = userEvent.setup({ delay: null });
    await toSummary(user);
    await user.click(button(/Do your first lab/));
    await flush(50);
    expect(localStorage.getItem("cyberctf.onboarded")).toBe("1");
    expect(screen.getByRole("navigation")).toBeTruthy();
    expect(calls.map((c) => c.cmd)).toContain("tutorial_prepare");
  });

  it("isn't made where Docker isn't ready: Browse labs alone", async () => {
    // Opened at its summary, as after a restart there.
    localStorage.setItem("cyberctf.onboarding.step", "done");
    tauri(stoppedDockerReport());
    render(<Onboarding onComplete={vi.fn()} onFirstLab={vi.fn()} />);
    await settled();
    expect(button(/Browse labs/)).toBeTruthy();
    expect(screen.queryByRole("button", { name: /Do your first lab/ })).toBeNull();
  });
});
