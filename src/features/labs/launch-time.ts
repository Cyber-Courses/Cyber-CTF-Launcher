import type { LabPlacement, Settings } from "@/lib/tauri";
import type { MessageKey, Vars } from "@/lib/i18n";
import type { Lab } from "@/features/labs/use-labs";

// How long a lab takes to start, for its page: how long its last start here took (kept by the
// core with the settings, `start_times`), else what its author declares (the catalogue's
// `launchMinutes`, an imported lab's `.ctf/metadata.json` `launch_minutes`).

/** A translation (`useT`'s, or `translate` outside React). */
type Translate = (key: MessageKey, vars?: Vars) => string;

/** The most a declared start time may be, in minutes (the catalogue's and the metadata's bound). */
const MAX_DECLARED_MINUTES = 600;

/** A lab's start time to show: `measured`, its last start here that went through; `estimate`, what
 *  its author declares. */
export type LaunchTime = { kind: "measured" | "estimate"; ms: number };

/** The declared start time, when it is one the catalogue allows (whole minutes, 1 to 600);
 *  anything else reads as none, never as a wrong time. */
function declared(lab: Pick<Lab, "launchMinutes">): number | null {
  const m = lab.launchMinutes;
  return typeof m === "number" && Number.isInteger(m) && m >= 1 && m <= MAX_DECLARED_MINUTES ? m * 60_000 : null;
}

/** Lab `lab`'s start time: how long its last start took where it starts again with nothing newly
 *  picked (`lastPlace`, the kind of place it last started at), else its declared estimate; null
 *  when neither is known. */
export function launchTimeOf(
  lab: Pick<Lab, "id" | "launchMinutes">,
  startTimes: Settings["startTimes"],
  lastPlace: LabPlacement | null | undefined,
): LaunchTime | null {
  // A lab, or a kind of place, may have none.
  const kept: Partial<Record<string, Partial<Record<string, number>>>> = startTimes;
  const measured = lastPlace ? kept[lab.id]?.[lastPlace.kind] : undefined;
  if (typeof measured === "number" && Number.isFinite(measured) && measured >= 0) return { kind: "measured", ms: measured };
  const estimate = declared(lab);
  return estimate === null ? null : { kind: "estimate", ms: estimate };
}

/** `ms` in whole minutes, rounded: "17 min", "< 1 min" under a minute. */
export function formatMinutes(t: Translate, ms: number): string {
  if (!Number.isFinite(ms) || ms < 60_000) return t("common.units.underAMinute");
  return t("common.units.minutes", { n: Math.round(ms / 60_000) });
}

/** The start time's words: "≈ 18 min to start" for an estimate, "Last start: 17 min" measured. */
export function launchTimeText(t: Translate, time: LaunchTime): string {
  const minutes = formatMinutes(t, time.ms);
  return time.kind === "measured" ? t("labs.detail.lastStart", { time: minutes }) : t("labs.detail.startEstimate", { time: minutes });
}
