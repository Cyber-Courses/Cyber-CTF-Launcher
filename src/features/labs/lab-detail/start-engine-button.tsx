"use client";

import { Play, Wrench } from "lucide-react";
import { Button } from "@/components/ui/button";
import { NoticePanel } from "@/components/ui/notice-panel";
import { Panel } from "@/components/ui/panel";
import { engineName } from "@/features/machine/setup-steps/engines";
import { BusyLabel } from "@/features/machine/setup-steps/parts";
import { StartProgress } from "@/features/machine/setup-steps/start-progress";
import type { EngineActions } from "@/features/machine/setup-steps/use-engine-actions";
import type { RunTarget } from "@/features/labs/run-target";
import { machineOpenSetup, type DockerEngine, type SystemReport } from "@/lib/tauri";
import { tell } from "@/lib/failure";
import { useT } from "@/lib/i18n";

// A container lab that can only run here while no engine answers: its Start would fail at once,
// so the header offers what comes first, starting the engine (the core's plan's own start, as the
// setup's engine step does) or, with none installed, setting one up. The header holds the button
// alone; how the start goes is said under the header (EngineStartNote), with the page's notices.

/** The installed engine the core's plan would start here: the one it sets up, else the first
 *  installed one, stopped. None when no engine is installed. */
export function startableEngine(report: SystemReport): DockerEngine | null {
  const startable = report.setup.engines.filter((o) => o.actions[0]?.kind === "startEngine").map((o) => o.engine);
  return startable.find((e) => e === report.setup.engine) ?? startable.at(0) ?? null;
}

/** Start `engine` (then the machine is read again, and Start lab comes back), or with none to
 *  start, the setup's engine step. */
export function StartEngineButton({ engine, actions }: { engine: DockerEngine | null; actions: EngineActions }) {
  const t = useT();
  if (!engine)
    return (
      <Button
        variant="primary"
        onClick={() => {
          machineOpenSetup("docker").catch(tell(t("labs.detail.setUpEngine")));
        }}
      >
        <Wrench className="size-3.5" /> {t("labs.detail.setUpEngine")}
      </Button>
    );
  const name = engineName(engine);
  return (
    <Button
      variant="primary"
      disabled={actions.starting}
      onClick={() => {
        void actions.start(engine);
      }}
    >
      <BusyLabel busy={actions.starting} label={t("labs.detail.engineStarting", { engine: name })}>
        <Play className="size-3.5" /> {t("machine.engine.start", { engine: name })}
      </BusyLabel>
    </Button>
  );
}

/** How the engine's start from the header goes, under it: starting (Docker Desktop may show its
 *  agreement, which the player accepts in its own window), waiting on that agreement, or why it
 *  failed. Nothing before a start or once it is done. */
export function EngineStartNote({ engine, actions }: { engine?: DockerEngine | null; actions: EngineActions }) {
  const t = useT();
  if (!engine) return null;
  const name = engineName(engine);
  const error = actions.startError(engine);
  if (error && !actions.starting) return <NoticePanel tone="fail">{error}</NoticePanel>;
  const waiting = actions.waitingForAgreement(engine);
  if (!actions.starting && !waiting) return null;
  const lines = waiting
    ? [t("machine.asks.now.agreementWaiting", { app: name })]
    : [
        t("machine.engine.starting", { engine: name }),
        ...(engine === "docker-desktop" ? [t("machine.engine.startingDockerDesktop"), t("machine.asks.dockerSignIn")] : []),
      ];
  return (
    <Panel className="px-4 py-3">
      <StartProgress lines={lines} busy={actions.starting} />
    </Panel>
  );
}

/** The lab's start, its engine's first when it runs in containers here while no engine answers
 *  (Container picked in "Where should it run?" while the engine is stopped): the engine starts
 *  (its progress, or why it failed, said under the header), then the lab, once it answers. An
 *  engine picked by name in the dialog answers already; no engine to start (none installed, or
 *  the machine not read yet): the lab's own start says why. */
export function engineFirst({
  isDocker,
  dockerRunning,
  engineStart,
  onStart,
}: {
  isDocker: boolean;
  dockerRunning: boolean | null;
  engineStart?: { engine?: DockerEngine | null; actions?: EngineActions };
  onStart: (target: RunTarget) => void;
}): (target: RunTarget) => void {
  const { engine, actions } = engineStart ?? {};
  return (target) => {
    const here = isDocker && target.kind === "local" && !target.engine;
    if (!here || dockerRunning !== false || !engine || !actions) {
      onStart(target);
      return;
    }
    void actions.start(engine).then((started) => {
      if (started) onStart(target);
    });
  };
}
