"use client";

import { Suspense, lazy } from "react";
import { Spinner } from "@/components/ui/spinner";
import { StatusDot } from "@/components/ui/status-pill";
import { testPicture } from "@/features/machine/self-test-picture";
import { type SelfTestResult } from "@/features/machine/use-self-test";
import { type SelfTestEvent } from "@/lib/tauri";
import { useT } from "@/lib/i18n";

// The lab diagram (React Flow, then ELK) loads with the first test that draws, as on a lab's page.
const NetworkDiagram = lazy(() => import("@/features/labs/network-diagram").then((m) => ({ default: m.NetworkDiagram })));

type EmptyState = "waiting" | "removed" | "notStarted";

/** What the test is doing, drawn as a lab's diagram is, building itself as the log runs: its
 *  machines once the run starts them, lit once they run, off while they are removed. With none on
 *  it (before they start, once removed, or when they never started), the host card says so
 *  instead of drawing a network with nothing on it. */
export function TestDiagram({ kind, events, result }: { kind: "docker" | "vm"; events: Partial<Record<string, SelfTestEvent>>; result: SelfTestResult }) {
  const t = useT();
  const names = kind === "vm" ? [t("machine.selfTest.picture.vm")] : [t("machine.selfTest.picture.containerA"), t("machine.selfTest.picture.containerB")];
  const picture = testPicture(kind, events, names, t("machine.selfTest.picture.network"));
  const state: EmptyState = events.cleanup?.state === "ok" ? "removed" : result === "running" ? "waiting" : "notStarted";
  const mark = state === "waiting" ? <Spinner className="size-4" /> : <StatusDot tone={state === "removed" ? "ok" : "fail"} />;
  return (
    <div className="min-w-0" data-testid="selftest-diagram">
      <Suspense fallback={<div className="hostcard min-h-68" aria-busy="true" />}>
        <NetworkDiagram machines={picture.machines} networks={picture.networks} fitted note={{ text: t(`machine.selfTest.diagram.${state}`), mark }} />
      </Suspense>
    </div>
  );
}
