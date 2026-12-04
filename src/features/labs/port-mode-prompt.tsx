"use client";

import { useState } from "react";
import { AlertTriangle, Plug } from "lucide-react";
import { Badge } from "@/components/ui/badge";
import { RadioList, RadioRow } from "@/components/ui/radio-row";
import { StartQuestion } from "@/features/labs/start-question";
import { createAsk } from "@/lib/ask";
import { setPortMode, type PortMode } from "@/lib/settings";
import { useT } from "@/lib/i18n";

// Before a container lab starts on this machine: random host ports, or the lab's own ones.
// `askPortMode` opens the dialog (mounted once, in the app shell) and resolves with the choice,
// or null when the player cancels.

// A second start while the dialog is open answers the first one with a cancel.
const { ask, answer, useAsked } = createAsk<string, PortMode | null>(null);

export const askPortMode = (title: string): Promise<PortMode | null> => ask(title);

export function PortModePrompt() {
  const asked = useAsked();
  // Keyed per request so each one starts on the recommended choice.
  return asked ? <Dialog key={asked.id} title={asked.question} /> : null;
}

function Dialog({ title }: { title: string }) {
  const t = useT();
  const [mode, setMode] = useState<PortMode>("random");
  const [remember, setRemember] = useState(false);
  return (
    <StartQuestion
      titleId="ports-title"
      heading={<DialogHeading title={title} />}
      remember={{ label: t("labs.ports.remember"), checked: remember, onChange: setRemember }}
      onStart={() => {
        if (remember) setPortMode(mode);
        answer(mode);
      }}
      // Escape, a click outside and Cancel answer "no start".
      onCancel={() => {
        answer(null);
      }}
    >
      <PortChoice value={mode} onChange={setMode} className="mt-4" />
    </StartQuestion>
  );
}

/** The question: which ports the lab named `title` should use here. */
function DialogHeading({ title }: { title: string }) {
  const t = useT();
  return (
    <div className="flex items-start gap-3">
      <span className="mt-0.5 grid size-8 shrink-0 place-items-center rounded-control bg-jewel/10 text-jewel-text shadow-[inset_0_0_0_1px_color-mix(in_oklab,var(--jewel)_30%,transparent)]">
        <Plug className="size-4" />
      </span>
      <div className="min-w-0">
        <p id="ports-title" className="text-[0.9375rem] font-medium text-foreground">
          {t("labs.ports.question", { title })}
        </p>
        <p className="mt-1 text-[0.8125rem] leading-relaxed text-muted-foreground">{t("labs.ports.where")}</p>
      </div>
    </div>
  );
}

/** Random free ports, or the lab's own ones with the collision warning. Also in "Where should it run?". */
export function PortChoice({ value, onChange, className }: { value: PortMode; onChange: (mode: PortMode) => void; className?: string }) {
  const t = useT();
  return (
    <RadioList label={t("labs.ports.hostPorts")} className={className}>
      <RadioRow
        selected={value === "random"}
        onSelect={() => {
          onChange("random");
        }}
        title={
          <>
            {t("labs.ports.random")} <Badge>{t("labs.ports.recommended")}</Badge>
          </>
        }
        subtitle={t("labs.ports.randomHint")}
      />
      <RadioRow
        selected={value === "default"}
        onSelect={() => {
          onChange("default");
        }}
        title={t("labs.ports.default")}
        subtitle={t("labs.ports.defaultHint")}
      >
        {value === "default" && (
          <p className="mt-2 flex items-start gap-2 rounded-control bg-warning/10 px-2.5 py-2 text-[0.75rem] leading-relaxed text-warning shadow-[inset_0_0_0_1px_color-mix(in_oklab,var(--warning)_30%,transparent)]">
            <AlertTriangle className="mt-0.5 size-3.5 shrink-0" />
            <span>{t("labs.ports.defaultWarning")}</span>
          </p>
        )}
      </RadioRow>
    </RadioList>
  );
}
