"use client";

import { useId } from "react";
import { AlertTriangle } from "lucide-react";
import { Button } from "@/components/ui/button";
import { ModalFrame } from "@/components/ui/modal-frame";
import { useT } from "@/lib/i18n";

/**
 * Asks before a destructive action. Cancel comes first and takes the focus, so Enter or Escape
 * right after a misclick keeps everything; a click on the backdrop cancels too.
 */
/** What the dialog shows and does. */
type ConfirmDialogProps = {
  title: string;
  children: React.ReactNode;
  confirmLabel: string;
  onConfirm: () => void;
  onCancel: () => void;
  /** A warning to read, not a choice: one button, which closes it (as Escape does). */
  acknowledge?: boolean;
};

export function ConfirmDialog({ title, children, confirmLabel, onConfirm, onCancel, acknowledge = false }: ConfirmDialogProps) {
  const t = useT();
  // Its own ids: two prompts open together (a quit guard over a removal) must not share them.
  const id = useId();

  return (
    <ModalFrame role="alertdialog" className="max-w-[26rem]" onCancel={onCancel} aria-labelledby={`${id}-title`} aria-describedby={`${id}-body`}>
      <div className="flex items-start gap-3">
        <span className="mt-0.5 grid size-8 shrink-0 place-items-center rounded-control bg-destructive/10 text-destructive shadow-[inset_0_0_0_1px_color-mix(in_oklab,var(--destructive)_30%,transparent)]">
          <AlertTriangle className="size-4" />
        </span>
        <div className="min-w-0">
          <p id={`${id}-title`} className="text-[0.9375rem] font-medium text-foreground">
            {title}
          </p>
          <div id={`${id}-body`} className="mt-1 text-[0.8125rem] leading-relaxed text-muted-foreground">
            {children}
          </div>
        </div>
      </div>
      <div className="mt-5 flex justify-end gap-2">
        {!acknowledge && (
          <Button variant="ghost" size="sm" onClick={onCancel}>
            {t("ui.confirm.cancel")}
          </Button>
        )}
        <Button variant={acknowledge ? "default" : "destructive"} size="sm" onClick={onConfirm}>
          {confirmLabel}
        </Button>
      </div>
    </ModalFrame>
  );
}
