"use client";

import { Button } from "@/components/ui/button";
import { ChoiceAction } from "@/components/ui/choice-card";
import { LogConsole } from "@/components/ui/log-console";
import { StatusDot } from "@/components/ui/status-pill";
import { type ProviderStatus, type SystemReport } from "@/lib/tauri";
import { providerLabel } from "@/features/machine/hypervisors";
import { BusyLabel, Log } from "@/features/machine/setup-steps/parts";
import { chosenHypervisor, hypervState } from "@/features/machine/setup-steps/steps";
import { MachineSetupState } from "@/features/machine/setup-steps/use-machine-setup";
import { GetHypervisor } from "@/features/machine/setup-steps/vm-steps";
import { unavailableText } from "@/features/machine/unavailable";
import { HYPERV_RIGHTS, useAddonInstall } from "@/features/machine/hypervisor-addons";
import { useT } from "@/lib/i18n";

/** Hyper-V's own step, after the hypervisor's choice (Windows, where it is offered): turned on by
 *  the setup (then Windows restarts), then this account allowed to manage it, which Vagrant needs
 *  for every command. Nothing to do when another hypervisor was picked. */
export function HypervStep({ report, setup }: { report: SystemReport; setup: MachineSetupState }) {
  const t = useT();
  const choice = chosenHypervisor(report, setup);
  const state = hypervState(report, setup.hypervisor);
  if (!choice || state === "notChosen") {
    return (
      <p className="text-[0.8125rem] text-muted-foreground">{t("machine.vm.hypervNotChosen", { name: choice ? providerLabel(choice, report.os) : "—" })}</p>
    );
  }
  return (
    <div className="space-y-3">
      {(state === "off" || state === "needsRestart") && <GetHypervisor choice={choice} report={report} setup={setup} />}
      {state === "needsRights" && <AllowHyperv choice={choice} setup={setup} />}
      {state === "ready" && (
        <p className="flex items-center gap-2 text-[0.8125rem] text-foreground">
          <StatusDot tone="ok" /> {t("machine.vm.hypervReady")}
        </p>
      )}
      <Log setup={setup} of={[choice.provider]} />
    </div>
  );
}

/** Hyper-V on, but this account may not manage it (an elevated token or Hyper-V Administrators):
 *  one Windows permission prompt adds it to Hyper-V Administrators, as Settings does; it takes
 *  effect at the next sign-in, which the log then says. */
function AllowHyperv({ choice, setup }: { choice: ProviderStatus; setup: MachineSetupState }) {
  const t = useT();
  const { installing, log, allowHyperv } = useAddonInstall(setup.onRefresh);
  return (
    <>
      <ChoiceAction>
        <span className="text-[0.8125rem] text-muted-foreground">{choice.reason && unavailableText(choice.reason, t)}</span>
        <Button variant="primary" size="sm" className="shrink-0" disabled={installing !== null || setup.busy} onClick={allowHyperv}>
          <BusyLabel busy={installing === HYPERV_RIGHTS} label={t("settings.hypervisor.allowingHyperv")}>
            {t("settings.hypervisor.allowHyperv")}
          </BusyLabel>
        </Button>
      </ChoiceAction>
      {log && <LogConsole lines={log} running={installing !== null} />}
    </>
  );
}
