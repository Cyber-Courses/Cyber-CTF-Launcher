"use client";

import { AppWindow, Crosshair, Monitor, Terminal } from "lucide-react";
import { Button } from "@/components/ui/button";
import { LogConsole } from "@/components/ui/log-console";
import { CopyValue } from "@/components/ui/copy-value";
import { KeyValue, Panel, PanelHeader } from "@/components/ui/panel";
import { StatusDot } from "@/components/ui/status-pill";
import { Spinner } from "@/components/ui/spinner";
import { BoxControls } from "@/features/labs/attack-box-controls";
import { PasswordValue } from "@/features/labs/password-value";
import type { AttackBox } from "@/features/labs/use-attack-box";
import { useT } from "@/lib/i18n";
import type { SignIn } from "@/lib/tauri";
import { isFailedLine } from "@/lib/log-marks";

/** The box's hypervisor's own app this computer has ("VirtualBox"), once the box runs: what
 *  opens the box in it, and whether it is opening. */
export type NativeWay = { app: string; open: () => void; opening: boolean };

/** The attack box card in the lab page's side rail. The box is one more machine of the lab,
 *  wherever it runs (`host`: the server or cloud account of a remote lab): a Kali VM among a VM
 *  lab's, a container among a container lab's; shown as the runner reports it. */
export function AttackBoxPanel({
  box,
  running,
  host,
  onShell,
  shellReady,
  onScreen,
  native = null,
}: {
  box: AttackBox;
  running: boolean;
  host: string | null;
  onShell?: () => void;
  shellReady?: boolean;
  /** Opens the box's screen (its graphical console), when it has one that opens now. */
  onScreen?: () => void;
  native?: NativeWay | null;
}) {
  const t = useT();
  const { status, busy, log, name, vm, signIn } = box;
  const up = !!status?.running;
  const tone = up ? "ok" : busy ? "warn" : "muted";
  const hasWays = (!!shellReady && !!onShell) || !!onScreen || !!native;
  return (
    <Panel>
      <PanelHeader
        title={
          <>
            <StatusDot tone={tone} pulse={busy} />
            {vm ? t("labs.attackBox.attackVm") : t("labs.attackBox.attackBox")}
            {up && <span className="text-[0.75rem] font-normal text-muted-foreground">{t("labs.attackBox.running")}</span>}
          </>
        }
        action={
          <span className="inline-block max-w-[9.5rem] truncate align-bottom font-mono text-[0.6875rem] text-faint" title={name}>
            {name}
          </span>
        }
      />
      {/* Once it runs (and the lab's start is done), the ways in come first: the card's point. */}
      {up && running && hasWays && (
        <div className="space-y-2 p-4">
          <WaysIn onShell={shellReady ? onShell : undefined} onScreen={onScreen} native={native} />
        </div>
      )}
      <BoxFacts box={box} running={running} host={host} />
      <div className="space-y-3 border-t border-border p-4">
        {/* What the box is, until it runs; then only what its password is for. */}
        <p className="text-[0.75rem] leading-relaxed text-muted-foreground">
          {up && signIn ? t("labs.attackBox.credentialsHint", { user: signIn.user }) : t(vm ? "labs.attackBox.vmHint" : "labs.attackBox.containerHint")}
        </p>
        {running && <BoxControls box={box} />}
        {(busy || log.some(isFailedLine)) && log.length > 0 && (
          <LogConsole lines={log} running={busy} title={vm ? t("labs.attackBox.attackVm") : t("labs.attackBox.attackBox")} />
        )}
      </div>
    </Panel>
  );
}

/** The box's rows: its state in words until it runs (the header says it then), and for a box on
 *  a server or cloud account (which one); then its address and how to sign in. */
function BoxFacts({ box, running, host }: { box: AttackBox; running: boolean; host: string | null }) {
  const t = useT();
  const { status, busy, signIn } = box;
  const up = !!status?.running;
  return (
    <>
      {(!up || host) && (
        <KeyValue k={t("labs.attackBox.status")}>
          <BoxState running={running} host={host} up={up} busy={busy} />
        </KeyValue>
      )}
      {up && status.ip && (
        <KeyValue k={t("labs.attackBox.address")}>
          <CopyValue text={status.ip} />
        </KeyValue>
      )}
      {up && signIn && <Credentials signIn={signIn} />}
    </>
  );
}

/** How the player signs in where the box asks for a password: its account, and its password
 *  masked until Show. */
function Credentials({ signIn }: { signIn: SignIn }) {
  const t = useT();
  return (
    <KeyValue k={t("labs.attackBox.credentials")}>
      <span className="inline-flex flex-wrap items-center justify-end gap-1.5">
        <CopyValue text={signIn.user} />
        <PasswordValue password={signIn.password} />
      </span>
    </KeyValue>
  );
}

/** The box's ways in: its shell, its screen when it has one, and its hypervisor's own app. */
function WaysIn({ onShell, onScreen, native }: { onShell?: () => void; onScreen?: () => void; native: NativeWay | null }) {
  const t = useT();
  return (
    <>
      {onShell && (
        <Button variant="primary" size="sm" className="w-full" data-tour="attack-shell" onClick={onShell}>
          <Terminal className="size-3.5" /> {t("labs.attackBox.openShell")}
        </Button>
      )}
      {onScreen && (
        <Button variant="outline" size="sm" className="w-full" onClick={onScreen}>
          <Monitor className="size-3.5" /> {t("labs.attackBox.openScreen")}
        </Button>
      )}
      {/* The app's own button beside the built-in screen; where only the app shows it, the Screen
          button opens it. */}
      {native && !onScreen && (
        <Button variant="outline" size="sm" className="w-full" disabled={native.opening} onClick={native.open}>
          {native.opening ? <Spinner className="size-3.5" /> : <Monitor className="size-3.5" />}{" "}
          {native.opening ? t("labs.screens.opening") : t("labs.attackBox.openScreen")}
        </Button>
      )}
      {native && onScreen && (
        <Button variant="ghost" size="sm" className="w-full" disabled={native.opening} onClick={native.open}>
          {native.opening ? <Spinner className="size-3.5" /> : <AppWindow className="size-3.5" />}{" "}
          {native.opening ? t("labs.screens.openingNative", { app: native.app }) : t("labs.attackBox.openNative", { app: native.app })}
        </Button>
      )}
    </>
  );
}

/** Where the box stands, as the runner reports it: running (on the lab's server or cloud
 *  account, for a remote lab), starting, not started (or it starts with the lab). */
function BoxState({ running, host, up, busy }: { running: boolean; host: string | null; up: boolean; busy: boolean }) {
  const t = useT();
  if (up)
    return (
      <span className="inline-flex items-center gap-1.5">
        <Crosshair className="size-3.5 text-you-text" /> {host ? t("labs.attackBox.runningOn", { host }) : t("labs.attackBox.running")}
      </span>
    );
  if (busy)
    return (
      <span className="inline-flex items-center gap-1.5 text-muted-foreground">
        <Spinner className="size-3" /> {t("labs.attackBox.starting")}
      </span>
    );
  return <span className="text-muted-foreground">{running ? t("labs.attackBox.notStarted") : t("labs.attackBox.startsWithLab")}</span>;
}
