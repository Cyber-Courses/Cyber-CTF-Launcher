"use client";

import { useRef, useState } from "react";
import { ArrowLeft, Check } from "lucide-react";
import { Button } from "@/components/ui/button";
import { PageHeader } from "@/components/ui/page-header";
import { Panel } from "@/components/ui/panel";
import { localHypervisors } from "@/features/machine/hypervisors";
import { AddProviderPick, type Picked } from "@/features/machine/setup-steps/add-provider-pick";
import { AddEngineRow } from "@/features/machine/setup-steps/add-engine-row";
import { AddHypervisorRow } from "@/features/machine/setup-steps/add-hypervisor-row";
import { enginesFor, type Engine } from "@/features/machine/setup-steps/engines";
import { useMachineSetup } from "@/features/machine/setup-steps/use-machine-setup";
import { osName } from "@/features/machine/machine-status";
import type { DockerEngine, Provider, SystemReport } from "@/lib/tauri";
import { useT } from "@/lib/i18n";
import { PendingInstallConsent } from "@/features/machine/install-asks";
import { useFitWindow } from "@/lib/use-fit-window";

/** What this machine could run but doesn't have yet, as the picker opened: the container engines
 *  of this OS the machine check didn't find, and the hypervisors it can use that aren't installed.
 *  Read once, so a provider installed from here stays listed with its test and "Use by default". */
function candidates(report: SystemReport): { engines: DockerEngine[]; hypervisors: Provider[] } {
  return {
    engines: enginesFor(report)
      .filter((e) => !report.dockerEngines.some((found) => found.engine === e.id))
      .map((e) => e.id),
    hypervisors: localHypervisors(report)
      .filter((p) => p.hypervisor !== true)
      .map((p) => p.provider),
  };
}

/** "Add a provider", in two steps: pick one of what this machine can run but doesn't have, then
 *  that provider's own way in (its install or vendor page, its log, then its own test and "Use
 *  by default"). Nothing left to install: says so. The window fits it, step by step, and
 *  centres it when made taller. The guided lab-type setup is the first run's, not this button's. */
export function AddProvider({ report, onRefresh, onClose }: { report: SystemReport; onRefresh: () => void; onClose: () => void }) {
  const t = useT();
  const setup = useMachineSetup(report, onRefresh);
  const [list] = useState(() => candidates(report));
  const [picked, setPicked] = useState<Picked | null>(null);
  const [adding, setAdding] = useState(false);
  const os = osName(report.os);
  const engines = list.engines.map((id) => enginesFor(report).find((e) => e.id === id)).filter((e): e is Engine => !!e);
  const hypervisors = list.hypervisors.map((id) => localHypervisors(report).find((p) => p.provider === id)).filter((p) => !!p);
  const nothing = engines.length === 0 && hypervisors.length === 0;
  const engine = adding && picked?.kind === "engine" ? engines.find((e) => e.id === picked.id) : undefined;
  const hypervisor = adding && picked?.kind === "hypervisor" ? hypervisors.find((p) => p.provider === picked.id) : undefined;
  const step = engine ?? hypervisor;
  const main = useRef<HTMLElement>(null);
  useFitWindow(main);
  return (
    <div className="flex min-h-0 flex-1 flex-col overflow-y-auto [scrollbar-gutter:stable_both-edges]">
      <main ref={main} className="mx-auto my-auto flex w-full max-w-2xl flex-col gap-5 px-6 pt-2 pb-6">
        <PageHeader
          title={<>{t.rich("machine.add.title", { em: (s) => <em>{s}</em> })}</>}
          lead={t(step ? "machine.add.howLead" : "machine.add.lead", { os })}
        />
        {nothing && (
          <Panel className="flex items-center gap-3 px-4 py-4">
            <Check className="size-4 shrink-0 text-success" />
            <p className="text-[0.8125rem] text-foreground">{t("machine.add.nothing", { os })}</p>
          </Panel>
        )}
        {!nothing && !step && <AddProviderPick report={report} engines={engines} hypervisors={hypervisors} picked={picked} onPick={setPicked} />}
        {step && (
          <Panel key={engine?.id ?? hypervisor?.provider} className="animate-rise-in">
            {engine && <AddEngineRow engine={engine} report={report} setup={setup} />}
            {hypervisor && <AddHypervisorRow p={hypervisor} report={report} setup={setup} />}
          </Panel>
        )}
        <PendingInstallConsent installs={setup.installs} />
        <Footer
          busy={setup.busy}
          onBack={
            step
              ? () => {
                  setAdding(false);
                }
              : null
          }
          onContinue={
            nothing || step
              ? null
              : () => {
                  setAdding(true);
                }
          }
          canContinue={!!picked}
          onClose={onClose}
        />
      </main>
    </div>
  );
}

/** Back (on the picked provider's step), and Continue to it once one is picked, or Done. */
function Footer({
  busy,
  onBack,
  onContinue,
  canContinue,
  onClose,
}: {
  busy: boolean;
  onBack: (() => void) | null;
  onContinue: (() => void) | null;
  canContinue: boolean;
  onClose: () => void;
}) {
  const t = useT();
  return (
    <div className="flex items-center justify-between gap-2 border-t border-border pt-3">
      {onBack ? (
        <Button variant="outline" size="sm" onClick={onBack} disabled={busy}>
          <ArrowLeft className="size-3.5" /> {t("machine.setup.back")}
        </Button>
      ) : (
        <span />
      )}
      {onContinue ? (
        <Button variant="primary" size="sm" onClick={onContinue} disabled={!canContinue}>
          {t("machine.steps.next.continue")}
        </Button>
      ) : (
        <Button variant="primary" size="sm" onClick={onClose} disabled={busy}>
          {t("machine.setup.done")}
        </Button>
      )}
    </div>
  );
}
