// The Machine page and the setup steps as their tests read them. Not part of the app: only tests
// import it.

import { render, screen, within } from "@testing-library/react";
import type userEvent from "@testing-library/user-event";
import { expect, vi } from "vitest";
import { MachineScreen } from "@/features/machine/machine-screen";
import { MachineStepBody, useMachineSetup, type MachineSetupState, type MachineStep } from "@/features/machine/setup-steps";
import type { SystemReport } from "@/lib/tauri";
import { SETUP_SHAPES } from "@/lib/tauri/generated/SetupShapes";
import { must } from "@/components/test-support";
import { readyReport } from "@/test/fixtures";
import type { Call } from "@/test/tauri";
import { button, flush } from "@/test/ui";
import { agreeToInstall } from "@/test/install-consent";

/** The choice card (a radio) whose text includes `label`. */
export const radioWith = (label: string) =>
  must(
    screen.getAllByRole("radio").find((r) => r.textContent.includes(label)),
    `a choice showing ${label}`,
  );

/** The Machine page on a ready machine, once its first reads have settled. */
export async function renderMachineScreen() {
  render(<MachineScreen report={readyReport()} onRefresh={vi.fn()} onNavigate={vi.fn()} />);
  await flush(50);
}

/** Presses Test on the first provider of the Providers panel (the engine labs use). */
export async function pressFirstTest(user: ReturnType<typeof userEvent.setup>) {
  await user.click(within(screen.getByRole("list", { name: "Providers" })).getAllByRole("button", { name: /^test$/i })[0]);
}

/** A provider row as it reads, column by column: its name, status, default slot (the Default
 *  mark, "Use by default", or nothing) and detail line. */
export type RowReading = { name: string; status: string; slot: string; detail: string };

/** Every provider row on screen, in order, as it reads. */
export function providerRows(): RowReading[] {
  const cell = (row: Element, slot: string) => row.querySelector(`[data-slot="${slot}"]`)?.textContent ?? "";
  return Array.from(document.querySelectorAll('[role="listitem"]')).map((row) => ({
    name: cell(row, "name"),
    status: cell(row, "status"),
    slot: cell(row, "mark") || (row.querySelector('[data-slot="default"] button')?.textContent ?? ""),
    detail: cell(row, "detail"),
  }));
}

/** Presses "Install Docker Desktop": the launcher asks for Docker's install (`calls` records it). */
export async function installDockerDesktop(user: ReturnType<typeof userEvent.setup>, calls: Call[]) {
  await user.click(button(/install docker desktop/i));
  await agreeToInstall(user);
  await flush();
  expect(calls.find((c) => c.cmd === "install_dependency")?.args).toMatchObject({ dependency: "docker" });
}

/** Presses "Install Hyper-V": the launcher asks for Hyper-V's install (`calls` records it). */
export async function installHyperv(user: ReturnType<typeof userEvent.setup>, calls: Call[]) {
  await user.click(button(/install hyper-v/i));
  await agreeToInstall(user);
  await flush();
  expect(calls.find((c) => c.cmd === "install_dependency")?.args).toMatchObject({ dependency: "hyperv" });
}

/** Presses "Allow my account": this account joins Hyper-V Administrators, and the machine is
 *  read again (`onRefresh`). */
export async function allowMyAccount(user: ReturnType<typeof userEvent.setup>, calls: Call[], onRefresh: () => unknown) {
  await user.click(button(/allow my account/i));
  await flush();
  expect(calls.some((c) => c.cmd === "hyperv_join_admins")).toBe(true);
  expect(document.body.textContent).toContain("Sign out of Windows and back in");
  expect(onRefresh).toHaveBeenCalledOnce();
}

/** A machine the core built for the setup's tests (Rust's `machine::setup::shapes`), a copy of
 *  its own to change. */
export const setupShape = (name: keyof typeof SETUP_SHAPES): SystemReport => structuredClone(SETUP_SHAPES[name]);

/** One setup step's body on `report`, with a live setup state. */
export function PlanStep({ step, report }: { step: MachineStep; report: SystemReport }) {
  const setup = useMachineSetup(report, () => {});
  return <MachineStepBody step={step} report={report} setup={setup} />;
}

/** Several setup steps' bodies on `report`, one after the other, sharing one live setup state: a
 *  choice made on one (the hypervisor) is what the next one works on. */
export function PlanSteps({ steps, report }: { steps: MachineStep[]; report: SystemReport }) {
  const setup = useMachineSetup(report, () => {});
  return <StepBodies steps={steps} report={report} setup={setup} />;
}

/** `steps`' bodies on one setup state (a choice, then the step that sets it up), with one install
 *  consent on screen, as in the flow: only the last step draws the pending one. */
export function StepBodies({ steps, report, setup }: { steps: MachineStep | MachineStep[]; report: SystemReport; setup: MachineSetupState }) {
  const all = Array.isArray(steps) ? steps : [steps];
  const quiet = { ...setup, installs: { ...setup.installs, pending: null } };
  return (
    <>
      {all.map((step, i) => (
        <MachineStepBody key={step} step={step} report={report} setup={i === all.length - 1 ? setup : quiet} />
      ))}
    </>
  );
}

/** The container path's engine choice and its setup, as one: what an engine test walks. */
export const ENGINE_STEPS: MachineStep[] = ["docker", "engine"];

/** Presses Turn on WSL 2 and agrees to what the install asks. */
export async function turnOnWsl(user: ReturnType<typeof userEvent.setup>) {
  await user.click(button(/turn on wsl 2/i));
  await agreeToInstall(user);
  await flush();
}
