"use client";

import { type SystemReport } from "@/lib/tauri";
import { EngineLogo } from "@/features/machine/engine-logo";
import { engineBadge, enginesFor } from "@/features/machine/setup-steps/engines";
import { EngineAction } from "@/features/machine/setup-steps/engine-action";
import { EngineHints } from "@/features/machine/setup-steps/engine-hints";
import { Log } from "@/features/machine/setup-steps/parts";
import { Choice, ChoiceAction, ChoiceGrid } from "@/components/ui/choice-card";
import { StatusDot } from "@/components/ui/status-pill";
import { chosenEngine, isDockerReady } from "@/features/machine/setup-steps/steps";
import { engineActions } from "@/features/machine/setup-steps/plan";
import { useEngineActions } from "@/features/machine/setup-steps/use-engine-actions";
import { MachineSetupState } from "@/features/machine/setup-steps/use-machine-setup";
import { useT } from "@/lib/i18n";

// The container path's two steps: pick an engine (`docker`), then set it up (`engine`): install
// it, start it, or make Docker use it, as the core's plan says.

/** The engine's choice. One engine is enough; the pick lives in the setup state, so the next
 *  step sets up this one. */
export function EngineStep({ report, setup }: { report: SystemReport; setup: MachineSetupState }) {
  const t = useT();
  const engines = enginesFor(report);
  const recommended = report.setup.recommendedEngine;
  const choice = chosenEngine(report, setup);
  return (
    <div className="space-y-3">
      <ChoiceGrid>
        {engines.map((e) => (
          <Choice
            key={e.id}
            selected={e.id === choice.id}
            onSelect={() => {
              setup.setEngine(e.id);
            }}
            mark={<EngineLogo engine={e} />}
            title={e.name}
            note={t(e.note)}
            badge={engineBadge(report, e.id, recommended)}
          />
        ))}
      </ChoiceGrid>
      <EngineTrademarks />
    </div>
  );
}

/** The picked engine's setup: what the core's plan has left for it (install, start, switch to it,
 *  or its vendor's page), the notes while Docker isn't ready, and the log; once it is the engine
 *  Docker uses, says so. */
export function EngineSetupStep({ report, setup }: { report: SystemReport; setup: MachineSetupState }) {
  const t = useT();
  const ready = isDockerReady(report);
  const engines = enginesFor(report);
  const choice = chosenEngine(report, setup);
  const actions = useEngineActions(setup.onRefresh);
  // The core's plan has nothing left for it: it is the engine Docker uses.
  const inUse = engineActions(report, choice.id).length === 0;
  return (
    <div className="space-y-3">
      <div className="flex items-center gap-3">
        <EngineLogo engine={choice} />
        <span className="text-[0.875rem] font-medium text-foreground">{choice.name}</span>
      </div>
      {inUse && ready ? (
        <p className="flex items-center gap-2 text-[0.8125rem] text-foreground">
          <StatusDot tone="ok" /> {t("machine.engine.ready", { engine: choice.name })}
        </p>
      ) : (
        !inUse && (
          <ChoiceAction>
            <EngineAction report={report} setup={setup} choice={choice} engines={engines} actions={actions} />
          </ChoiceAction>
        )
      )}
      {!ready && (
        <EngineHints
          report={report}
          choice={choice}
          installerOpened={setup.installs.installerOpened}
          busy={actions.starting}
          tried={actions.startTried(choice.id)}
        />
      )}
      <Log setup={setup} of={["docker"]} />
    </div>
  );
}

function EngineTrademarks() {
  const t = useT();
  return <p className="pt-1 text-left text-[0.6875rem] leading-relaxed text-faint">{t("machine.engine.trademarks")}</p>;
}
