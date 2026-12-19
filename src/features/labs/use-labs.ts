"use client";

import { useCallback, useEffect, useState } from "react";
import { apiQuery, type LabChallenge, type LabFileProblem, type Provider, type Runtime } from "@/lib/tauri";
import { catalogueFor, refreshStatus, setCatalogue, useLabState } from "@/features/labs/lab-store";
import { useWatchLabs } from "@/features/labs/lab-watch";
import { useImportedLabs } from "@/features/labs/imported-labs";
import { useKnownLabs, useRunningOf } from "@/features/labs/lab-running";
import type { T } from "@/lib/i18n";
import { describeError } from "@/lib/errors";
import { ignore } from "@/lib/failure";

export interface LabRuntimeInfo {
  runtime: Runtime;
  architectures: string[];
  providers: Provider[];
  /** The ways the lab can run, from the backend's capability flags. Absent on an older backend,
   *  where the places are derived from `runtime` instead. */
  docker?: boolean;
  vm?: boolean;
  cloud?: boolean;
  /** Its source at the pinned commit, for a cloud lab's cost estimate before it starts. */
  repository?: string;
  commit?: string;
}

/** A lab as the `labs` operation returns it (its fields are in src-tauri/src/account/api_operation.rs). */
export interface Lab {
  id: string;
  slug: string;
  title: string;
  description: string | null;
  question: string | null;
  difficulty: number;
  category: string;
  runtime: LabRuntimeInfo | null;
  /** About how many minutes the lab takes to start (1 to 600), as its author declares it; absent
   *  or null when it doesn't say. Not asked of the catalogue yet (see the `Labs` operation in
   *  src-tauri/src/account/api_operation.rs): an imported lab's metadata gives it meanwhile. */
  launchMinutes?: number | null;
  /** Skills the lab exercises (from the capabilities it targets), for grouping. */
  skills: { id: string; name: string }[];
  /** The lab asks for its network not to be drawn (finding the machines is part of it): its page
   *  then has no diagram, whatever the player's setting. Absent unless the catalogue says so. */
  hideNetworkDiagram?: boolean;
  /** A lab imported from a folder (no catalogue entry, see imported-labs): its challenges as its
   *  `.ctf/objectives.json` lists them (null without one), and the files of its `.ctf/` that
   *  can't be read. Absent for a catalogue lab. */
  imported?: { objectives: LabChallenge[] | null; problems: LabFileProblem[] };
}

/** The catalogue loaded for `reloadKey` (on mount, the one the store last loaded for it; none
 *  while a load for a new key runs: never one loaded for another sign-in state), its load error,
 *  and the labs the player completed; each lab's status is read once the catalogue is in. `retry`
 *  loads it again (after it failed). */
function useCatalogue(reloadKey: unknown) {
  const [loaded, setLoaded] = useState<{ key: unknown; labs: Lab[] } | null>(() => {
    const cached = catalogueFor(reloadKey);
    return cached && { key: reloadKey, labs: cached };
  });
  const labs = loaded && loaded.key === reloadKey ? loaded.labs : null;
  const [failure, setFailure] = useState<{ key: unknown; error: string } | null>(null);
  const [done, setDone] = useState<{ key: unknown; ids: Set<string> } | null>(null);
  const [attempt, setAttempt] = useState(0);
  const retry = useCallback(() => {
    setFailure(null);
    setAttempt((n) => n + 1);
  }, []);
  useEffect(() => {
    // Cancelled when reloadKey changes (e.g. login toggles): a response in flight from the
    // previous key must not resolve last and overwrite the newer catalogue.
    let alive = true;
    apiQuery<{ labs: Lab[] }>("labs")
      .then((d) => {
        if (!alive) return;
        setCatalogue(reloadKey, d.labs);
        setLoaded({ key: reloadKey, labs: d.labs });
        setFailure(null);
        d.labs.forEach((l) => void refreshStatus(l));
      })
      .catch((e: unknown) => {
        if (alive) setFailure({ key: reloadKey, error: describeError(e) });
      });
    // Best effort: logged out (or a backend without the query) just shows no progress.
    apiQuery<{ myCompletedLabs: string[] }>("completedLabs")
      .then((d) => {
        if (alive) setDone({ key: reloadKey, ids: new Set(d.myCompletedLabs) });
      })
      .catch(
        ignore("signed out, or a backend without the query: no progress shown", () => {
          if (alive) setDone(null);
        }),
      );
    return () => {
      alive = false;
    };
  }, [reloadKey, attempt]);
  const error = failure && failure.key === reloadKey ? failure.error : null;
  const completed = done && done.key === reloadKey ? done.ids : NONE_COMPLETED;
  return { labs, error, completed, retry };
}

const NONE_COMPLETED = new Set<string>();

/**
 * Loads the published labs from CyberBackend (and the labs imported from a folder, `imported`,
 * which it doesn't list) and tracks each lab's local runtime status
 * (running / machines / url). Shared by the Labs screen and the Home dashboard so both
 * reflect the same state (the statuses live in lab-store). `reloadKey` re-fetches the
 * catalogue when it changes; the one loaded for it before (this session) shows meanwhile, never
 * another sign-in state's.
 */
export function useLabs(reloadKey: unknown = 0) {
  const { labs, error, completed, retry } = useCatalogue(reloadKey);
  // Each lab's status, for what it says beside whether it runs (`runningOf` says that).
  const statuses = useLabState("statuses");
  // Whether each lab runs, by the rule every screen goes by.
  const runningOf = useRunningOf();
  // The labs anything is known of (read, or seen up by the scan): the catalogue may not list
  // them all (`runningUnlisted`).
  const known = useKnownLabs();
  // Labs whose status has been asked at least once (answered or not): a page can wait for its
  // first answer instead of rendering a "not started" lab that flips to running a beat later.
  const probed = useLabState("probed");
  // Watched by the core for the window, however many screens use this (see lab-watch).
  useWatchLabs(labs);
  // The labs imported from a folder: no catalogue lists them, their statuses watched the same way.
  const imported = useImportedLabs();
  useWatchLabs(imported);
  return { labs, imported, error, retry, statuses, runningOf, known, completed, refreshStatus, probed };
}

const DIFFICULTY_KEYS: Partial<Record<number, "easy" | "medium" | "hard">> = { 1: "easy", 2: "medium", 3: "hard" };
/** A difficulty's word (1 Easy, 2 Medium, 3 Hard), empty for none. */
export const difficultyLabel = (t: T, level: number) => {
  const key = DIFFICULTY_KEYS[level];
  return key ? t(`labs.difficulty.${key}`) : "";
};
