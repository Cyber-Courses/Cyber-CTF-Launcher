"use client";

import { useEffect, useSyncExternalStore } from "react";
import { importedLabs, type ImportedLab, type Runtime } from "@/lib/tauri";
import { IMPORTED_LAB_PREFIX } from "@/lib/tauri/generated/LabIds";
import type { Lab, LabRuntimeInfo } from "@/features/labs/use-labs";
import { refreshStatus, useLabState } from "@/features/labs/lab-store";
import { useDeployingLabs } from "@/features/labs/runs/operations";
import { structurallyEqual } from "@/lib/equal";
import { warn } from "@/lib/failure";
import { registerReset } from "@/lib/module-state";

// The labs imported from a folder (Labs > Import a lab) installed here. No catalogue lists them:
// what their page shows comes from their own `.ctf/` folder, read by the core from the installed
// copy (`imported_labs`), how they run included.

/** Whether `id` is an imported lab's (`local-<name>`, the core's `IMPORTED_LAB_PREFIX`). */
export const isImportedId = (id: string) => id.startsWith(IMPORTED_LAB_PREFIX);

/** How an imported lab runs (`runtime`, by its spec), as the pages read a lab's. Where it can run
 *  isn't here: the import asks it of the folder (`labLocal`). */
export const importedRuntime = (runtime: Runtime): LabRuntimeInfo => ({
  runtime,
  architectures: [],
  providers: [],
  docker: runtime === "DOCKER",
  vm: runtime === "VM",
  cloud: runtime === "CLOUD",
});

/** An imported lab as the pages read a lab: its id for a slug, its `.ctf/metadata.json`'s title
 *  (else its spec's name), description, category, difficulty, start time and capabilities when it gives them,
 *  none of them when it doesn't. No question: its challenges are its `.ctf/objectives.json`'s. */
export function importedLab(i: ImportedLab): Lab {
  const m = i.metadata;
  return {
    id: i.id,
    slug: i.id,
    title: m?.title ?? i.name,
    description: m?.description ?? null,
    question: null,
    difficulty: m?.difficulty ?? 0,
    category: m?.category ?? "",
    launchMinutes: m?.launchMinutes ?? null,
    runtime: importedRuntime(i.runtime),
    skills: (m?.capabilities ?? []).map((c) => ({ id: c, name: c })),
    imported: { objectives: i.objectives, problems: i.problems },
  };
}

/** The imported labs as last read (null until the first read answers). */
let labs: Lab[] | null = null;
let reading: Promise<void> | null = null;
const listeners = new Set<() => void>();

registerReset(() => {
  labs = null;
  reading = null;
  latest += 1;
});

function subscribe(cb: () => void) {
  listeners.add(cb);
  return () => {
    listeners.delete(cb);
  };
}

/** The newest read started: an older one that answers after it started is dropped. */
let latest = 0;

/**
 * Reads the imported labs again, then each one's status. A read under way is joined, unless the
 * read is `fresh`: asked right after an import or a removal, it always starts, since the one
 * under way may have listed the labs before that change, and only the newest read is kept.
 */
export function refreshImported({ fresh = false }: { fresh?: boolean } = {}): Promise<void> {
  if (reading && !fresh) return reading;
  const mine = ++latest;
  const read = importedLabs()
    .then((list) => {
      if (mine !== latest) return;
      const next = list.map(importedLab);
      if (!structurallyEqual(labs, next)) {
        labs = next;
        for (const l of listeners) l();
      }
      next.forEach((l) => void refreshStatus(l));
    })
    .catch(
      warn("reading the labs imported from a folder", () => {
        if (labs === null) {
          labs = [];
          for (const l of listeners) l();
        }
      }),
    )
    .finally(() => {
      if (reading === read) reading = null;
    });
  reading = read;
  return read;
}

/**
 * The labs imported from a folder installed here (null until first read). Read again whenever a
 * lab with an imported id starts deploying or shows up running or stops (one imported just now,
 * here or from another window), not on a timer. Not read at all while `enabled` is false.
 */
export function useImportedLabs(enabled = true): Lab[] | null {
  const shown = useSyncExternalStore(
    subscribe,
    () => labs,
    () => labs,
  );
  const deploying = useDeployingLabs(enabled);
  const scanned = useLabState("scanRunning");
  const key = [...deploying, ...scanned].filter(isImportedId).sort().join(",");
  useEffect(() => {
    if (enabled) void refreshImported();
  }, [enabled, key]);
  return shown;
}
