"use client";

import { useEffect, useState } from "react";
import { Button } from "@/components/ui/button";
import { CopyValue } from "@/components/ui/copy-value";
import { Spinner } from "@/components/ui/spinner";
import { tutorialCheck } from "@/lib/tauri";
import { tell } from "@/lib/failure";
import { useT } from "@/lib/i18n";
import { Bubble, Spotlight, bubblePlace } from "@/features/tutorial/tour-parts";
import { setTutorial, useTutorial } from "@/features/tutorial/tutorial-store";
import { type Target, useTourTarget } from "@/features/tutorial/use-tour-target";

/** The command the tour gives: the first lab's one machine is `web`. */
const COMMAND = "curl http://web";

const skip = () => {
  setTutorial("dismissed");
};

/** The window's size now: read when a bubble is placed (the target is followed as it moves). */
const win = () => ({ width: window.innerWidth, height: window.innerHeight });

/**
 * The tutorial's tour over the main window: a bubble for the step the player is at, and a light
 * on the control it is about (the attack box's buttons, then Pause and Delete), found on the page
 * by its `data-tour` mark. Nothing is blocked: the lit control is the page's own, and the tour
 * follows what the player does with it. `onOpenLab` opens the first lab's page.
 */
export function TutorialTour({ onOpenLab }: { onOpenLab: () => void }) {
  const { stage, line } = useTutorial();
  if (stage === "starting") return <Starting line={line} />;
  if (stage === "lab") return <ReachTheBox onOpenLab={onOpenLab} />;
  if (stage === "flag") return <ReadTheFlag />;
  if (stage === "end") return <EndTheLab />;
  return null;
}

/** The lab is being deployed: what happens, and the deploy's last line. */
function Starting({ line }: { line: string | null }) {
  const t = useT();
  return (
    <Bubble title={t("tutorial.starting.title")} onSkip={skip}>
      <p>{t("tutorial.starting.body")}</p>
      <p className="flex items-center gap-2 font-mono text-[0.6875rem] text-faint">
        <Spinner className="size-3.5 shrink-0" />
        <span className="truncate">{line ?? t("tutorial.starting.wait")}</span>
      </p>
    </Bubble>
  );
}

/** The lab is up: the way to its attack box. Its shell once the box runs, its Start button while
 *  it doesn't; with neither on screen (another page, or the box still starting), the lab's page. */
function ReachTheBox({ onOpenLab }: { onOpenLab: () => void }) {
  const t = useT();
  const target = useTourTarget("attack-shell attack-start");
  const shell = target?.name === "attack-shell";
  // The shell opened (by the lit button): on to the flag.
  useEffect(() => {
    if (!shell) return;
    const onClick = (e: MouseEvent) => {
      if (e.target instanceof Element && e.target.closest('[data-tour="attack-shell"]')) setTutorial("flag");
    };
    document.addEventListener("click", onClick, true);
    return () => {
      document.removeEventListener("click", onClick, true);
    };
  }, [shell]);

  if (!target)
    return (
      <Bubble title={t("tutorial.lab.title")} onSkip={skip}>
        <p>{t("tutorial.lab.body")}</p>
        <Button size="sm" onClick={onOpenLab}>
          {t("tutorial.lab.open")}
        </Button>
      </Bubble>
    );
  const words = shell ? "shell" : "attackStart";
  return (
    <Lit target={target} title={t(`tutorial.${words}.title`)}>
      <p>{t(`tutorial.${words}.body`)}</p>
    </Lit>
  );
}

/** A bubble beside its lit target. */
function Lit({ target, title, children }: { target: Target; title: string; children: React.ReactNode }) {
  return (
    <>
      <Spotlight box={target.box} />
      <Bubble title={title} at={bubblePlace(target.box, win())} onSkip={skip}>
        {children}
      </Bubble>
    </>
  );
}

/** The shell is open: the one command to run, and the flag it shows, checked here. */
function ReadTheFlag() {
  const t = useT();
  const [answer, setAnswer] = useState("");
  const [wrong, setWrong] = useState(false);
  const check = () => {
    tutorialCheck(answer)
      .then((ok) => {
        if (ok) setTutorial("end");
        else setWrong(true);
      })
      .catch(tell(t("tutorial.flag.failed")));
  };
  return (
    <Bubble title={t("tutorial.flag.title")} onSkip={skip}>
      <p>{t("tutorial.flag.body")}</p>
      <CopyValue text={COMMAND} />
      <form
        className="flex items-center gap-2"
        onSubmit={(e) => {
          e.preventDefault();
          check();
        }}
      >
        <input
          aria-label={t("tutorial.flag.label")}
          value={answer}
          onChange={(e) => {
            setAnswer(e.target.value);
            setWrong(false);
          }}
          placeholder="CTF{…}"
          spellCheck={false}
          className="h-8 min-w-0 flex-1 rounded-control bg-glass px-2.5 font-mono text-[0.75rem] text-foreground shadow-[inset_0_0_0_1px_var(--border)] outline-none focus-visible:shadow-[inset_0_0_0_1px_var(--primary)]"
        />
        <Button type="submit" size="sm" disabled={answer.trim() === ""}>
          {t("tutorial.flag.check")}
        </Button>
      </form>
      {wrong && (
        <p role="alert" className="text-[0.75rem] text-destructive">
          {t("tutorial.flag.wrong")}
        </p>
      )}
    </Bubble>
  );
}

/** The flag is found: how a lab ends, with Pause and Delete lit when the lab's page shows them. */
function EndTheLab() {
  const t = useT();
  const target = useTourTarget("lab-end");
  const finish = (
    <>
      <p>{t("tutorial.end.body")}</p>
      <Button
        size="sm"
        onClick={() => {
          setTutorial("done");
        }}
      >
        {t("tutorial.end.finish")}
      </Button>
    </>
  );
  if (!target)
    return (
      <Bubble title={t("tutorial.end.title")} onSkip={skip}>
        {finish}
      </Bubble>
    );
  return (
    <Lit target={target} title={t("tutorial.end.title")}>
      {finish}
    </Lit>
  );
}
