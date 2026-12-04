"use client";

import { useRef, useState } from "react";
import { ArrowLeft, Check } from "lucide-react";
import { Button } from "@/components/ui/button";
import { ChoiceActionInCard } from "@/components/ui/choice-card";
import { PageHeader } from "@/components/ui/page-header";
import { Panel } from "@/components/ui/panel";
import { localHypervisors } from "@/features/machine/hypervisors";
import { AddProviderPick, type Picked } from "@/features/machine/setup-steps/add-provider-pick";
import { AddEngineRow, engineTarget } from "@/features/machine/setup-steps/add-engine-row";
import { AddHypervisorRow, hypervisorInstalled, hypervisorTarget } from "@/features/machine/setup-steps/add-hypervisor-row";
import { ProviderTest } from "@/features/machine/setup-steps/add-ready";
import { enginesFor, type Engine } from "@/features/machine/setup-steps/engines";
import { useEngineActions } from "@/features/machine/setup-steps/use-engine-actions";
import { useMachineSetup, type MachineSetupState } from "@/features/machine/setup-steps/use-machine-setup";
import { osName } from "@/features/machine/machine-status";
import type { SelfTestResult } from "@/features/machine/self-test";
import type { DockerEngine, Provider, ProviderStatus, SystemReport } from "@/lib/tauri";
import { useT, type MessageKey } from "@/lib/i18n";
import { useVmProvider } from "@/lib/use-vm-provider";
import { useFitWindow } from "@/lib/use-fit-window";
import { cn } from "@/lib/class-names";
import { PendingInstallConsent } from "@/features/machine/install-asks";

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

/** The window's steps, in order: pick a provider, add it, then for a hypervisor what Vagrant
 *  needs to drive it (its own step, as in the first setup: each step's log is its own), test it. */
type Step = "pick" | "add" | "vagrant" | "test";
const ENGINE_STEPS: Step[] = ["pick", "add", "test"];
const HYPERVISOR_STEPS: Step[] = ["pick", "add", "vagrant", "test"];
const LEADS: Record<Step, MessageKey> = {
  pick: "machine.add.lead",
  add: "machine.add.howLead",
  vagrant: "machine.add.vagrantLead",
  test: "machine.add.testLead",
};

/** "Add a provider", in steps as the first setup has them: pick one of what this machine can
 *  run but doesn't have, then that provider's own way in (its install or vendor page, its log),
 *  then its test, and once it passes "Use by default". Nothing left to install: says so. The
 *  window fits each step, and centres it when made taller. The guided lab-type setup is the first
 *  run's, not this button's. */
export function AddProvider({ report, onRefresh, onClose }: { report: SystemReport; onRefresh: () => void; onClose: () => void }) {
  const t = useT();
  const setup = useMachineSetup(report, onRefresh);
  const [list] = useState(() => candidates(report));
  const [picked, setPicked] = useState<Picked | null>(null);
  const [step, setStep] = useState<Step>("pick");
  const [result, setResult] = useState<SelfTestResult>("idle");
  const main = useRef<HTMLElement>(null);
  // The test step: wide enough for its diagram beside its steps, as the first setup's.
  useFitWindow(main, { width: step === "test" ? 1040 : 760 });
  const os = osName(report.os);
  const engines = list.engines.map((id) => enginesFor(report).find((e) => e.id === id)).filter((e): e is Engine => !!e);
  const hypervisors = list.hypervisors.map((id) => localHypervisors(report).find((p) => p.provider === id)).filter((p) => !!p);
  const nothing = engines.length === 0 && hypervisors.length === 0;
  const engine = picked?.kind === "engine" ? engines.find((e) => e.id === picked.id) : undefined;
  const hypervisor = picked?.kind === "hypervisor" ? hypervisors.find((p) => p.provider === picked.id) : undefined;
  const steps = picked?.kind === "hypervisor" ? HYPERVISOR_STEPS : ENGINE_STEPS;
  const at = steps.indexOf(step);
  const go = (to: Step) => () => {
    setStep(to);
  };
  // Each step moves on once its own part is in: the provider, then (a hypervisor) Vagrant's.
  const canContinue =
    step === "pick" ? !!picked : step === "add" && hypervisor ? hypervisorInstalled(hypervisor, setup) : !!testTarget(report, setup, engine, hypervisor, null);
  return (
    <div className="flex min-h-0 flex-1 flex-col overflow-y-auto [scrollbar-gutter:stable_both-edges]">
      <main ref={main} className={cn("mx-auto my-auto flex w-full flex-col gap-5 px-6 pt-2 pb-6", step === "test" ? "max-w-4xl" : "max-w-2xl")}>
        <PageHeader title={<>{t.rich("machine.add.title", { em: (s) => <em>{s}</em> })}</>} lead={t(LEADS[step], { os })} />
        {nothing ? <NothingLeft os={os} /> : <Progress steps={steps} at={at} />}
        {!nothing && step === "pick" && <AddProviderPick report={report} engines={engines} hypervisors={hypervisors} picked={picked} onPick={setPicked} />}
        {(step === "add" || step === "vagrant") && (
          <Panel key={`${step}-${engine?.id ?? hypervisor?.provider ?? ""}`} className="animate-rise-in">
            <ChoiceActionInCard value>
              {engine && <AddEngineRow engine={engine} report={report} setup={setup} />}
              {hypervisor && <AddHypervisorRow p={hypervisor} report={report} setup={setup} part={step === "add" ? "install" : "vagrant"} />}
            </ChoiceActionInCard>
          </Panel>
        )}
        <PendingInstallConsent installs={setup.installs} />
        {step === "test" && <TestStep report={report} setup={setup} engine={engine} hypervisor={hypervisor} result={result} onResult={setResult} />}
        <Footer
          // A test running: it ends before the window moves (its VM or containers come down).
          busy={setup.busy || result === "running"}
          onBack={at > 0 ? go(steps[at - 1]) : null}
          onContinue={nothing || step === "test" ? null : go(steps[at + 1])}
          canContinue={canContinue}
          onClose={onClose}
        />
      </main>
    </div>
  );
}

/** Everything this machine can run is in: says so, in place of the steps. */
function NothingLeft({ os }: { os: string }) {
  const t = useT();
  return (
    <Panel className="flex items-center gap-3 px-4 py-4">
      <Check className="size-4 shrink-0 text-success" />
      <p className="text-[0.8125rem] text-foreground">{t("machine.add.nothing", { os })}</p>
    </Panel>
  );
}

/** What the test step runs on, once the picked provider is in (and an engine runs); null before. */
function testTarget(
  report: SystemReport,
  setup: MachineSetupState,
  engine: Engine | undefined,
  hypervisor: ProviderStatus | undefined,
  preferred: string | null,
) {
  if (engine) return engineTarget(report, engine.id, setup);
  if (hypervisor) return hypervisorTarget(hypervisor, report, setup, preferred);
  return null;
}

/** The picked provider's test, and "Use by default" once it passes: an engine becomes the
 *  context labs use, a hypervisor the Settings choice. */
function TestStep({
  report,
  setup,
  engine,
  hypervisor,
  result,
  onResult,
}: {
  report: SystemReport;
  setup: MachineSetupState;
  engine: Engine | undefined;
  hypervisor: ProviderStatus | undefined;
  result: SelfTestResult;
  onResult: (r: SelfTestResult) => void;
}) {
  const preferred = useVmProvider();
  const actions = useEngineActions(setup.onRefresh);
  const target = testTarget(report, setup, engine, hypervisor, preferred);
  if (!target) return null;
  return (
    <section className="animate-rise-in">
      <ProviderTest
        kind={engine ? "docker" : "vm"}
        target={target}
        result={result}
        onResult={onResult}
        isDefault={engine ? target.primary === true : preferred === hypervisor?.provider}
        busy={actions.switching}
        onUseDefault={() => {
          if (engine) actions.switchTo(engine.id);
          else if (hypervisor) setup.setHypervisor(hypervisor.provider);
        }}
      />
    </section>
  );
}

/** Where the window is: one segment per step, filled up to the current one (as the first
 *  setup's). */
function Progress({ steps, at }: { steps: Step[]; at: number }) {
  return (
    <div className="flex gap-1" aria-hidden>
      {steps.map((s, n) => (
        <div key={s} className={cn("h-1 flex-1 rounded-full transition-colors", n <= at ? "meter-fill" : "bg-border")} />
      ))}
    </div>
  );
}

/** Back (past the first step), and Continue to the next step once it can, or Done. */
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
        <Button variant="primary" size="sm" onClick={onContinue} disabled={!canContinue || busy}>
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
