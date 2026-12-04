"use client";

import { Choice, ChoiceGrid } from "@/components/ui/choice-card";
import { EngineLogo } from "@/features/machine/engine-logo";
import { HypervisorLogo } from "@/features/machine/hypervisor-logo";
import { providerLabel } from "@/features/machine/hypervisors";
import { type Engine } from "@/features/machine/setup-steps/engines";
import { choiceNote } from "@/features/machine/setup-steps/vm-steps";
import type { ProviderStatus, SystemReport } from "@/lib/tauri";
import { useT } from "@/lib/i18n";

/** The provider "Add a provider" works on: a container engine, or a hypervisor. */
export type Picked = { kind: "engine"; id: Engine["id"] } | { kind: "hypervisor"; id: ProviderStatus["provider"] };

/** "Add a provider"'s first step: the providers this machine can add, to pick one; nothing is
 *  installed here, the next step shows the picked one's own way in. */
export function AddProviderPick({
  report,
  engines,
  hypervisors,
  picked,
  onPick,
}: {
  report: SystemReport;
  engines: Engine[];
  hypervisors: ProviderStatus[];
  picked: Picked | null;
  onPick: (p: Picked) => void;
}) {
  const t = useT();
  return (
    <div className="space-y-5">
      {engines.length > 0 && (
        <Group title={t("machine.add.engines")} meta={t("machine.add.enginesMeta")}>
          {engines.map((e) => (
            <Choice
              key={e.id}
              selected={picked?.kind === "engine" && picked.id === e.id}
              onSelect={() => {
                onPick({ kind: "engine", id: e.id });
              }}
              mark={<EngineLogo engine={e} />}
              title={e.name}
              note={t(e.note)}
            />
          ))}
        </Group>
      )}
      {hypervisors.length > 0 && (
        <Group title={t("machine.add.hypervisors")} meta={t("machine.add.hypervisorsMeta")}>
          {hypervisors.map((p) => (
            <Choice
              key={p.provider}
              selected={picked?.kind === "hypervisor" && picked.id === p.provider}
              onSelect={() => {
                onPick({ kind: "hypervisor", id: p.provider });
              }}
              mark={<HypervisorLogo provider={p.provider} />}
              title={providerLabel(p, report.os)}
              note={choiceNote(t, report, p)}
            />
          ))}
        </Group>
      )}
    </div>
  );
}

/** A kind of provider: its name, what it runs, and its options. */
function Group({ title, meta, children }: { title: string; meta: string; children: React.ReactNode }) {
  return (
    <section className="space-y-2">
      <div className="flex items-baseline justify-between gap-3">
        <h3 className="text-[0.8125rem] font-medium text-foreground">{title}</h3>
        <span className="font-mono text-[0.6875rem] text-faint">{meta}</span>
      </div>
      <ChoiceGrid>{children}</ChoiceGrid>
    </section>
  );
}
