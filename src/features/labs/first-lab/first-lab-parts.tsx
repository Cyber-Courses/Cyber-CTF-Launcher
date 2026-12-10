"use client";

import { useState } from "react";
import { Play } from "lucide-react";
import { Button } from "@/components/ui/button";
import { Panel, PanelHeader } from "@/components/ui/panel";
import { PROSE } from "@/components/ui/screen-width";
import { Spinner } from "@/components/ui/spinner";
import { AnswerForm } from "@/features/labs/objectives/answer-form";
import type { LabChallenge } from "@/lib/tauri";
import { tutorialCheck } from "@/lib/tauri";
import { cn } from "@/lib/class-names";
import { useT } from "@/lib/i18n";
import { setTutorial, startTutorialLab, useTutorial, type TutorialStage } from "@/features/labs/first-lab/tutorial-store";

// What the first lab's page has that no other imported lab's does: a Start (the lab ships in the
// app, so no folder is asked for) and an answer the launcher checks (its flag is the app's own).

/** The first lab's Start, in its page's header. */
export function TutorialStart() {
  const t = useT();
  const [busy, setBusy] = useState(false);
  return (
    <Button
      variant="primary"
      size="sm"
      data-tour="tutorial-start"
      disabled={busy}
      onClick={() => {
        setBusy(true);
        void startTutorialLab().finally(() => {
          setBusy(false);
        });
      }}
    >
      {busy ? <Spinner className="size-3.5" /> : <Play className="size-3.5" />}
      {t("tutorial.start.button")}
    </Button>
  );
}

/** The tour's steps a right answer ends: found before the tour asks for it, it isn't asked again. */
const BEFORE_FOUND: readonly TutorialStage[] = ["diagram", "box", "shell", "flag"];
/** The steps after the flag was found. */
const FOUND: readonly TutorialStage[] = ["deployment", "end", "done"];

/** The first lab's challenge, with its answer field: the flag is checked by the launcher itself,
 *  no account needed. In the tour, the right flag moves it on. */
export function TutorialObjectives({ challenges }: { challenges: LabChallenge[] }) {
  const t = useT();
  const { stage } = useTutorial();
  const [found, setFound] = useState(false);
  const submit = (_key: string, answer: string) =>
    tutorialCheck(answer).then((correct) => {
      if (correct) {
        setFound(true);
        if (BEFORE_FOUND.includes(stage)) setTutorial("deployment");
      }
      return { correct, alreadySolved: false, labCompleted: correct };
    });
  return (
    <div data-tour="tutorial-objectives">
      <Panel>
        <PanelHeader title={t("labs.objectives.title")} meta={t("labs.objectives.count", { count: challenges.length })} />
        <ol>
          {challenges.map((c) => (
            <li key={c.key} className="space-y-2.5 border-t border-border px-4 py-3 first:border-t-0">
              <p className="text-[0.8125rem] font-medium text-foreground">{c.title}</p>
              {c.prompt && <p className={cn("text-[0.8125rem] leading-relaxed whitespace-pre-line text-muted-foreground", PROSE)}>{c.prompt}</p>}
              <AnswerForm objectiveKey={c.key} title={c.title} solved={found || FOUND.includes(stage)} signedIn submit={submit} />
            </li>
          ))}
        </ol>
      </Panel>
    </div>
  );
}
