"use client";

import { useState, type ReactNode } from "react";
import { ArrowLeft, Compass, Play, Sparkles } from "lucide-react";
import { ErrorBoundary } from "@/components/error-screen";
import { WindowTitleBar } from "@/components/window-title-bar";
import { Button } from "@/components/ui/button";
import { PageHeader } from "@/components/ui/page-header";
import { Spinner } from "@/components/ui/spinner";
import { CheckFailed } from "@/features/machine/check-failed";
import { osName } from "@/features/machine/machine-status";
import {
  MachineStepBody,
  PathChooser,
  SetupOutcome,
  canContinue,
  nextLabel,
  nextVariant,
  stepMeta,
  useMachineSetup,
  type MachineSetupState,
  type SetupPath,
} from "@/features/machine/setup-steps";
import { AddProvider } from "@/features/machine/setup-steps/add-provider";
import { useWindowSteps, type StartAt, type WindowStep } from "@/features/machine/use-window-steps";
import { getLastTest } from "@/lib/settings";
import type { SystemReport } from "@/lib/tauri";
import { cn } from "@/lib/class-names";
import { useT } from "@/lib/i18n";

/** The guided "set up this machine" window. The steps themselves are shared with the
 *  onboarding (`setup-steps`); this file is only the window's frame. */
export function MachineSetup({
  report,
  checkError = null,
  onRefresh,
  onClose,
  startAt = null,
}: {
  report: SystemReport | null;
  /** The machine check failed and none answered before it: the error, with Try again. */
  checkError?: string | null;
  /** Reads the machine again (Try again, and after an install); a promise keeps Try again
   *  spinning until the read answers. */
  onRefresh: () => unknown;
  onClose: () => void;
  /** Open at this step (a "Fix" link from the Machine page), or at the provider picker ("add");
   *  changes jump again. */
  startAt?: StartAt;
}) {
  const t = useT();
  const adding = startAt?.step === "add";
  // One flow for both views: a "Fix" or "Add a provider" arriving while an install runs swaps
  // the view, never the install's log, its consent or its failures (nor lets a second start).
  const setup = useMachineSetup(report, onRefresh, { prefetch: !adding });
  // A row's Fix sets up that hypervisor (picked for this flow, not made the default): the steps,
  // their "done" and the test then read it, not whichever another rule would pick. Picked here,
  // where the flow's state lives: a step view setting it while rendering is React's error.
  const [targeted, setTargeted] = useState<number | null>(null);
  if (!adding && startAt?.provider && startAt.nonce !== targeted) {
    setTargeted(startAt.nonce);
    setup.pickHypervisor(startAt.provider);
  }
  return (
    <div className="flex h-screen flex-col bg-background text-foreground">
      <WindowTitleBar />

      {/* Until the machine check answers, just say so: the title, stepper and step count all
          depend on what it finds. */}
      {report === null && checkError && (
        <div className="flex flex-1 items-center justify-center px-6 pb-11">
          <CheckFailed error={checkError} onRetry={onRefresh} className="w-full max-w-lg" />
        </div>
      )}
      {report === null && !checkError && (
        <div className="flex flex-1 items-center justify-center gap-2 pb-11 text-[0.8125rem] text-muted-foreground">
          <Spinner className="size-4" /> {t("machine.setup.checking")}
        </div>
      )}
      {/* "Add a provider" (the Machine page's button): the picker, not the lab-type guide. */}
      {report !== null && adding && <AddProvider report={report} setup={setup} onClose={onClose} />}
      {report !== null && !adding && <SetupWizard report={report} setup={setup} startAt={startAt} onClose={onClose} />}
    </div>
  );
}

/** The steps once the report is in: the path chooser, then one path's steps and its summary.
 *  The step fills the window (up to 56rem, centred in a taller one): its body scrolls and
 *  its footer stays at the bottom, so Back / Continue are always in view and in the same place
 *  from step to step. The window scrolls only if it is shorter still. */
function SetupWizard({ report, setup, startAt, onClose }: { report: SystemReport; setup: MachineSetupState; startAt: StartAt; onClose: () => void }) {
  const t = useT();
  const last = { docker: getLastTest("docker"), vm: getLastTest("vm") };
  const { steps, path, at, key, next, back, start } = useWindowSteps(report, startAt, last, setup.hypervisor);
  // The path's steps and the summary (the chooser, first in the list, counts for neither).
  const walk = steps.slice(1);
  return (
    <div className="flex min-h-0 flex-1 flex-col overflow-y-auto [scrollbar-gutter:stable_both-edges]">
      <main className="mx-auto my-auto flex max-h-[56rem] min-h-[26rem] w-full max-w-2xl xl:max-w-4xl [@media(min-height:64rem)]:max-h-[68rem] flex-1 flex-col px-6 pt-2 pb-6">
        <PageHeader title={<>{t.rich("machine.setup.title", { em: (s) => <em>{s}</em> })}</>} lead={t("machine.setup.lead", { os: osName(report.os) })} />
        {/* Progress along the path: one segment per step, the jewel up to the current one. */}
        {key !== "path" && (
          <div className="mt-5 flex gap-1" aria-hidden>
            {walk.map((s, n) => (
              <div key={s} className={cn("h-1 flex-1 rounded-full transition-colors", n < at ? "meter-fill" : "bg-border")} />
            ))}
          </div>
        )}
        {/* The step on the window itself, no panel around it: its own cards (a test's diagram and
            steps, the engine and hypervisor choices) are the only ones. */}
        <section key={key} className="mt-5 flex min-h-0 flex-1 animate-rise-in flex-col">
          <StepBody step={key} report={report} setup={setup} path={path} count={{ current: at, total: walk.length }}>
            {key === "path" && <PathChooser report={report} last={last} picked={setup.hypervisor} onStart={start} />}
          </StepBody>
          {key !== "path" && (
            <div className="flex shrink-0 items-center justify-between gap-2 border-t border-border pt-3">
              <Button variant="outline" size="sm" onClick={back} disabled={setup.busy}>
                <ArrowLeft className="size-3.5" /> {t("machine.setup.back")}
              </Button>
              {key === "ready" ? (
                <Button variant="primary" size="sm" onClick={onClose}>
                  <Play className="size-3.5" /> {t("machine.setup.done")}
                </Button>
              ) : (
                <Button variant={nextVariant(key, report, setup)} size="sm" onClick={next} disabled={setup.busy || !canContinue(key, report, setup)}>
                  {nextLabel(key, report, t, setup)}
                </Button>
              )}
            </div>
          )}
        </section>
      </main>
    </div>
  );
}

/** The step's header (icon, title, "n of N" along the path) and its scrolling body: the path
 *  chooser (`children`), a setup step, or the summary of the path walked. */
function StepBody({
  step,
  report,
  setup,
  path,
  count,
  children,
}: {
  step: WindowStep;
  report: SystemReport;
  setup: MachineSetupState;
  path: SetupPath | null;
  count: { current: number; total: number };
  children?: ReactNode;
}) {
  const t = useT();
  const meta =
    step === "path"
      ? { icon: Compass, title: t("machine.setup.pathTitle"), description: t("machine.setup.pathDescription") }
      : step === "ready"
        ? { icon: Sparkles, title: t("machine.setup.readyTitle"), description: t("machine.setup.readyDescription") }
        : stepMeta(step, report, t);
  return (
    <>
      <div className="flex h-11 shrink-0 items-center gap-2.5 border-b border-border">
        <h3 className="flex min-w-0 items-center gap-2.5 truncate text-[0.8125rem] font-medium text-foreground">
          <meta.icon className="size-4 shrink-0 text-muted-foreground" />
          {meta.title}
        </h3>
        {step !== "path" && <span className="ml-auto shrink-0 font-mono text-[0.6875rem] text-faint tabular-nums">{t("machine.setup.stepOf", count)}</span>}
      </div>
      <div data-step-body className="min-h-0 flex-1 overflow-y-auto pt-3.5 pb-4">
        <p className="text-[0.8125rem] leading-relaxed text-muted-foreground">{meta.description}</p>
        <div className="mt-4">
          <ErrorBoundary resetKey={step} title={t("machine.setup.stepFailed")}>
            {step === "path" ? (
              children
            ) : step === "ready" ? (
              <SetupOutcome report={report} setup={setup} paths={path ? [path] : undefined} />
            ) : (
              <MachineStepBody step={step} report={report} setup={setup} />
            )}
          </ErrorBoundary>
          {"note" in meta && meta.note && <p className="mt-4 text-[0.75rem] text-muted-foreground">{meta.note}</p>}
        </div>
      </div>
    </>
  );
}
