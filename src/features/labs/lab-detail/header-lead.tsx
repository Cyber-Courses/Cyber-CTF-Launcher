"use client";

import { StatusStrip } from "@/components/ui/page-header";
import { Badge, LevelBadge } from "@/components/ui/badge";
import { StatusDot, type Tone } from "@/components/ui/status-pill";
import { AutoStop } from "@/features/labs/lab-timers";
import { runtimeWord } from "@/features/labs/lab-detail/labels";
import { placeName, placeText, type Place } from "@/features/labs/place";
import type { LabPhase, LabState } from "@/features/labs/lab-detail/lab-state";
import { difficultyLabel, type Lab } from "@/features/labs/use-labs";
import { operationStatus } from "@/features/labs/runs/operations";
import type { LabStatus } from "@/lib/tauri";
import { useT, type T } from "@/lib/i18n";
import { useSetting } from "@/lib/use-setting";
import { settingsNow } from "@/lib/settings-store";
import { launchTimeOf, launchTimeText } from "@/features/labs/launch-time";

/** Lab `lab`'s start time, kept current as a start here records a new one. */
function useLaunchTime(lab: Lab) {
  const startTimes = useSetting(() => settingsNow().startTimes);
  const lastPlace = useSetting(() => settingsNow().lastPlaces[lab.id]);
  return launchTimeOf(lab, startTimes, lastPlace);
}

/** The page's state as one dot and one word. */
function stateWord(t: T, s: LabState): { tone: Tone; word: string; pulse?: boolean } {
  const words: Record<Exclude<LabPhase, "operation">, { tone: Tone; word: string; pulse?: boolean }> = {
    running: { tone: "ok", word: t("labs.state.running") },
    // The one word for a start, as in the list, the sidebar and the deployment panel.
    starting: { tone: "warn", word: operationStatus("launch", t), pulse: true },
    failed: { tone: "fail", word: t("labs.state.failed") },
    unknown: { tone: "warn", word: t("labs.state.unknown") },
    paused: { tone: "muted", word: t("labs.state.paused") },
    shutDown: { tone: "muted", word: t("labs.state.shutDown") },
    interrupted: { tone: "warn", word: t("labs.state.interrupted") },
    notStarted: { tone: "muted", word: t("labs.state.notStarted") },
  };
  // "operation" means an operation with a word of its own is in flight (see labState).
  return s.phase === "operation"
    ? { tone: "warn", word: s.operation ? operationStatus(s.operation, t) : t("labs.state.working"), pulse: true }
    : words[s.phase];
}

/** Under the title: the status strip (state, where, runtime, level, category, start time), the skills and
 *  the description. */
export function HeaderLead({ lab, state: s, status, place = null }: { lab: Lab; state: LabState; status?: LabStatus; place?: Place | null }) {
  const t = useT();
  const state = stateWord(t, s);
  const launchTime = useLaunchTime(lab);
  const strip: React.ReactNode[] = [
    <span key="state" className="inline-flex items-center gap-2">
      <StatusDot tone={state.tone} pulse={state.pulse} />
      <b>{state.word}</b>
    </span>,
  ];
  // Where it runs, with the engine, hypervisor, server or cloud by name.
  if (s.running && place) strip.push(<span key="where">{t("labs.detail.onWhere", { where: placeText(t, place) })}</span>);
  else if (s.parked && place && placeName(place)) strip.push(<span key="where">{placeName(place)}</span>);
  if (lab.runtime) strip.push(<span key="rt">{runtimeWord(t, s)}</span>);
  if (lab.runtime && !s.native && (s.isDocker || s.emulates))
    strip.push(
      <span key="emu" className="text-warning">
        {t("labs.detail.emulatedSlower")}
      </span>,
    );
  if (s.running && status?.expiresAt) strip.push(<AutoStop key="auto" at={status.expiresAt} />);
  if (lab.difficulty > 0)
    strip.push(
      <LevelBadge key="lvl" level={lab.difficulty}>
        {difficultyLabel(t, lab.difficulty)}
      </LevelBadge>,
    );
  // An imported lab without a category has none: no empty slot.
  if (lab.category) strip.push(<span key="cat">{lab.category}</span>);
  // How long it takes to start, while it isn't up: the last start here, else the author's estimate.
  if (lab.runtime && !s.running && launchTime) strip.push(<span key="time">{launchTimeText(t, launchTime)}</span>);

  return (
    <div className="space-y-2.5">
      <StatusStrip>
        {strip.map((node, i) => (
          <span key={i} className="inline-flex items-center gap-x-2.5">
            {i > 0 && <span aria-hidden>·</span>}
            {node}
          </span>
        ))}
      </StatusStrip>
      {lab.skills.length > 0 && (
        <div className="flex flex-wrap gap-1.5">
          {lab.skills.map((sk) => (
            <Badge key={sk.id}>{sk.name}</Badge>
          ))}
        </div>
      )}
      {lab.description && <p className="max-w-2xl text-[0.8125rem] leading-relaxed text-muted-foreground">{lab.description}</p>}
    </div>
  );
}
