"use client";

import { useState } from "react";
import { RadioList, RadioRow } from "@/components/ui/radio-row";
import { StartQuestion } from "@/features/labs/start-question";
import { HypervisorLogo } from "@/features/machine/hypervisor-logo";
import { BetaBadge, isBetaProvider } from "@/components/beta-badge";
import { providerName } from "@/features/machine/hypervisors";
import { createAsk } from "@/lib/ask";
import { setVmProvider } from "@/lib/settings";
import type { Provider } from "@/lib/tauri";
import { useT } from "@/lib/i18n";

// Before a VM lab starts on this machine, when Settings say to ask: which of the ready
// hypervisors it runs on. `askHypervisor` opens the dialog (mounted once, in the app shell) and
// resolves with the choice, or null when the player cancels.

/** The lab's title, the ready hypervisors that can run it (the first preselected), and the OS
 *  (a hypervisor's name can depend on it). */
type Question = { title: string; ready: Provider[]; os: string | undefined };

// A second start while the dialog is open answers the first one with a cancel.
const { ask, answer, useAsked } = createAsk<Question, Provider | null>(null);

export const askHypervisor = (question: Question): Promise<Provider | null> => ask(question);

export function HypervisorPrompt() {
  const asked = useAsked();
  // Keyed per request so each one starts on the first hypervisor.
  return asked ? <Dialog key={asked.id} {...asked.question} /> : null;
}

function Dialog({ title, ready, os }: Question) {
  const t = useT();
  const [picked, setPicked] = useState<Provider>(ready[0]);
  const [remember, setRemember] = useState(false);
  return (
    <StartQuestion
      titleId="hypervisor-title"
      heading={
        <>
          <p id="hypervisor-title" className="text-[0.9375rem] font-medium text-foreground">
            {t("labs.hypervisorAsk.question", { title })}
          </p>
          <p className="mt-1 text-[0.8125rem] leading-relaxed text-muted-foreground">{t("labs.hypervisorAsk.where")}</p>
        </>
      }
      remember={{ label: t("labs.hypervisorAsk.remember"), checked: remember, onChange: setRemember }}
      onStart={() => {
        // Saving one stops the asking (Settings › Labs asks again).
        if (remember) setVmProvider(picked);
        answer(picked);
      }}
      onCancel={() => {
        answer(null);
      }}
    >
      <Choices ready={ready} os={os} picked={picked} onPick={setPicked} />
    </StartQuestion>
  );
}

/** The ready hypervisors, one row each. */
function Choices({ ready, os, picked, onPick }: { ready: Provider[]; os: string | undefined; picked: Provider; onPick: (p: Provider) => void }) {
  const t = useT();
  return (
    <RadioList label={t("labs.hypervisorAsk.list")} className="mt-4">
      {ready.map((p) => (
        <RadioRow
          key={p}
          compact
          selected={picked === p}
          onSelect={() => {
            onPick(p);
          }}
          title={
            <span className="flex items-center gap-2">
              <HypervisorLogo provider={p} size="sm" />
              {providerName(p, os)}
              {isBetaProvider(p) && <BetaBadge />}
            </span>
          }
        />
      ))}
    </RadioList>
  );
}
