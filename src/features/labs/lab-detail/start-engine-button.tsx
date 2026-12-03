"use client";

import { Play, Wrench } from "lucide-react";
import { Button } from "@/components/ui/button";
import { engineName } from "@/features/machine/setup-steps/engines";
import { BusyLabel } from "@/features/machine/setup-steps/parts";
import { useEngineActions } from "@/features/machine/setup-steps/use-engine-actions";
import { machineOpenSetup, type DockerEngine, type SystemReport } from "@/lib/tauri";
import { tell } from "@/lib/failure";
import { useT } from "@/lib/i18n";

// A container lab that can only run here while no engine answers: its Start would fail at once,
// so the header offers what comes first, starting the engine (the core's plan's own start, as the
// setup's engine step does) or, with none installed, setting one up.

/** The installed engine the core's plan would start here: the one it sets up, else the first
 *  installed one, stopped. None when no engine is installed. */
export function startableEngine(report: SystemReport): DockerEngine | null {
  const startable = report.setup.engines.filter((o) => o.actions[0]?.kind === "startEngine").map((o) => o.engine);
  return startable.find((e) => e === report.setup.engine) ?? startable.at(0) ?? null;
}

/** Start `engine` (then the machine is read again, and Start lab comes back), or with none to
 *  start, the setup's engine step. While it starts, and while Docker Desktop waits for its
 *  agreement in its own window, a line under it says so. */
export function StartEngineButton({ engine, onRecheck }: { engine: DockerEngine | null; onRecheck?: () => void }) {
  const t = useT();
  const actions = useEngineActions(() => onRecheck?.());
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
  const note = actions.waitingForAgreement(engine)
    ? t("machine.asks.now.agreementWaiting", { app: name })
    : (actions.startError(engine) ?? (actions.starting && engine === "docker-desktop" ? t("machine.engine.startingDockerDesktop") : null));
  return (
    <div className="flex flex-col items-end gap-1.5">
      <Button
        variant="primary"
        disabled={actions.starting}
        onClick={() => {
          actions.start(engine);
        }}
      >
        <BusyLabel busy={actions.starting} label={t("labs.detail.engineStarting", { engine: name })}>
          <Play className="size-3.5" /> {t("machine.engine.start", { engine: name })}
        </BusyLabel>
      </Button>
      {note && (
        <p role="status" className="max-w-xs text-right text-[0.75rem] text-muted-foreground">
          {note}
        </p>
      )}
    </div>
  );
}
