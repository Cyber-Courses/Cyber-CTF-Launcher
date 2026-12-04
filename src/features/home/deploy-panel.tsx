"use client";

import { Panel, PanelHeader } from "@/components/ui/panel";
import { Button } from "@/components/ui/button";
import { StatusDot } from "@/components/ui/status-pill";
import { StepRow } from "@/features/machine/step-row";
import type { Lab } from "@/features/labs/use-labs";
import { operationLabel } from "@/features/labs/runs/operations";
import { prettyLabId } from "@/lib/format";
import type { ActiveOperation } from "@/lib/tauri";
import { useT } from "@/lib/i18n";

/** The second column of the Overview: the labs with an operation in flight, one row each, as
 *  Running now lists the labs that are up. "Starting now" while they are all starting. */
export function DeployPanel({ ops, labs, onOpen }: { ops: ActiveOperation[]; labs: Lab[]; onOpen: (slug: string) => void }) {
  const t = useT();
  const starting = ops.every((o) => o.op === "launch");
  return (
    <Panel>
      <PanelHeader
        title={
          <>
            <StatusDot tone="warn" pulse />
            <span className="truncate">{t(starting ? "home.deploy.starting" : "home.deploy.inProgress")}</span>
          </>
        }
        meta={<span className="tabular-nums">{t("home.running.labs", { count: ops.length })}</span>}
      />
      <div className="py-1.5">
        {ops.map((o) => (
          <OperationRow key={o.labId} op={o} lab={labs.find((l) => l.id === o.labId)} onOpen={onOpen} />
        ))}
      </div>
    </Panel>
  );
}

/** One lab with an operation in flight: its title (its id made readable while the catalogue
 *  isn't in: offline), the step it is at, the operation, and a link to it when it is known. */
function OperationRow({ op, lab, onOpen }: { op: ActiveOperation; lab: Lab | undefined; onOpen: (slug: string) => void }) {
  const t = useT();
  return (
    <StepRow
      state="run"
      label={lab?.title ?? prettyLabId(op.labId)}
      detail={op.step ?? undefined}
      meta={operationLabel(op)}
      action={
        lab && (
          <Button
            variant="ghost"
            size="xs"
            onClick={() => {
              onOpen(lab.slug);
            }}
          >
            {t("home.deploy.view")}
          </Button>
        )
      }
    />
  );
}
