"use client";

import { useEffect, type ReactNode } from "react";
import { Button } from "@/components/ui/button";
import { CopyValue } from "@/components/ui/copy-value";
import { Spinner } from "@/components/ui/spinner";
import { useT } from "@/lib/i18n";
import { Bubble, Spotlight, bubblePlace, said } from "@/features/tutorial/tour-parts";
import { TUTORIAL_LAB, setTutorial, useTutorial } from "@/features/labs/first-lab/tutorial-store";
import { useTourTarget } from "@/features/tutorial/use-tour-target";

/** The command the tour gives: the first lab's one machine is `web`. */
const COMMAND = "curl http://web";

const skip = () => {
  setTutorial("dismissed");
};

/** The window's size now: read when a bubble is placed (the target is followed as it moves). */
const win = () => ({ width: window.innerWidth, height: window.innerHeight });

type Ways = { /** Opens the first lab's page. */ onOpenLab: () => void; /** Opens the Labs list. */ onOpenLabs: () => void };

/**
 * The tutorial's tour over the main window: a bubble for the step the player is at, and a light
 * on the part of the page it is about, found by its `data-tour` mark. It goes from the Labs list
 * (the first lab's row) to the lab's page: its Start, its network, its attack box and shell, its
 * objective (where the flag is pasted), how it was deployed, and Pause and Delete. Nothing is
 * blocked: what is lit is the page's own, and the tour follows what the player does with it.
 */
export function TutorialTour({ onOpenLab, onOpenLabs }: Ways) {
  const { stage, line } = useTutorial();
  if (stage === "labs") return <PickTheLab onOpenLabs={onOpenLabs} />;
  if (stage === "start") return <StartTheLab onOpenLab={onOpenLab} />;
  if (stage === "starting") return <Starting line={line} />;
  if (stage === "diagram" || stage === "box" || stage === "deployment") return <Look key={stage} stage={stage} onOpenLab={onOpenLab} />;
  if (stage === "shell") return <ReachTheBox onOpenLab={onOpenLab} />;
  if (stage === "flag") return <ReadTheFlag onOpenLab={onOpenLab} />;
  if (stage === "end") return <EndTheLab />;
  return null;
}

/** One step: its bubble beside the first of `targets` on the page, lit and brought into view;
 *  docked at the bottom of the window while none is there, with the way to where it is (`way`). */
function Step({ targets, title, way, children }: { targets: string; title: string; way?: ReactNode; children: ReactNode }) {
  const target = useTourTarget(targets);
  const name = target?.name;
  useEffect(() => {
    if (name) document.querySelector(`[data-tour="${name}"]`)?.scrollIntoView({ block: "nearest", behavior: "smooth" });
  }, [name]);
  if (!target)
    return (
      <Bubble title={title} onSkip={skip}>
        {children}
        {way}
      </Bubble>
    );
  return (
    <>
      <Spotlight box={target.box} />
      <Bubble title={title} at={bubblePlace(target.box, win())} onSkip={skip}>
        {children}
      </Bubble>
    </>
  );
}

/** Runs `then` when the element marked `name` is clicked (the click itself goes on to the page). */
function useClickOn(name: string, then: () => void) {
  useEffect(() => {
    const onClick = (e: MouseEvent) => {
      if (e.target instanceof Element && e.target.closest(`[data-tour="${name}"]`)) then();
    };
    document.addEventListener("click", onClick, true);
    return () => {
      document.removeEventListener("click", onClick, true);
    };
  }, [name, then]);
}

const toStart = () => {
  setTutorial("start");
};
const toFlag = () => {
  setTutorial("flag");
};

/** A way to somewhere else, under a docked bubble. */
function Way({ label, onClick }: { label: string; onClick: () => void }) {
  return (
    <Button size="sm" variant="outline" onClick={onClick}>
      {label}
    </Button>
  );
}

const ROW = `row-${TUTORIAL_LAB}`;

/** The Labs list: the first lab's row, to click. */
function PickTheLab({ onOpenLabs }: { onOpenLabs: () => void }) {
  const t = useT();
  useClickOn(ROW, toStart);
  return (
    <Step targets={ROW} title={t("tutorial.labs.title")} way={<Way label={t("tutorial.labs.open")} onClick={onOpenLabs} />}>
      <p>{said(t, "tutorial.labs.body")}</p>
    </Step>
  );
}

/** The lab's page: its Start. A lab found already up there (started before the tour got here)
 *  moves the tour on. */
function StartTheLab({ onOpenLab }: { onOpenLab: () => void }) {
  const t = useT();
  const start = useTourTarget("tutorial-start");
  const page = useTourTarget("tutorial-objectives");
  const up = useTourTarget("lab-end");
  const running = !start && !!page && !!up;
  useEffect(() => {
    if (running) setTutorial("diagram");
  }, [running]);
  return (
    <Step targets="tutorial-start" title={t("tutorial.start.title")} way={<Way label={t("tutorial.openLab")} onClick={onOpenLab} />}>
      <p>{said(t, "tutorial.start.body")}</p>
    </Step>
  );
}

/** The lab is being deployed: what happens, and the deploy's last line, beside its steps. */
function Starting({ line }: { line: string | null }) {
  const t = useT();
  return (
    <Step targets="deploy" title={t("tutorial.starting.title")}>
      <p>{said(t, "tutorial.starting.body")}</p>
      <p className="flex items-center gap-2 font-mono text-[0.6875rem] text-faint">
        <Spinner className="size-3.5 shrink-0" />
        <span className="truncate">{line ?? t("tutorial.starting.wait")}</span>
      </p>
    </Step>
  );
}

/** The parts of the lab's page the tour only shows, each with its Next. */
const LOOKS = {
  diagram: { target: "lab-network", next: "box" },
  box: { target: "attack-box", next: "shell" },
  deployment: { target: "deploy", next: "end" },
} as const;

/** A part of the lab's page to look at, then Next. */
function Look({ stage, onOpenLab }: { stage: keyof typeof LOOKS; onOpenLab: () => void }) {
  const t = useT();
  const { target, next } = LOOKS[stage];
  return (
    <Step targets={target} title={t(`tutorial.${stage}.title`)} way={<Way label={t("tutorial.openLab")} onClick={onOpenLab} />}>
      <p>{said(t, `tutorial.${stage}.body`)}</p>
      <Button
        size="sm"
        onClick={() => {
          setTutorial(next);
        }}
      >
        {t("tutorial.next")}
      </Button>
    </Step>
  );
}

/** The way to the attack box: its shell once the box runs, its Start button while it doesn't. */
function ReachTheBox({ onOpenLab }: { onOpenLab: () => void }) {
  const t = useT();
  const target = useTourTarget("attack-shell attack-start");
  // The shell opened (by the lit button): on to the flag.
  useClickOn("attack-shell", toFlag);
  const words = target?.name === "attack-start" ? "attackStart" : "shell";
  return (
    <Step targets="attack-shell attack-start" title={t(`tutorial.${words}.title`)} way={<Way label={t("tutorial.openLab")} onClick={onOpenLab} />}>
      <p>{said(t, `tutorial.${words}.body`)}</p>
    </Step>
  );
}

/** The shell is open: the one command to run, and where the flag it shows goes (the lab's
 *  objective, whose right answer moves the tour on). */
function ReadTheFlag({ onOpenLab }: { onOpenLab: () => void }) {
  const t = useT();
  return (
    <Step targets="tutorial-objectives" title={t("tutorial.flag.title")} way={<Way label={t("tutorial.openLab")} onClick={onOpenLab} />}>
      <p>{said(t, "tutorial.flag.body")}</p>
      <CopyValue text={COMMAND} />
    </Step>
  );
}

/** The flag is found: how a lab ends, with Pause and Delete lit when the lab's page shows them. */
function EndTheLab() {
  const t = useT();
  return (
    <Step targets="lab-end" title={t("tutorial.end.title")}>
      <p>{said(t, "tutorial.end.body")}</p>
      <Button
        size="sm"
        onClick={() => {
          setTutorial("done");
        }}
      >
        {t("tutorial.end.finish")}
      </Button>
    </Step>
  );
}
