"use client";

import { useEffect, useRef } from "react";
import { ChoiceAction } from "@/components/ui/choice-card";
import { StepCircle } from "@/features/machine/step-row";
import { EngineLogo } from "@/features/machine/engine-logo";
import { EngineAction } from "@/features/machine/setup-steps/engine-action";
import { EngineHints } from "@/features/machine/setup-steps/engine-hints";
import { engineName, enginesFor, type Engine } from "@/features/machine/setup-steps/engines";
import { Log } from "@/features/machine/setup-steps/parts";
import { useEngineActions } from "@/features/machine/setup-steps/use-engine-actions";
import type { SelfTestTarget } from "@/features/machine/self-test";
import type { MachineSetupState } from "@/features/machine/setup-steps/use-machine-setup";
import { machineSelftestPrefetch, type SystemReport } from "@/lib/tauri";
import { ignore } from "@/lib/failure";
import { useT } from "@/lib/i18n";

/** One container engine this OS can run but doesn't have: its install (or where to get it, then
 *  a re-check), its log, and once the machine check finds it, that it is in (its test is the next
 *  step's). */
export function AddEngineRow({ engine, report, setup }: { engine: Engine; report: SystemReport; setup: MachineSetupState }) {
  const t = useT();
  const found = foundEngine(report, engine.id, setup);
  const actions = useEngineActions(setup.onRefresh);
  return (
    <div className="space-y-3 border-t border-border px-4 py-3 first:border-t-0">
      <div className="flex items-center gap-3 text-left">
        <EngineLogo engine={engine} />
        <div className="min-w-0 flex-1">
          <p className="text-[0.8125rem] font-medium text-foreground">{engine.name}</p>
          <p className="text-[0.75rem] text-muted-foreground">{t(engine.note)}</p>
        </div>
        {found && <StepCircle state="done" />}
      </div>
      {found ? (
        <Installed engineId={engine.id} running={found.running} />
      ) : (
        <>
          <ChoiceAction>
            <EngineAction report={report} setup={setup} choice={engine} engines={enginesFor(report)} actions={actions} />
          </ChoiceAction>
          {setup.installs.installerOpened && <EngineHints report={report} choice={engine} installerOpened busy={false} tried={false} />}
        </>
      )}
      <Log setup={setup} of={["docker"]} />
    </div>
  );
}

/** The engine as the machine check found it, once its install (if one runs) has ended: the check
 *  may see it before then, but it isn't done until the install is. */
function foundEngine(report: SystemReport, id: Engine["id"], setup: MachineSetupState) {
  return setup.installs.installing === "docker" ? undefined : report.dockerEngines.find((e) => e.engine === id);
}

/** What the test step runs on: the engine's own context, once it is in and running; null before. */
export function engineTarget(report: SystemReport, id: Engine["id"], setup: MachineSetupState): SelfTestTarget | null {
  const found = foundEngine(report, id, setup);
  return found?.running ? { provider: id, context: found.context, primary: found.current } : null;
}

/** The container test's image fetched ahead of it on the engine `id` being added (its own
 *  context), once that engine runs: on the current engine it would be downloaded for nothing. */
export function useEnginePrefetch(report: SystemReport, id: Engine["id"] | undefined, setup: MachineSetupState) {
  const context = id ? engineTarget(report, id, setup)?.context : undefined;
  const fetched = useRef<string | null | undefined>(undefined);
  useEffect(() => {
    if (context === undefined || fetched.current === context) return;
    fetched.current = context;
    machineSelftestPrefetch("docker", null, context).catch(ignore("a head start only; the self-test pulls the image when it runs"));
  }, [context]);
}

/** The engine is here: in and running (on to its test), or not running yet. */
function Installed({ engineId, running }: { engineId: Engine["id"]; running: boolean }) {
  const t = useT();
  return (
    <ChoiceAction>
      <span className="text-[0.8125rem] text-muted-foreground">
        {running ? t("machine.add.installed") : t("machine.engine.notRunning", { engine: engineName(engineId) })}
      </span>
    </ChoiceAction>
  );
}
