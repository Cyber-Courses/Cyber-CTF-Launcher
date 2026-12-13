"use client";

import { ModalFrame } from "@/components/ui/modal-frame";
import { useT } from "@/lib/i18n";

/**
 * A centered dialog over the page (Escape or a click on the backdrop closes it). The body
 * scrolls; `footer` (the actions) stays pinned at the bottom.
 */
export function RunOnDialog({ onClose, children, footer }: { onClose: () => void; children: React.ReactNode; footer: React.ReactNode }) {
  const t = useT();
  return (
    <ModalFrame className="flex max-h-[85vh] max-w-[28rem] flex-col" padded={false} onCancel={onClose} aria-label={t("labs.runOn.dialogLabel")}>
      <div className="min-h-0 flex-1 overflow-y-auto p-5">{children}</div>
      <div className="flex justify-end gap-2 border-t border-border px-5 py-3.5">{footer}</div>
    </ModalFrame>
  );
}
