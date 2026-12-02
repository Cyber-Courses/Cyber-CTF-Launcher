"use client";

import { AlertCircle, ExternalLink, RotateCw } from "lucide-react";
import { Button } from "@/components/ui/button";
import { type Engine } from "@/features/machine/setup-steps/engines";
import { type ActionProps } from "@/features/machine/setup-steps/engine-action";
import { BusyLabel } from "@/features/machine/setup-steps/parts";
import { LiveHint } from "@/features/machine/install-asks";
import { openExternal } from "@/lib/failure";
import { useT } from "@/lib/i18n";

/** Starts the installed engine. Docker Desktop shows Docker's agreement at its first start, which
 *  the player accepts in its own window (nothing accepts it for them): a live hint says so while
 *  it starts, and while it waits for them. */
export function StartEngine({ choice, actions }: ActionProps) {
  const t = useT();
  const { starting } = actions;
  const startError = actions.startError(choice.id);
  const desktop = choice.id === "docker-desktop";
  const hint = actions.waitingForAgreement(choice.id)
    ? [t("machine.asks.now.agreementWaiting", { app: choice.name })]
    : desktop && starting
      ? [t("machine.engine.starting", { engine: choice.name }), t("machine.engine.startingDockerDesktop")]
      : null;
  const startButton = (
    <Button
      variant="primary"
      size="sm"
      className="shrink-0"
      disabled={starting}
      onClick={() => {
        actions.start(choice.id);
      }}
    >
      <BusyLabel busy={starting} label={t("machine.engine.startingButton")}>
        {startError ? (
          <>
            <RotateCw className="size-3.5" /> {t("shell.screen.tryAgain")}
          </>
        ) : (
          t("machine.engine.start", { engine: choice.name })
        )}
      </BusyLabel>
    </Button>
  );
  if (startError && !hint) return <StartFailed engine={choice} error={startError} startButton={startButton} />;
  return (
    <>
      {hint ? (
        <div className="min-w-0 flex-1">
          <LiveHint said={hint} />
        </div>
      ) : (
        <span className="text-[0.8125rem] text-muted-foreground">
          {starting ? t("machine.engine.starting", { engine: choice.name }) : t("machine.engine.notRunning", { engine: choice.name })}
        </span>
      )}
      {startButton}
    </>
  );
}

/** A failed start: why, on a line of its own the width of the row (not squeezed beside the
 *  buttons), then where the engine stands, its site (when it turns out broken or gone) and Try
 *  again. */
function StartFailed({ engine, error, startButton }: { engine: Engine; error: string; startButton: React.ReactNode }) {
  const t = useT();
  return (
    <div className="flex min-w-0 flex-1 flex-col gap-2.5">
      <p role="alert" className="flex items-start gap-2 text-[0.8125rem] leading-snug text-foreground">
        <AlertCircle className="mt-0.5 size-4 shrink-0 text-destructive" />
        <span className="min-w-0">{error}</span>
      </p>
      <div className="flex items-center justify-between gap-3">
        <span className="text-[0.75rem] text-muted-foreground">{t("machine.engine.notRunning", { engine: engine.name })}</span>
        <span className="flex shrink-0 gap-2">
          <GetButton engine={engine} />
          {startButton}
        </span>
      </div>
    </div>
  );
}

export function GetButton({ engine }: { engine: Engine }) {
  const t = useT();
  return (
    <Button
      variant="outline"
      size="sm"
      onClick={() => {
        openExternal(engine.url);
      }}
    >
      <ExternalLink className="size-3.5" /> {t("machine.engine.get", { name: engine.name })}
    </Button>
  );
}
