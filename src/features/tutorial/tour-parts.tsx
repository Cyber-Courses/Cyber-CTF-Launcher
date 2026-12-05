"use client";

import type { CSSProperties, ReactNode } from "react";
import { Button } from "@/components/ui/button";
import { useT, type MessageKey, type T } from "@/lib/i18n";
import type { TargetBox } from "@/features/tutorial/use-tour-target";

/** The room left around a lit target, and between it and the bubble. */
const PAD = 6;
const GAP = 12;
/** The bubble's width (`w-80`) and the least it keeps from the window's edge. */
const BUBBLE = 320;
const EDGE = 12;
/** A bubble this tall still fits under its target; otherwise it goes above. */
const ROOM = 220;

/** Where the bubble goes for a target at `box`: under it when there is room, else above, kept
 *  inside the window; with room on neither side (a panel as tall as the window), nowhere of its
 *  own: it docks at the bottom of the window. */
export function bubblePlace(box: TargetBox, win: { width: number; height: number }): CSSProperties | undefined {
  const left = Math.max(EDGE, Math.min(box.left + box.width / 2 - BUBBLE / 2, win.width - BUBBLE - EDGE));
  const under = box.top + box.height + PAD + GAP;
  if (under + ROOM <= win.height) return { left, top: under };
  const over = box.top - PAD - GAP;
  return over >= ROOM ? { left, bottom: win.height - over } : undefined;
}

/** The light on a target: the rest of the window dimmed around it. It takes no click: the target,
 *  and everything else, stays usable. */
export function Spotlight({ box }: { box: TargetBox }) {
  return (
    <div
      aria-hidden
      data-testid="tour-spotlight"
      className="pointer-events-none fixed z-[45] rounded-control shadow-[0_0_0_2px_var(--primary),0_0_0_9999px_var(--scrim)] transition-[top,left,width,height] duration-150"
      style={{ top: box.top - PAD, left: box.left - PAD, width: box.width + 2 * PAD, height: box.height + 2 * PAD }}
    />
  );
}

/** The tour's bubble: what this step is and what to do, with its own controls and the way out.
 *  Beside its target when it has one (`at`), else docked at the bottom of the window. */
export function Bubble({ title, at, onSkip, children }: { title: string; at?: CSSProperties; onSkip: () => void; children: ReactNode }) {
  const t = useT();
  return (
    <section
      role="dialog"
      aria-label={title}
      className={"surface-glass fixed z-[46] w-80 animate-rise-in rounded-panel p-4 text-left shadow-lg" + (at ? "" : " inset-x-0 bottom-5 mx-auto")}
      style={at}
    >
      <p className="font-mono text-[0.625rem] tracking-wider text-faint uppercase">{t("tutorial.label")}</p>
      <h2 className="mt-1 text-[0.875rem] font-medium text-foreground">{title}</h2>
      <div className="mt-1.5 space-y-3 text-[0.8125rem] leading-snug text-muted-foreground">{children}</div>
      <div className="mt-3 flex justify-end">
        <Button variant="link" size="xs" className="text-[0.75rem] text-faint" onClick={onSkip}>
          {t("tutorial.skip")}
        </Button>
      </div>
    </section>
  );
}

/** A step's words, what matters in them in bold (`<b>…</b>` in the message). */
export const said = (t: T, key: MessageKey): ReactNode[] => t.rich(key, { b: (s) => <strong className="font-semibold text-foreground">{s}</strong> });
