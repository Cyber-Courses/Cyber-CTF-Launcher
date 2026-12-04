"use client";

import { AppWindow, Monitor } from "lucide-react";
import { Button } from "@/components/ui/button";
import { Spinner } from "@/components/ui/spinner";
import { Panel, PanelHeader } from "@/components/ui/panel";
import type { LabConsole, LabMachine } from "@/lib/tauri";
import { useT } from "@/lib/i18n";

/** The machines whose screen the lab page offers: the lab's own VMs whose run says anything of
 *  their screen (a container says nothing), the attack box apart (its card has its own). */
export function screenMachines(machines: LabMachine[]): LabMachine[] {
  return machines.filter((m) => !m.infra && m.console !== null);
}

/** Whether `m`'s screen can open now: it has one, it runs, and the run found it there and
 *  answering (a VM started before screens were given one has none). */
export function screenOpens(m: LabMachine): boolean {
  return m.console !== null && m.console.protocol !== "none" && m.state === "running" && !m.console.unavailable;
}

/** The app of `m`'s hypervisor this computer has to open it in, once it runs (none for
 *  vagrant-qemu, or an app this computer lacks). */
export function nativeApp(m: LabMachine): string | null {
  return m.state === "running" ? (m.console?.nativeApp ?? null) : null;
}

/** The lab's machines with a screen (their graphical console), each with a Screen button, or
 *  why it has none (the run's words) or waits (not running, or being set up). The Screen opens it
 *  in its own window, else in the hypervisor's own app where only that shows it (Hyper-V's
 *  VMConnect): the same button whatever shows it. An "Open in …" beside it where both do. */
export function ScreensPanel({
  machines,
  onOpen,
  onOpenNative,
  opening = null,
  error,
}: {
  machines: LabMachine[];
  onOpen: (machine: string) => void;
  onOpenNative?: (machine: string) => void;
  /** The machine whose hypervisor's app is opening, until its window is handed over. */
  opening?: string | null;
  error?: string | null;
}) {
  const t = useT();
  const shown = screenMachines(machines);
  if (shown.length === 0) return null;
  return (
    <Panel>
      <PanelHeader title={t("labs.screens.title")} />
      <ul className="divide-y divide-border">
        {shown.map((m) => (
          <li key={m.name} className="flex flex-wrap items-center justify-between gap-x-3 gap-y-2 px-4 py-2.5">
            <div className="min-w-32 flex-1">
              <p className="truncate font-mono text-[0.75rem]">{m.name}</p>
              <ScreenNote machine={m} native={!!onOpenNative && nativeApp(m) !== null} />
            </div>
            <div className="flex shrink-0 gap-2">
              <ScreenButton machine={m} onOpen={onOpen} onOpenNative={onOpenNative} opening={opening === m.name} />
              {screenOpens(m) && <NativeButton machine={m} onOpen={onOpenNative} opening={opening === m.name} />}
            </div>
          </li>
        ))}
      </ul>
      {error && <p className="border-t border-border px-4 py-2 text-[0.75rem] text-destructive">{error}</p>}
    </Panel>
  );
}

/** The Screen button: `machine`'s screen in its own window when it opens there, else in its
 *  hypervisor's own app (`onOpenNative`), opening until that app's window is handed over. */
function ScreenButton({
  machine: m,
  onOpen,
  onOpenNative,
  opening,
}: {
  machine: LabMachine;
  onOpen: (machine: string) => void;
  onOpenNative?: (machine: string) => void;
  opening: boolean;
}) {
  const t = useT();
  const builtIn = screenOpens(m);
  const open = builtIn ? onOpen : nativeApp(m) ? onOpenNative : undefined;
  if (!open) return null;
  const waits = !builtIn && opening;
  return (
    <Button
      variant="outline"
      size="sm"
      disabled={waits}
      onClick={() => {
        open(m.name);
      }}
      aria-label={t("labs.screens.openOf", { machine: m.name })}
    >
      {waits ? <Spinner className="size-3.5" /> : <Monitor className="size-3.5" />} {waits ? t("labs.screens.opening") : t("labs.screens.open")}
    </Button>
  );
}

/** "Open in VirtualBox": `machine` in its hypervisor's own app, where this computer has it. */
function NativeButton({ machine: m, onOpen, opening }: { machine: LabMachine; onOpen?: (machine: string) => void; opening: boolean }) {
  const t = useT();
  const app = nativeApp(m);
  if (!app || !onOpen) return null;
  return (
    <Button
      variant="ghost"
      size="sm"
      disabled={opening}
      onClick={() => {
        onOpen(m.name);
      }}
      aria-label={t("labs.screens.openNativeOf", { machine: m.name, app })}
    >
      {opening ? <Spinner className="size-3.5" /> : <AppWindow className="size-3.5" />}{" "}
      {opening ? t("labs.screens.openingNative", { app }) : t("labs.screens.openNative", { app })}
    </Button>
  );
}

/** What to say of `m`'s screen `c`, a running machine's: why it can't show now, or how it shows. */
function runningNote(c: LabConsole, t: ReturnType<typeof useT>): string {
  if (c.unavailable) return t("labs.screens.unavailable", { why: c.unavailable });
  return t(c.protocol === "rdp" ? "labs.screens.rdp" : "labs.screens.vnc");
}

/** Under a machine's name: its screen's protocol, why it has none or can't show now, or that it
 *  waits for the machine (being set up, or not running). Nothing for a machine with no screen
 *  here that opens in its hypervisor's app: the button beside it says it all (Hyper-V's). */
function ScreenNote({ machine: m, native }: { machine: LabMachine; native: boolean }) {
  const t = useT();
  const c = m.console;
  if (!c || (c.protocol === "none" && native)) return null;
  let text: string;
  if (c.protocol === "none") text = t("labs.screens.none", { why: c.note ?? "" });
  else if (m.state === "busy") text = t("labs.screens.busy");
  else if (m.state !== "running") text = t("labs.screens.notRunning");
  else text = runningNote(c, t);
  return <p className="text-[0.6875rem] leading-snug text-muted-foreground">{text}</p>;
}
