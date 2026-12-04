"use client";

import type { ReactNode } from "react";
import { ArrowLeft, Shuffle } from "lucide-react";
import { Button } from "@/components/ui/button";
import { NoticePanel } from "@/components/ui/notice-panel";
import type { NetworkNote } from "@/features/labs/lab-detail/lab-state";
import type { RunTarget } from "@/features/labs/run-target";
import { Panel, PanelHeader } from "@/components/ui/panel";
import { useT } from "@/lib/i18n";
import { cn } from "@/lib/class-names";

/** Back to the list, with its Esc shortcut. */
export function BackLink({ onBack }: { onBack: () => void }) {
  const t = useT();
  return (
    <button
      type="button"
      onClick={onBack}
      className="group -mb-1 inline-flex items-center gap-1.5 text-[0.75rem] text-muted-foreground transition-colors hover:text-foreground"
    >
      <ArrowLeft className="size-3.5" /> {t("labs.detail.allLabs")}
      <kbd className="kbd">Esc</kbd>
    </button>
  );
}

/** The question the lab's evidence answers, and why the objectives in its place couldn't be read. */
export function ObjectivePanel({ question, unread }: { question: string | null; unread?: string }) {
  const t = useT();
  return (
    <Panel>
      <PanelHeader title={t("labs.detail.objective")} meta={t("labs.detail.evidence")} />
      {question && <p className="px-4 py-3.5 text-[0.8125rem] leading-relaxed text-foreground">{question}</p>}
      {unread && <p className="px-4 pb-3.5 text-[0.75rem] text-muted-foreground first:pt-3.5">{t("labs.objectives.unread", { why: unread })}</p>}
    </Panel>
  );
}

/** A panel kept in place while the lab is being removed: dimmed and out of reach (inert), so
 *  the page doesn't jump, and back as it was should the removal fail. */
export function Dimmed({ on, tour, children }: { on: boolean; /** Its name for the tutorial's tour. */ tour?: string; children: ReactNode }) {
  return (
    <div data-tour={tour} className={cn("transition-opacity", on && "pointer-events-none opacity-50")} inert={on || undefined} aria-busy={on || undefined}>
      {children}
    </div>
  );
}

/** The same start on random free ports: a port taken by a container started here. */
export function RandomPortsButton({ disabled, onStart }: { disabled: boolean; onStart: (target: RunTarget) => void }) {
  const t = useT();
  return (
    <Button
      variant="outline"
      onClick={() => {
        onStart({ kind: "local", ports: "random" });
      }}
      disabled={disabled}
    >
      <Shuffle className="size-3.5" /> {t("labs.detail.retryRandomPorts")}
    </Button>
  );
}

/** An interrupted lab's note above the diagram of what it left (`interruptedNote`): re-run its
 *  setup, or clean up. Nothing without one. */
export function InterruptedNotice({ note }: { note: NetworkNote | null }) {
  const t = useT();
  return note && <NoticePanel tone="warn">{t(`labs.detail.${note}`)}</NoticePanel>;
}
