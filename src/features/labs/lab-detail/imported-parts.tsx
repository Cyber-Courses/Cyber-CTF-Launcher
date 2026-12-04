"use client";

import { ImportLab } from "@/features/labs/import-lab";
import { ReadOnlyObjectives } from "@/features/labs/objectives/read-only-objectives";
import type { Lab } from "@/features/labs/use-labs";
import { TutorialObjectives, TutorialStart } from "@/features/labs/first-lab/first-lab-parts";
import { TUTORIAL_LAB } from "@/features/labs/first-lab/tutorial-store";
import { useT } from "@/lib/i18n";

// What an imported lab's page has in place of a catalogue lab's Start and objectives. The
// tutorial's lab is the one exception among them: it ships in the app, so it starts from there
// and the launcher can check its answer.

/** An imported lab's way to start: from its folder, which only an import names, so import it
 *  again (signed in or not: it runs without Cyber CTF); the tutorial's lab has its own Start. */
export function ImportedStart({ lab }: { lab: Lab }) {
  const t = useT();
  return lab.id === TUTORIAL_LAB ? <TutorialStart /> : <ImportLab hint={t("labs.detail.importAgainHint")} />;
}

/** An imported lab's challenges, its `.ctf/objectives.json`'s: to read only, but the tutorial's
 *  lab's, which take an answer. None without that file. */
export function ImportedObjectives({ lab }: { lab: Lab }) {
  const challenges = lab.imported?.objectives;
  if (!challenges) return null;
  return lab.id === TUTORIAL_LAB ? <TutorialObjectives challenges={challenges} /> : <ReadOnlyObjectives challenges={challenges} />;
}
