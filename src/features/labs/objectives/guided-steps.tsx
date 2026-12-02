"use client";

import { useState, type ReactNode } from "react";
import { Check, ChevronRight, Flag } from "lucide-react";
import { AnswerForm } from "@/features/labs/objectives/answer-form";
import { Hints } from "@/features/labs/objectives/guided-help";
import type { Challenge, LabProgress, ObjectiveStep } from "@/features/labs/objectives/objectives";
import type { ObjectiveActions } from "@/features/labs/objectives/objectives-panel";
import { useT } from "@/lib/i18n";
import { cn } from "@/lib/class-names";

// A challenge in guided mode: its steps as a path that ends at the flag.

/** Which steps are open: the first unsolved one at first, then the next one after each solve (the
 *  one just solved stays, with what its answer said), and whatever the player opens or closes. */
function useOpenSteps(steps: ObjectiveStep[], solved: string[]) {
  const [open, setOpen] = useState<Set<string>>(
    () =>
      new Set(
        steps
          .filter((s) => !solved.includes(s.key))
          .slice(0, 1)
          .map((s) => s.key),
      ),
  );
  const toggle = (key: string) => {
    setOpen((o) => {
      const next = new Set(o);
      if (!next.delete(key)) next.add(key);
      return next;
    });
  };
  const openAfter = (key: string) => {
    const following = steps.slice(steps.findIndex((s) => s.key === key) + 1).find((s) => !solved.includes(s.key));
    if (following) setOpen((o) => new Set(o).add(following.key));
  };
  return { open, toggle, openAfter };
}

/**
 * A challenge in guided mode, as one path: its steps in order, each with its own answer and
 * hints, ending at the flag (the challenge's own answer, with the challenge's hints). One step is
 * open at a time by default, the next opening as each is solved.
 */
export function GuidedSteps({
  challenge: c,
  progress,
  signedIn,
  solved,
  actions,
}: {
  challenge: Challenge;
  progress: LabProgress;
  signedIn: boolean;
  solved: boolean;
  actions: ObjectiveActions;
}) {
  const t = useT();
  const { open, toggle, openAfter } = useOpenSteps(c.steps, progress.solved);
  // The flag is the one to do now once every step before it is solved.
  const stepsDone = c.steps.every((s) => progress.solved.includes(s.key));
  const submitStep = async (key: string, answer: string) => {
    const result = await actions.submit(key, answer);
    if (result.correct) openAfter(key);
    return result;
  };
  return (
    <ol aria-label={t("labs.objectives.steps")} className="border-t border-border pt-4">
      {c.steps.map((s, i) => (
        <StepItem
          key={s.key}
          step={s}
          n={i + 1}
          open={open.has(s.key)}
          onToggle={() => {
            toggle(s.key);
          }}
          progress={progress}
          signedIn={signedIn}
          actions={{ ...actions, submit: submitStep }}
        />
      ))}
      <PathItem last marker={<Marker tone={solved ? "done" : stepsDone ? "now" : "ahead"}>{solved ? <Check /> : <Flag />}</Marker>}>
        <p className="pt-0.5 text-[0.8125rem] font-medium text-foreground">{t("labs.objectives.finalAnswer")}</p>
        <AnswerForm objectiveKey={c.key} title={c.title} solved={solved} signedIn={signedIn} submit={actions.submit} />
        <Hints objective={c} progress={progress} signedIn={signedIn} reveal={actions.revealHint} />
      </PathItem>
    </ol>
  );
}

/** A point on the path: done, the one to do now, or one still ahead. */
function Marker({ tone, children, label }: { tone: "done" | "now" | "ahead"; children: ReactNode; label?: string }) {
  return (
    <span
      aria-label={label}
      className={cn(
        "flex size-6 shrink-0 items-center justify-center rounded-full font-mono text-[0.6875rem] [&_svg]:size-3.5",
        tone === "done" && "bg-success/15 text-success",
        tone === "now" && "bg-primary/15 text-primary shadow-[inset_0_0_0_1px_var(--primary)]",
        tone === "ahead" && "text-faint shadow-[inset_0_0_0_1px_var(--border)]",
      )}
    >
      {children}
    </span>
  );
}

/** One entry of the path: its marker on the rail (a line runs down to the next one), its content beside it. */
function PathItem({ marker, last, children }: { marker: ReactNode; last?: boolean; children: ReactNode }) {
  return (
    <li className={cn("relative flex gap-3", !last && "pb-4")}>
      {!last && <span aria-hidden className="absolute top-7 bottom-1 left-3 w-px bg-border-strong" />}
      {marker}
      <div className="min-w-0 flex-1 space-y-2">{children}</div>
    </li>
  );
}

function StepItem({
  step,
  n,
  open,
  onToggle,
  progress,
  signedIn,
  actions,
}: {
  step: ObjectiveStep;
  n: number;
  open: boolean;
  onToggle: () => void;
  progress: LabProgress;
  signedIn: boolean;
  actions: ObjectiveActions;
}) {
  const t = useT();
  const solved = progress.solved.includes(step.key);
  const bodyId = `step-${step.key}`;
  const tone = solved ? "done" : open ? "now" : "ahead";
  return (
    <PathItem
      marker={
        <Marker tone={tone} label={t("labs.objectives.step", { n })}>
          {solved ? <Check /> : n}
        </Marker>
      }
    >
      <button
        type="button"
        onClick={onToggle}
        aria-expanded={open}
        aria-controls={bodyId}
        className="flex w-full items-center gap-2 pt-0.5 text-left text-[0.8125rem] font-medium"
      >
        <span className={cn("min-w-0 flex-1", solved || !open ? "text-muted-foreground" : "text-foreground")}>{step.title}</span>
        <ChevronRight className={cn("size-3.5 shrink-0 text-faint transition-transform", open && "rotate-90")} aria-hidden />
      </button>
      {open && (
        <div id={bodyId} className="space-y-2">
          {step.prompt && <p className="text-[0.75rem] leading-relaxed whitespace-pre-line text-muted-foreground">{step.prompt}</p>}
          <AnswerForm objectiveKey={step.key} title={step.title} solved={solved} signedIn={signedIn} submit={actions.submit} />
          <Hints objective={step} progress={progress} signedIn={signedIn} reveal={actions.revealHint} />
        </div>
      )}
    </PathItem>
  );
}
