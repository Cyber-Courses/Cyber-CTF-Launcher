"use client";

import { useState } from "react";
import { Upload } from "lucide-react";
import { Button } from "@/components/ui/button";
import { labLocal, serverList, systemCheck, type LocalLab, type SystemReport } from "@/lib/tauri";
import { isCloudProvider } from "@/lib/tauri/cloud";
import { getVmProvider } from "@/lib/settings";
import { pickFolder } from "@/lib/pickers";
import { useT } from "@/lib/i18n";
import { ignore, tell } from "@/lib/failure";
import { notify } from "@/lib/notify";
import { importedRuntime, refreshImported } from "@/features/labs/imported-labs";
import { importLaunch } from "@/features/labs/lab-operations";
import { isContainerLab } from "@/features/labs/lab-runtime";
import { StartDialog } from "@/features/labs/lab-detail/start-lab-button";
import { asksWhere, useRunTarget, vmsHereOf } from "@/features/labs/lab-detail/use-run-target";
import { localVmPick, type RunTarget } from "@/features/labs/run-target";
import { CANCELLED, hypervisorAmong } from "@/features/labs/use-lab-actions";
import { preferredFirst } from "@/features/machine/hypervisors";
import { useAction } from "@/lib/use-action";

/** A folder picked to import: its lab as read, and what is ready on this machine (null when the
 *  check failed: the launcher's own answer decides then). */
type Picked = { path: string; lab: LocalLab; report: SystemReport | null };

/** The hypervisors ready here, the one Settings chose first. */
const readyVmsOf = (report: SystemReport | null) => preferredFirst(report?.readyHypervisors ?? [], getVmProvider());

/** Reads the lab in folder `path` and what it could run on, and whether there is a place to
 *  choose, as Start asks for a catalogue lab. */
async function readFolder(path: string): Promise<{ picked: Picked; asks: boolean }> {
  const [lab, report, servers] = await Promise.all([
    labLocal(path),
    systemCheck().catch(ignore("the launch says what isn't ready here")),
    serverList().catch(ignore("the import then starts on this computer")),
  ]);
  const vmsHere = vmsHereOf(importedRuntime(lab.runtime), readyVmsOf(report ?? null), lab.options);
  const engines = lab.runtime === "DOCKER" ? (report?.dockerEnginesRunning ?? []) : [];
  return { picked: { path, lab, report: report ?? null }, asks: asksWhere({ hosts: servers?.hosts ?? [], vmsHere, engines }) };
}

/** The import's steps: the folder picked and read, where it runs asked when there is a choice
 *  (`asking`), then its start, `step` being the last line of its log while `busy`. */
function useImport() {
  const t = useT();
  const [busy, setBusy] = useState(false);
  const [step, setStep] = useState<string | null>(null);
  const [asking, setAsking] = useState<Picked | null>(null);

  const start = async ({ path, lab, report }: Picked, target: RunTarget) => {
    setBusy(true);
    try {
      const vm = localVmPick(target);
      const host = target.kind === "host" ? target.id : null;
      const asked = lab.runtime === "VM" && host === null && !vm && report ? await hypervisorAmong(lab.name, lab.options, report) : null;
      if (asked === CANCELLED) return;
      const here = target.kind === "local" ? target : undefined;
      const where = {
        host,
        vmProvider: vm?.provider ?? asked ?? undefined,
        ports: here?.ports ?? null,
        perMachineVm: vm?.perMachine ?? false,
        containerService: vm?.service ?? false,
        engine: here?.engine,
      };
      const server = host !== null && !isCloudProvider((await serverList()).hosts.find((h) => h.id === host)?.provider) ? host : null;
      if (!(await importLaunch(path, where, server, setStep))) return;
      void notify(t("labs.import.started"));
      // Installed now: its page has what its folder defines.
      await refreshImported({ fresh: true });
    } catch (e) {
      tell(t("labs.import.failed"))(e);
    } finally {
      setBusy(false);
      setStep(null);
    }
  };

  // Guarded from the click, the folder picker included (busy is only set once a folder is
  // picked): a click while the picker is open or the import runs starts nothing.
  const pick = useAction(async () => {
    try {
      const path = await pickFolder({ title: t("labs.import.pick") });
      if (path === null) return;
      setBusy(true);
      setStep(null);
      const { picked, asks } = await readFolder(path);
      if (asks) setAsking(picked);
      else await start(picked, { kind: "local" });
    } catch (e) {
      tell(t("labs.import.failed"))(e);
    } finally {
      setBusy(false);
    }
  });

  return { busy, step, asking, setAsking, pick, start };
}

/** Imports a lab from a local folder (one holding an isoloom.yml) and starts it, outside the
 *  catalogue and the backend: for running a lab that is not published yet (a lab author's own, a
 *  lab under test). Where it runs is asked as for a catalogue lab, when there is a choice. The
 *  started lab appears in the running labs by its derived `local-<name>` id, driven by the
 *  ordinary lab controls, its page showing what its `.ctf/` folder defines. `hint`: the button's
 *  tooltip. */
export function ImportLab({ hint }: { hint?: string } = {}) {
  const t = useT();
  const { busy, step, asking, setAsking, pick, start } = useImport();
  return (
    <div className="flex min-w-0 items-center gap-2">
      {busy && step && <span className="hidden max-w-60 truncate font-mono text-[0.6875rem] text-muted-foreground md:inline">{step}</span>}
      <Button
        variant="outline"
        size="sm"
        onClick={() => {
          pick.run();
        }}
        disabled={busy || asking !== null}
        title={hint}
      >
        <Upload className="size-3.5" />
        {busy ? t("labs.import.importing") : t("labs.import.button")}
      </Button>
      {asking && (
        <WhereToImport
          picked={asking}
          onClose={() => {
            setAsking(null);
          }}
          onStart={(target) => {
            setAsking(null);
            void start(asking, target);
          }}
        />
      )}
    </div>
  );
}

/** "Where should it run?", for the lab of a folder picked to import. */
function WhereToImport({ picked: { lab, report }, onClose, onStart }: { picked: Picked; onClose: () => void; onStart: (target: RunTarget) => void }) {
  const runtime = importedRuntime(lab.runtime);
  const run = useRunTarget({ id: lab.id, runtime }, readyVmsOf(report), report?.dockerEngine ?? null, report?.dockerEnginesRunning ?? [], lab);
  return (
    <StartDialog
      lab={{ title: lab.name }}
      run={run}
      isDocker={isContainerLab(runtime)}
      busy={false}
      dockerRunning={report ? report.dockerRunning : null}
      onClose={onClose}
      onStart={onStart}
    />
  );
}
