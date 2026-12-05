"use client";

import { Cpu } from "lucide-react";
import { Panel, PanelHeader } from "@/components/ui/panel";
import { StatusDot } from "@/components/ui/status-pill";
import { runPlaces, type PlaceKey } from "@/features/labs/lab-runtime";
import { PLACE_ICONS } from "@/features/labs/run-place-icons";
import type { LabAnswer } from "@/features/labs/use-lab-answer";
import type { LabRuntimeInfo } from "@/features/labs/use-labs";
import { labRequirements, type LabRequirements, type LabRunOptions, type Provider, type ServerHost } from "@/lib/tauri";
import { cn } from "@/lib/class-names";
import { useT, type MessageKey, type T } from "@/lib/i18n";
import { useRead, valueOf } from "@/lib/use-read";
import { gigabytes, MIB } from "@/lib/format";

/** What a place the lab supports but the launcher isn't set up for yet tells the player to do. */
const SETUP_HINT: Partial<Record<string, MessageKey>> = {
  local_vm: "labs.detail.installHypervisor",
  server: "labs.detail.connectServer",
  cloud: "labs.detail.connectAccount",
};

/** A lab's minimum-to-run requirements, read from its spec at the catalogue's commit (null until
 *  read, or when the lab has no machines of its own). */
function useLabRequirements(labId: string, runtime: LabRuntimeInfo): LabRequirements | null {
  const { repository, commit } = runtime;
  const key = repository && commit ? `${labId}@${repository}/${commit}` : null;
  return valueOf(useRead(key, () => labRequirements(labId, repository ?? "", commit ?? ""), "reading the lab's requirements"));
}

/** A lab's lightest-to-heaviest range as its three needs, each a value and its name ("2–6" vCPU,
 *  "2.7–13 GB" RAM, "20–60 GB" disk), a single value where the ends meet. Memory, which the spec
 *  counts in MiB, is in the decimal GB the rest of the app shows (the machine's free memory). */
function requirementParts(t: T, r: LabRequirements): { value: string; name: string }[] {
  const range = (min: number | string, max: number | string) => (min === max ? String(min) : `${String(min)}–${String(max)}`);
  const gb = (mib: number) => gigabytes(mib * MIB);
  return [
    { value: range(r.min.cpus, r.max.cpus), name: t("labs.detail.reqCpu") },
    { value: t("labs.detail.reqGb", { n: range(gb(r.min.memoryMb), gb(r.max.memoryMb)) }), name: t("labs.detail.reqRam") },
    { value: t("labs.detail.reqGb", { n: range(r.min.diskGb, r.max.diskGb) }), name: t("labs.detail.reqDisk") },
  ];
}

/** One place in the panel: ready (green), configurable (amber, with what to set up), or
 *  unsupported by the lab at all (faint, "n/a"). */
function PlaceRow({ place, t, here }: { place: ReturnType<typeof runPlaces>[number]; t: T; here: boolean }) {
  const { key, state } = place;
  const Icon = PLACE_ICONS[key];
  const ready = state === "ready";
  // Supported by the lab, but the launcher isn't set up for it yet: amber, with what to do.
  const configurable = state === "configurable";
  const hint = configurable && !here ? SETUP_HINT[key] : undefined;
  return (
    <div
      aria-current={here || undefined}
      className="flex items-center gap-2.5 border-t border-border px-4 py-2 text-[0.8125rem] first:border-t-0"
      title={state === "unsupported" ? t("labs.detail.notAvailable") : hint ? t(hint) : undefined}
    >
      <Icon className={cn("size-3.5 shrink-0", ready ? "text-jewel-text" : configurable ? "text-warning" : "text-faint opacity-50")} />
      <span className={state === "unsupported" ? "text-faint" : "text-foreground"}>{t(`labs.places.${key}`)}</span>
      {here && <span className="ml-auto font-mono text-[0.6875rem] text-jewel-text">{t("labs.detail.startingHere")}</span>}
      {hint && <span className="ml-auto font-mono text-[0.6875rem] text-muted-foreground">{t(hint)}</span>}
      {state === "unsupported" && <span className="ml-auto font-mono text-[0.6875rem] text-faint">{t("labs.detail.na")}</span>}
    </div>
  );
}

/** What the lab needs: the label over the three needs, a column each (its value over its name):
 *  on one line they wrapped inside "GB disk". */
function Needs({ requirements }: { requirements: LabRequirements }) {
  const t = useT();
  return (
    <div className="space-y-1 border-t border-border px-4 py-2 text-[0.8125rem]">
      <div className="flex items-center gap-2.5">
        <Cpu className="size-3.5 shrink-0 text-faint" />
        <span className="text-muted-foreground">{t("labs.detail.systemRequirements")}</span>
      </div>
      <dl className="grid grid-cols-3 gap-x-3 pl-6">
        {requirementParts(t, requirements).map((part) => (
          <div key={part.name} className="flex min-w-0 flex-col-reverse">
            <dt className="text-[0.6875rem] text-faint">{part.name}</dt>
            <dd className="font-mono text-[0.6875rem] whitespace-nowrap text-foreground">{part.value}</dd>
          </div>
        ))}
      </dl>
    </div>
  );
}

/** Every place the lab could run and its state, once the backend's run options are read (they
 *  apply the administrator's policy, which the catalogue doesn't know): until then a line says
 *  they are being read, and a failure is said with why, never read as the catalogue's guess. A lab
 *  without a source to read them from (imported from a folder) goes by its runtime alone. */
function Places({
  runtime,
  hostArch,
  emulates,
  setup,
  read,
  starting,
}: {
  runtime: LabRuntimeInfo;
  hostArch: string;
  emulates: boolean;
  setup: { readyVms: Provider[]; hosts: ServerHost[] };
  read: LabAnswer<LabRunOptions>;
  starting: PlaceKey | null;
}) {
  const t = useT();
  if (read.pending) return <p className="px-4 py-2.5 text-[0.8125rem] text-muted-foreground">{t("labs.detail.placesReading")}</p>;
  if (read.error) return <p className="px-4 py-2.5 text-[0.8125rem] text-destructive">{t("labs.detail.placesUnread", { why: read.error })}</p>;
  return runPlaces(runtime, hostArch, emulates, { ...setup, options: read.value }).map((place) => (
    <PlaceRow key={place.key} place={place} t={t} here={place.key === starting} />
  ));
}

/** Before it runs, the aside would otherwise be empty for a VM lab: say what the lab is and
 *  where it can run, and what it needs, so the page reads as complete at rest. */
export function WhereItRunsPanel({
  labId,
  runtime,
  hostArch,
  readyVms,
  hosts,
  optionsRead,
  native,
  emulates,
  isDocker,
  meta,
  cost = null,
  starting = null,
}: {
  labId: string;
  runtime: LabRuntimeInfo;
  hostArch: string;
  /** The local hypervisors ready on this machine, so "VM here" reads as ready, not "install one". */
  readyVms: Provider[];
  /** The saved servers and cloud accounts, and the lab's run options as read (still being read,
   *  or why they couldn't be): the page's own reads, which the launch picker shows too. */
  hosts: ServerHost[];
  optionsRead: LabAnswer<LabRunOptions>;
  native: boolean;
  emulates: boolean;
  isDocker: boolean;
  meta: string;
  /** A cloud lab's estimated cost (null: none given, or not a cloud lab). */
  cost?: string | null;
  /** Where a start under way heads (marked in the list), null while none runs. */
  starting?: PlaceKey | null;
}) {
  const t = useT();
  const requirements = useLabRequirements(labId, runtime);
  return (
    <Panel>
      <PanelHeader title={t("labs.detail.whereItRuns")} meta={meta} />
      <div>
        <Places runtime={runtime} hostArch={hostArch} emulates={emulates} setup={{ readyVms, hosts }} read={optionsRead} starting={starting} />
        {requirements && <Needs requirements={requirements} />}
        {runtime.runtime === "CLOUD" && (
          <div className="border-t border-border px-4 py-2.5 text-[0.75rem] leading-relaxed text-muted-foreground">
            {cost ? t("labs.cloud.billedEstimate", { cost }) : t("labs.cloud.billedWhileRunning")}
          </div>
        )}
        {/* Another CPU only matters on this machine: a server or a cloud account runs its own. */}
        {!native && starting !== "server" && starting !== "cloud" && (
          <div className="flex items-center gap-2.5 border-t border-border px-4 py-2.5 text-[0.75rem] text-muted-foreground">
            <StatusDot tone="warn" /> {isDocker ? t("labs.detail.emulatedContainers") : emulates ? t("labs.detail.emulatedQemu") : t("labs.detail.foreignCpu")}
          </div>
        )}
      </div>
    </Panel>
  );
}
