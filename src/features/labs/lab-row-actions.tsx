"use client";

import { type ButtonHTMLAttributes } from "react";
import { LogIn, Trash2, Wrench } from "lucide-react";
import { machineOpenSetup, serverOpenSetup, type LabStatus, type Park } from "@/lib/tauri";
import { Button } from "@/components/ui/button";
import { tell } from "@/lib/failure";
import { useT } from "@/lib/i18n";

// A lab list row's action (see LabRow).

/** A row action: compact, drawn above the title's stretched click area (see LabRow). */
function RowButton({ danger = false, ...props }: ButtonHTMLAttributes<HTMLButtonElement> & { danger?: boolean }) {
  return <Button size="xs" variant={danger ? "destructive" : "outline"} {...props} />;
}

/** Where a row's lab stands, as its action reads it. */
type RowActionState = {
  running: boolean;
  parked: LabStatus["parked"] | false;
  /** This session runs an operation on it. */
  busy: boolean;
  /** The operation in flight, as a word, while busy. */
  doing: string | null;
  /** What this machine is missing to run it, or null. */
  setup: string | null;
  /** The setup action connects a cloud account. */
  connectCloud: boolean;
  /** How a running lab can be set aside, keeping its machines (its status's `controls`): shut
   *  down first, else paused; none when it can only be deleted. */
  parks?: Park | null;
};

type RowActionProps = {
  state: RowActionState;
  loggedIn: boolean;
  onLogin?: () => Promise<boolean>;
  /** Once the sign-in the row started went through: go on with what the row is for. */
  onSignedIn?: () => void;
  /** Asks to confirm the stop. */
  onStop: () => void;
  /** Sets a running lab aside as `parks` says. */
  onPark?: (mode: Park) => void;
  onResume?: () => void;
};

/** The row action: Shut down (or Pause) and Delete while it runs, Resume when parked, setup or
 *  sign-in when needed. */
export function RowAction(p: RowActionProps) {
  const t = useT();
  const { running, parked, busy, doing, setup, connectCloud } = p.state;
  if (running) return <RunningActions busy={busy} doing={doing} parks={p.onPark ? (p.state.parks ?? null) : null} onPark={p.onPark} onStop={p.onStop} />;
  if (parked) return <ParkedActions parked={parked} busy={busy} doing={doing} onResume={p.onResume} />;
  if (setup) return <SetupAction setup={setup} connectCloud={connectCloud} />;
  const { onLogin, onSignedIn } = p;
  if (!p.loggedIn && onLogin)
    return (
      <RowButton
        onClick={() => {
          onLogin()
            .then((signedIn) => {
              if (signedIn) onSignedIn?.();
            })
            .catch(tell(t("labs.row.signInFailed")));
        }}
        title={t("labs.row.signInHint")}
      >
        <LogIn className="size-3" /> {t("labs.row.signIn")}
      </RowButton>
    );
  return null;
}

const PARK_WORDS = {
  shutdown: { idle: "labs.detail.shutDown", hint: "labs.detail.shutdownHint" },
  pause: { idle: "labs.detail.pause", hint: "labs.detail.pauseHint" },
} as const satisfies Record<Park, { idle: string; hint: string }>;

/** A running lab: what keeps its machines (Shut down, else Pause) as the row's word, and Delete
 *  as a quiet icon beside it (asked first): a running lab's one visible action was a red Delete,
 *  the most destructive thing to do to it. Without a way to keep it, Delete is the word, outlined.
 *  While busy, what it is doing. What it serves opens from its page. */
function RunningActions({
  busy,
  doing,
  parks,
  onPark,
  onStop,
}: {
  busy: boolean;
  doing: string | null;
  parks: Park | null;
  onPark?: (mode: Park) => void;
  onStop: () => void;
}) {
  const t = useT();
  if (doing) return <RowButton disabled>{doing}</RowButton>;
  if (!parks || !onPark)
    return (
      <RowButton onClick={onStop} disabled={busy} title={t("labs.detail.removeHint")}>
        {t("labs.row.stop")}
      </RowButton>
    );
  return (
    <>
      <RowButton
        onClick={() => {
          onPark(parks);
        }}
        disabled={busy}
        title={t(PARK_WORDS[parks].hint)}
      >
        {t(PARK_WORDS[parks].idle)}
      </RowButton>
      <Button variant="ghost" size="icon-sm" onClick={onStop} disabled={busy} title={t("labs.detail.removeHint")} aria-label={t("labs.detail.stopRemove")}>
        <Trash2 className="size-3.5" />
      </Button>
    </>
  );
}

/** A paused or shut-down lab: how it was left, and Resume. */
function ParkedActions({
  parked,
  busy,
  doing,
  onResume,
}: {
  parked: NonNullable<LabStatus["parked"]>;
  busy: boolean;
  doing: string | null;
  onResume?: () => void;
}) {
  const t = useT();
  return (
    <>
      <span className="hidden font-mono text-[0.6875rem] text-faint @min-[30rem]:inline">
        {parked === "pause" ? t("labs.row.paused") : t("labs.row.shutDown")}
      </span>
      {onResume && (
        <RowButton onClick={onResume} disabled={busy} title={t("labs.row.resumeHint")}>
          {doing ?? t("labs.row.resume")}
        </RowButton>
      )}
    </>
  );
}

/** What this machine is missing: connect a cloud account, or set the machine up. */
function SetupAction({ setup, connectCloud }: { setup: string; connectCloud: boolean }) {
  const t = useT();
  if (connectCloud)
    return (
      <RowButton
        onClick={() => {
          serverOpenSetup(null, "cloud").catch(tell(t("labs.row.connectFailed")));
        }}
        title={t("labs.row.connectHint", { setup })}
      >
        <Wrench className="size-3" /> {t("labs.row.connect")}
      </RowButton>
    );
  return (
    <RowButton
      onClick={() => {
        machineOpenSetup().catch(tell(t("labs.row.setupFailed")));
      }}
      title={t("labs.row.setupHint", { setup })}
    >
      <Wrench className="size-3" /> {t("labs.row.setUp")}
    </RowButton>
  );
}
