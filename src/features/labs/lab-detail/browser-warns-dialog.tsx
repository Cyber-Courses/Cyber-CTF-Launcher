"use client";

import { ShieldAlert } from "lucide-react";
import { Button } from "@/components/ui/button";
import { ModalFrame } from "@/components/ui/modal-frame";
import type { BrowserWarns } from "@/lib/tauri";
import { useT } from "@/lib/i18n";

/** Before a server's web console opens in the browser: the browser will warn about the server's
 *  self-signed certificate, which the launcher trusts by the fingerprint the player confirmed;
 *  that fingerprint, to compare with the one the browser shows. Cancel first, as every question. */
export function BrowserWarnsDialog({ warns, onOpen, onCancel }: { warns: BrowserWarns; onOpen: () => void; onCancel: () => void }) {
  const t = useT();
  const server = warns.server;
  return (
    <ModalFrame className="max-w-[28rem]" onCancel={onCancel} aria-labelledby="browser-warns-title" aria-describedby="browser-warns-body">
      <div className="flex items-start gap-3">
        <span className="mt-0.5 grid size-8 shrink-0 place-items-center rounded-control bg-warning/10 text-warning">
          <ShieldAlert className="size-4" />
        </span>
        <div className="min-w-0">
          <p id="browser-warns-title" className="text-[0.9375rem] font-medium text-foreground">
            {t("labs.screens.browserWarnsTitle", { server })}
          </p>
          <p id="browser-warns-body" className="mt-1 text-[0.8125rem] leading-relaxed text-muted-foreground">
            {t("labs.screens.browserWarnsBody", { server })}
          </p>
          <p className="mt-3 text-[0.6875rem] font-medium text-muted-foreground">{t("labs.screens.fingerprint")}</p>
          <p className="mt-0.5 font-mono text-[0.6875rem] break-all text-foreground select-all">{warns.fingerprint}</p>
        </div>
      </div>
      <div className="mt-5 flex justify-end gap-2">
        <Button variant="ghost" size="sm" onClick={onCancel}>
          {t("ui.confirm.cancel")}
        </Button>
        <Button size="sm" onClick={onOpen}>
          {t("labs.screens.browserWarnsOpen")}
        </Button>
      </div>
    </ModalFrame>
  );
}
