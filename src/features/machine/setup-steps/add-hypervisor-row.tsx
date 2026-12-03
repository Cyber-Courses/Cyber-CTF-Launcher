"use client";

import { StepCircle } from "@/features/machine/step-row";
import { HypervisorLogo } from "@/features/machine/hypervisor-logo";
import { providerLabel } from "@/features/machine/hypervisors";
import { vagrantActions } from "@/features/machine/setup-steps/plan";
import { ProviderReady } from "@/features/machine/setup-steps/add-ready";
import { Log } from "@/features/machine/setup-steps/parts";
import type { MachineSetupState } from "@/features/machine/setup-steps/use-machine-setup";
import { GetHypervisor, choiceNote } from "@/features/machine/setup-steps/vm-steps";
import { VagrantRequirements } from "@/features/machine/setup-steps/vagrant-step";
import { UTILITY } from "@/features/machine/setup-steps/utility-requirement";
import { useVmProvider } from "@/lib/use-vm-provider";
import type { ProviderStatus, SystemReport } from "@/lib/tauri";
import { useT } from "@/lib/i18n";

/** One hypervisor this OS can run but doesn't have: its install (or where to get it, then a
 *  re-check), then what Vagrant needs to drive it (with VMware, HashiCorp's utility too), and once all is in, its own test and "Use by
 *  default" (the Settings choice). `p` is the hypervisor as the live machine check reports it. */
export function AddHypervisorRow({ p, report, setup }: { p: ProviderStatus; report: SystemReport; setup: MachineSetupState }) {
  const t = useT();
  // An install still running (the hypervisor's own, or what Vagrant needs): the machine check may
  // already see its program, but it isn't done until the install ends; no test before that.
  const ids: (string | null)[] = [p.provider, "vagrant", p.plugin, UTILITY];
  const working = setup.installs.installing !== null && ids.includes(setup.installs.installing);
  const installed = p.hypervisor === true && setup.installs.installing !== p.provider;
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
      {!installed && <GetHypervisor choice={p} report={report} setup={setup} />}
      {installed && <VagrantRequirements choice={p} report={report} setup={setup} />}
      {installed && !working && vagrantActions(report, p.provider).length === 0 && <Ready p={p} setup={setup} />}
      <Log setup={setup} of={ids} />
    </div>
  );
}

/** The hypervisor, Vagrant and its plugin are in: test VM labs on it, and once the test passes,
 *  make it the one labs run on (unless it is already). */
function Ready({ p, setup }: { p: ProviderStatus; setup: MachineSetupState }) {
  const t = useT();
  const preferred = useVmProvider();
  const isDefault = preferred === p.provider;
  return (
    <ProviderReady
      note={t("machine.add.installed")}
      kind="vm"
      target={{ provider: p.provider, primary: isDefault }}
      isDefault={isDefault}
      onUseDefault={() => {
        setup.setHypervisor(p.provider);
      }}
    />
  );
}
