"use client";

import { StepCircle } from "@/features/machine/step-row";
import { HypervisorLogo } from "@/features/machine/hypervisor-logo";
import { providerLabel } from "@/features/machine/hypervisors";
import { vagrantActions } from "@/features/machine/setup-steps/plan";
import { ChoiceAction } from "@/components/ui/choice-card";
import type { SelfTestTarget } from "@/features/machine/self-test";
import { Log } from "@/features/machine/setup-steps/parts";
import type { MachineSetupState } from "@/features/machine/setup-steps/use-machine-setup";
import { GetHypervisor, choiceNote } from "@/features/machine/setup-steps/vm-steps";
import { VagrantRequirements } from "@/features/machine/setup-steps/vagrant-step";
import { UTILITY } from "@/features/machine/setup-steps/utility-requirement";
import type { ProviderStatus, SystemReport } from "@/lib/tauri";
import { useT } from "@/lib/i18n";

/** One hypervisor this OS can run but doesn't have, a step at a time, each with the log of its
 *  own installs only: its `install` (or where to get it, then a re-check), then what `vagrant`
 *  needs to drive it (with VMware, HashiCorp's utility too) and, once all is in, that it is (its
 *  test is the next step's). `p` is the hypervisor as the live machine check reports it. */
export function AddHypervisorRow({
  p,
  report,
  setup,
  part,
}: {
  p: ProviderStatus;
  report: SystemReport;
  setup: MachineSetupState;
  part: "install" | "vagrant";
}) {
  const t = useT();
  const installed = hypervisorInstalled(p, setup);
  return (
    <div className="space-y-3 border-t border-border px-4 py-3 first:border-t-0">
      <div className="flex items-center gap-3 text-left">
        <HypervisorLogo provider={p.provider} />
        <div className="min-w-0 flex-1">
          <p className="text-[0.8125rem] font-medium text-foreground">{providerLabel(p, report.os)}</p>
          <p className="text-[0.75rem] text-muted-foreground">{choiceNote(t, report, p)}</p>
        </div>
        {installed && <StepCircle state="done" />}
      </div>
      {part === "install" && !installed && <GetHypervisor choice={p} report={report} setup={setup} />}
      {part === "vagrant" && installed && <VagrantRequirements choice={p} report={report} setup={setup} />}
      {part === "vagrant" && hypervisorReady(p, report, setup) && (
        <ChoiceAction>
          <span className="text-[0.8125rem] text-muted-foreground">{t("machine.add.installed")}</span>
        </ChoiceAction>
      )}
      <Log setup={setup} of={part === "install" ? [p.provider] : ["vagrant", p.plugin, UTILITY]} />
    </div>
  );
}

/** The hypervisor itself is in, and its install has ended (the machine check may see a program
 *  before its install ends). */
export const hypervisorInstalled = (p: ProviderStatus, setup: MachineSetupState): boolean => p.hypervisor === true && setup.installs.installing !== p.provider;

/** What a hypervisor's installs are: its own, Vagrant, its plugin, and VMware's utility. */
const installIds = (p: ProviderStatus): (string | null)[] => [p.provider, "vagrant", p.plugin, UTILITY];

/** The hypervisor, Vagrant and its plugin are in, and none of their installs still runs (the
 *  machine check may see a program before its install ends; it isn't done until then). */
function hypervisorReady(p: ProviderStatus, report: SystemReport, setup: MachineSetupState): boolean {
  const running = setup.installs.installing;
  return p.hypervisor === true && !(running !== null && installIds(p).includes(running)) && vagrantActions(report, p.provider).length === 0;
}

/** What the test step runs on: this hypervisor once it is ready; null before. `preferred` is the
 *  default VM provider, for whether a pass says labs run here. */
export function hypervisorTarget(p: ProviderStatus, report: SystemReport, setup: MachineSetupState, preferred: string | null): SelfTestTarget | null {
  return hypervisorReady(p, report, setup) ? { provider: p.provider, primary: preferred === null || preferred === p.provider } : null;
}
