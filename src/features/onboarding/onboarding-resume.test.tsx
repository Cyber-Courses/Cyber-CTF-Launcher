// @vitest-environment jsdom
import { cleanup, render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";
import { Onboarding } from "@/features/onboarding/onboarding";
import { setupShape } from "@/features/machine/machine-test-kit";
import { waitsForSignIn } from "@/features/machine/setup-steps/use-reopen-at-sign-in";
import { markOnboarded } from "@/lib/onboarded-flag";
import type { SystemReport } from "@/lib/tauri";
import { freshReport, readyReport } from "@/test/fixtures";
import { commands, installTauri, settled } from "@/test/tauri";
import { findButton } from "@/test/ui";

// A restart in the middle of the setup (WSL 2, Hyper-V, a new login for a group) opens the
// onboarding again at the step it was on, and the app asks to be opened at the next sign-in
// while the plan waits for one.

const progress = () => screen.getByText((_, el) => el?.tagName === "P" && /^\d+ \/ \d+ · /.test(el.textContent)).textContent;
const signedOut = () => ({ loggedIn: false, name: null, email: null });

async function open(report: SystemReport) {
  const calls = installTauri({ auth_status: signedOut, system_check: () => report });
  render(<Onboarding onComplete={vi.fn()} />);
  await settled();
  return calls;
}

describe("the onboarding after a restart", () => {
  it("opens at the step it was on when the app last ran, not at the welcome", async () => {
    await open(freshReport("windows"));
    const user = userEvent.setup({ delay: null });
    await user.click(await findButton(/get started/i));
    await user.click(await findButton(/^skip for now$/i));
    await settled();
    const at = progress();
    expect(at).toMatch(/^3 \//);
    // The app closes for the restart, and opens again.
    cleanup();
    await open(freshReport("windows"));
    expect(progress()).toBe(at);
  });

  it("starts at the welcome once the onboarding is over, or the first time", async () => {
    await open(freshReport("linux"));
    expect(progress()).toMatch(/^1 \//);
    const user = userEvent.setup({ delay: null });
    await user.click(await findButton(/get started/i));
    await settled();
    markOnboarded();
    cleanup();
    await open(freshReport("linux"));
    expect(progress()).toMatch(/^1 \//);
  });

  it("asks to be opened at the next sign-in while the plan waits for a restart or a new login", async () => {
    expect(waitsForSignIn(setupShape("windowsWslWaitsForRestart"))).toBe(true);
    expect(waitsForSignIn(setupShape("windowsHypervWaitsForRestart"))).toBe(true);
    expect(waitsForSignIn(setupShape("debianLibvirtAwaitsRelogin"))).toBe(true);
    expect(waitsForSignIn(readyReport())).toBe(false);
    expect(waitsForSignIn(null)).toBe(false);
    expect(commands(await open(setupShape("windowsWslWaitsForRestart")))).toContain("reopen_at_next_sign_in");
    cleanup();
    expect(commands(await open(readyReport()))).not.toContain("reopen_at_next_sign_in");
  });
});
