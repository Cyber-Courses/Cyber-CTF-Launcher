"use client";

import { Suspense, lazy } from "react";
import { RefreshCw } from "lucide-react";
import { Button } from "@/components/ui/button";
import { StatusDot } from "@/components/ui/status-pill";
import { testPicture } from "@/features/machine/self-test-picture";
import { StepRow } from "@/features/machine/step-row";
import { useSelfTest, type SelfTestResult, type SelfTestTarget, type Span } from "@/features/machine/use-self-test";
import { type SelfTestEvent } from "@/lib/tauri";
import { formatElapsed } from "@/lib/format";
import { useT, type MessageKey } from "@/lib/i18n";

export type { SelfTestResult, SelfTestTarget } from "@/features/machine/use-self-test";

// The lab diagram (React Flow, then ELK) loads with the first test that draws, as on a lab's page.
const NetworkDiagram = lazy(() => import("@/features/labs/network-diagram").then((m) => ({ default: m.NetworkDiagram })));

/** What the test is doing, drawn as a lab's diagram is: its machines on its lab network, on this
 *  computer, each lit once the run has started it and dimmed again once it is removed. */
function TestDiagram({ kind, events, flat }: { kind: "docker" | "vm"; events: Partial<Record<string, SelfTestEvent>>; flat?: boolean }) {
  const t = useT();
  const names = kind === "vm" ? [t("machine.selfTest.picture.vm")] : [t("machine.selfTest.picture.containerA"), t("machine.selfTest.picture.containerB")];
  const picture = testPicture(kind, events, names, t("machine.selfTest.picture.network"));
  return (
    <div className={flat ? "pb-2" : "border-b border-border p-3"} data-testid="selftest-diagram">
      <Suspense
        fallback={
          <div className="hostcard" aria-busy="true">
            <div className="topology-shell" />
          </div>
        }
      >
        <NetworkDiagram machines={picture.machines} networks={picture.networks} />
      </Suspense>
    </div>
  );
}

/** The steps each test reports, so the list shows up front instead of growing as it runs. */
const PLAN: Record<"docker" | "vm", { step: string; label: MessageKey }[]> = {
  docker: [
    { step: "engine", label: "machine.selfTest.docker.engine" },
    { step: "pull", label: "machine.selfTest.docker.pull" },
    { step: "start", label: "machine.selfTest.docker.start" },
    { step: "network", label: "machine.selfTest.docker.network" },
    { step: "port", label: "machine.selfTest.docker.port" },
    { step: "cleanup", label: "machine.selfTest.docker.cleanup" },
  ],
  vm: [
    { step: "vagrant", label: "machine.selfTest.vm.vagrant" },
    { step: "provider", label: "machine.selfTest.vm.provider" },
    { step: "hypervisor", label: "machine.selfTest.vm.hypervisor" },
    { step: "box", label: "machine.selfTest.vm.box" },
    { step: "boot", label: "machine.selfTest.vm.boot" },
    { step: "exec", label: "machine.selfTest.vm.exec" },
    { step: "network", label: "machine.selfTest.vm.network" },
    { step: "cleanup", label: "machine.selfTest.vm.cleanup" },
  ],
};

/** The checklist's rows: the planned steps (shown up front), then each step the run reported
 *  outside the plan, in the order it arrived, under the backend's own label. Regression (#84): the
 *  VM test's `leftover` and `networks` clean-ups, and a newer Isothrum's step (`other`), were
 *  never shown, so a failure in one failed the test with no failed step on the list. */
function checklist(kind: "docker" | "vm", events: Partial<Record<string, SelfTestEvent>>, t: (key: MessageKey) => string) {
  const planned = PLAN[kind].map(({ step, label }) => ({ step, label: t(label) }));
  const known = new Set(planned.map(({ step }) => step));
  const extra = Object.values(events)
    .filter((e): e is SelfTestEvent => e !== undefined && !known.has(e.step))
    .map((e) => ({ step: e.step, label: e.label }));
  return [...planned, ...extra];
}

/** A runnable setup self-test with a live checklist, of what labs use or of one `target` engine
 *  or hypervisor. Runs on mount when `auto`, unless a run of this kind and target is already
 *  going (it then shows that one). `flat`: straight in a setup step's panel, which already says
 *  what the test is: no card of its own, no title, its status on one row above the diagram. */
export function SelfTest({
  kind,
  title,
  description,
  auto,
  onResult,
  target,
  flat = false,
}: {
  kind: "docker" | "vm";
  title: string;
  description: string;
  auto?: boolean;
  onResult?: (r: SelfTestResult) => void;
  target?: SelfTestTarget;
  flat?: boolean;
}) {
  const t = useT();
  const { events, result, run, times, now, runTest } = useSelfTest(kind, auto, onResult, target);
  const rows = checklist(kind, events, t);
  const passed = rows.filter(({ step }) => events[step]?.state === "ok").length;
  const status = <SelfTestStatus result={result} passed={passed} total={rows.length} run={run} now={now} onRun={runTest} />;
  return (
    // data-selftest-result: the run's state for the desktop specs, which can't read it from the
    // status (its words share their element with the elapsed time).
    <div data-selftest-result={result} className={flat ? undefined : "overflow-hidden rounded-control bg-glass shadow-[inset_0_0_0_1px_var(--border)]"}>
      {flat ? (
        <div className="flex items-center justify-end pb-2">{status}</div>
      ) : (
        <div className="flex items-center gap-3 border-b border-border px-4 py-2.5">
          <div className="min-w-0">
            <p className="text-[0.8125rem] font-medium text-foreground">{title}</p>
            <p className="text-[0.75rem] text-muted-foreground">{description}</p>
          </div>
          <span className="ml-auto shrink-0">{status}</span>
        </div>
      )}
      {result !== "idle" && <TestDiagram kind={kind} events={events} flat={flat} />}
      {result !== "idle" && (
        <ul className={flat ? undefined : "py-1.5"}>
          {rows.map(({ step, label }) => (
            <li key={step}>
              <SelfTestStep label={label} event={events[step]} time={times[step]} result={result} run={run} now={now} />
            </li>
          ))}
        </ul>
      )}
    </div>
  );
}

/** Testing with progress and elapsed time, passed or failed with the run's time, and the button
 *  to run, retry or run again. */
function SelfTestStatus({
  result,
  passed,
  total,
  run,
  now,
  onRun,
}: {
  result: SelfTestResult;
  passed: number;
  total: number;
  run: Span | null;
  now: number;
  onRun: () => void;
}) {
  const t = useT();
  if (result === "running")
    return (
      <span className="flex items-center gap-2 text-[0.75rem] text-muted-foreground">
        <StatusDot tone="warn" pulse /> {t("machine.selfTest.testing")}
        <span className="font-mono text-[0.6875rem] tabular-nums text-faint">
          {passed}/{total} · {run ? formatElapsed(now - run.start) : ""}
        </span>
      </span>
    );
  if (result === "ok")
    return (
      <span className="flex items-center gap-2">
        <span className="flex items-center gap-2 text-[0.75rem] text-foreground">
          <StatusDot tone="ok" /> {t("machine.selfTest.passed")}
          {run?.end ? <span className="font-mono text-[0.6875rem] tabular-nums text-faint">{formatElapsed(run.end - run.start)}</span> : null}
        </span>
        <Button variant="ghost" size="icon-sm" onClick={onRun} aria-label={t("machine.selfTest.runAgain")}>
          <RefreshCw />
        </Button>
      </span>
    );
  return (
    <span className="flex items-center gap-2">
      {result === "fail" && (
        <span className="flex items-center gap-2 text-[0.75rem] text-destructive">
          <StatusDot tone="fail" /> {t("machine.selfTest.failed")}
          {run?.end && <span className="font-mono text-[0.6875rem] tabular-nums text-faint">{formatElapsed(run.end - run.start)}</span>}
        </span>
      )}
      <Button variant={result === "fail" ? "outline" : "primary"} size="xs" onClick={onRun}>
        {result === "fail" ? (
          <>
            <RefreshCw /> {t("machine.selfTest.retry")}
          </>
        ) : (
          t("machine.selfTest.run")
        )}
      </Button>
    </span>
  );
}

/** One step of the checklist: its state, detail and how long it took (still ticking while the
 *  run goes on), or "skipped". */
function SelfTestStep({
  label,
  event: e,
  time,
  result,
  run,
  now,
}: {
  label: string;
  event: SelfTestEvent | undefined;
  time: Span | undefined;
  result: SelfTestResult;
  run: Span | null;
  now: number;
}) {
  const t = useT();
  const state: SelfTestEvent["state"] | "pending" = e ? e.state : "pending";
  return (
    <StepRow
      state={state === "ok" ? "done" : state === "running" ? "run" : state}
      label={label}
      detail={e?.detail}
      detailTone={state === "fail" ? "fail" : undefined}
      meta={
        time && state !== "skip"
          ? formatElapsed((time.end ?? (result === "running" ? now : (run?.end ?? now))) - time.start)
          : state === "skip"
            ? t("machine.selfTest.skipped")
            : undefined
      }
    />
  );
}
