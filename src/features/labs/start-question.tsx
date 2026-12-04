"use client";

import { Button } from "@/components/ui/button";
import { Switch } from "@/components/ui/switch";
import { ModalFrame } from "@/components/ui/modal-frame";
import { useT } from "@/lib/i18n";

/**
 * A question a lab's start asks first (its host ports, its hypervisor): the dialog around its
 * heading and choices, with "use this every time" (`remember`), Cancel and Start lab. Escape and
 * a click outside cancel. `titleId` is the id of the heading's title, which names the dialog.
 */
export function StartQuestion({
  titleId,
  heading,
  children,
  remember,
  onStart,
  onCancel,
}: {
  titleId: string;
  heading: React.ReactNode;
  children: React.ReactNode;
  remember: { label: string; checked: boolean; onChange: (on: boolean) => void };
  onStart: () => void;
  onCancel: () => void;
}) {
  const t = useT();
  return (
    <ModalFrame className="max-w-[30rem]" onCancel={onCancel} aria-labelledby={titleId}>
      {heading}
      {children}
      <label className="mt-4 flex cursor-pointer items-center justify-between gap-3 text-[0.8125rem] text-muted-foreground">
        <span>
          {remember.label} <span className="text-faint">{t("labs.ports.rememberHint")}</span>
        </span>
        <Switch aria-label={remember.label} checked={remember.checked} onCheckedChange={remember.onChange} />
      </label>
      <div className="mt-5 flex justify-end gap-2">
        <Button variant="ghost" size="sm" onClick={onCancel}>
          {t("labs.ports.cancel")}
        </Button>
        <Button size="sm" onClick={onStart}>
          {t("labs.ports.startLab")}
        </Button>
      </div>
    </ModalFrame>
  );
}
