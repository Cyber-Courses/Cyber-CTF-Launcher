"use client";

import { useId } from "react";
import { ShieldAlert } from "lucide-react";
import { Button } from "@/components/ui/button";
import { cn } from "@/lib/class-names";
import { ModalFrame } from "@/components/ui/modal-frame";

/** What the dialog asks and the two answers it offers. */
type ConsentDialogProps = {
  title: string;
  children: React.ReactNode;
  confirmLabel: string;
  cancelLabel: string;
  onConfirm: () => void;
  onCancel: () => void;
  /** The confirm button is disabled (what it needs isn't there). */
  confirmDisabled?: boolean;
  /** `info`: it tells what will happen (an install); `warning` (the default): it asks for trust. */
  tone?: "warning" | "info";
  /** The picture beside the title, for `info` (the warning keeps its shield). */
  icon?: React.ReactNode;
};

/** The dialog's mark: a warning shield, or the icon given for a plain announcement. */
function ToneMark({ tone, icon }: Pick<ConsentDialogProps, "tone" | "icon">) {
  const info = tone === "info";
  return (
    <span className={cn("mt-0.5 grid size-8 shrink-0 place-items-center rounded-control", info ? "bg-primary/10 text-primary" : "bg-warning/10 text-warning")}>
      {info && icon ? icon : <ShieldAlert className="size-4" aria-hidden="true" />}
    </span>
  );
}

/**
 * Asks the player to agree to something that trusts or reaches beyond the lab (a server's
 * certificate, their cloud credentials, this computer): what it is, in full, then Cancel (first,
 * and focused, so Enter or Escape right away agrees to nothing) and the agreement. Keyboard: Tab
 * stays in the dialog, Escape cancels; a click on the backdrop cancels too.
 */
export function ConsentDialog({
  title,
  children,
  confirmLabel,
  cancelLabel,
  onConfirm,
  onCancel,
  confirmDisabled = false,
  tone = "warning",
  icon,
}: ConsentDialogProps) {
  const titleId = useId();
  const bodyId = useId();
  return (
    <ModalFrame className="max-h-[90vh] max-w-[34rem] overflow-y-auto" onCancel={onCancel} aria-labelledby={titleId} aria-describedby={bodyId}>
      <div className="flex items-start gap-3">
        <ToneMark tone={tone} icon={icon} />
        <div className="min-w-0 flex-1">
          <h2 id={titleId} className="text-[0.9375rem] font-medium text-foreground">
            {title}
          </h2>
          <div id={bodyId} className="mt-1 text-[0.8125rem] leading-relaxed text-muted-foreground">
            {children}
          </div>
        </div>
      </div>
      <div className="mt-5 flex justify-end gap-2">
        <Button variant="ghost" size="sm" onClick={onCancel}>
          {cancelLabel}
        </Button>
        <Button variant="default" size="sm" onClick={onConfirm} disabled={confirmDisabled}>
          {confirmLabel}
        </Button>
      </div>
    </ModalFrame>
  );
}
