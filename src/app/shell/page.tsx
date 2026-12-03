"use client";

import "@xterm/xterm/css/xterm.css";
import { Suspense, useCallback, useRef, useState } from "react";
import { useSearchParams } from "next/navigation";
import { SquareTerminal } from "lucide-react";
import { Button } from "@/components/ui/button";
import { Toaster } from "@/components/ui/toaster";
import { DevMockGate } from "@/components/dev-mock-gate";
import { WindowEndedBar } from "@/components/window-ended-bar";
import { WindowTitleBar } from "@/components/window-title-bar";
import { tell } from "@/lib/failure";
import { useT } from "@/lib/i18n";
import { labAttackShell, type Runtime } from "@/lib/tauri";
import { oneOf } from "@/lib/local-store";
import { useTerminalSession, type ShellState } from "@/app/shell/use-terminal-session";

/** The runtimes a lab's shell window is opened with: every `Runtime` (a new one fails to compile here). */
const RUNTIMES = Object.keys({ DOCKER: true, VM: true, CLOUD: true } satisfies Record<Runtime, true>) as Runtime[];

/** The attack box shell window (opened by `terminal_window`, which names the lab and its runtime
 *  in the address): its session, or why there is none. */
function Shell() {
  const params = useSearchParams();
  const id = params.get("id");
  const runtime = oneOf(params.get("runtime"), RUNTIMES);
  return id && runtime ? <Session id={id} runtime={runtime} /> : <NoLab />;
}

/** A window opened without a lab it knows: nothing to connect to. */
function NoLab() {
  const t = useT();
  return (
    <div className="flex h-screen flex-col bg-background text-foreground">
      <WindowTitleBar toolbar compact className="border-b border-border">
        <span data-tauri-drag-region className="mr-auto truncate text-[0.8125rem] font-semibold text-muted-foreground first-letter:uppercase">
          {t("shell.terminal.failed")}
        </span>
      </WindowTitleBar>
      <p role="alert" className="m-auto px-6 text-center text-[0.8125rem] text-destructive">
        {t("shell.terminal.noLab")}
      </p>
    </div>
  );
}

/** xterm.js over the pseudo-terminal of lab `id`'s attack box. */
function Session({ id, runtime }: { id: string; runtime: Runtime }) {
  const t = useT();
  const host = useRef<HTMLDivElement>(null);
  const [state, setState] = useState<ShellState>({ kind: "connecting" });
  const [attempt, setAttempt] = useState(0);

  useTerminalSession(host, { id, runtime, attempt }, setState);

  const reconnect = useCallback(() => {
    setState({ kind: "connecting" });
    setAttempt((a) => a + 1);
  }, []);
  // The system terminal, for players who prefer theirs; a failure says why.
  const openOutside = () => void labAttackShell(id, runtime).catch(tell(t("shell.terminal.systemTerminalFailed")));

  return (
    <div className="flex h-screen flex-col bg-background text-foreground">
      <TitleBar state={state} onOpenOutside={openOutside} />
      <div className="relative min-h-0 flex-1 p-2">
        <div ref={host} className="h-full w-full" />
        {(state.kind === "ended" || state.kind === "failed") && <EndedBar state={state} onReconnect={reconnect} />}
      </div>
      <Toaster />
    </div>
  );
}

/** The window's title bar, with the session's state and a button that opens the system
 *  terminal instead. */
function TitleBar({ state, onOpenOutside }: { state: ShellState; onOpenOutside: () => void }) {
  const t = useT();
  return (
    <WindowTitleBar toolbar compact className="border-b border-border">
      <span data-tauri-drag-region className="mr-auto truncate text-[0.8125rem] font-semibold text-muted-foreground first-letter:uppercase">
        {state.kind === "connecting"
          ? t("shell.terminal.connecting")
          : state.kind === "open"
            ? t("shell.terminal.open")
            : state.kind === "ended"
              ? t("shell.terminal.ended")
              : t("shell.terminal.failed")}
      </span>
      <Button variant="ghost" size="xs" className="h-6" onClick={onOpenOutside} title={t("shell.terminal.systemTerminalHint")}>
        <SquareTerminal className="size-3.5" /> {t("shell.terminal.systemTerminal")}
      </Button>
    </WindowTitleBar>
  );
}

/** Under an ended or failed session: why, Reconnect and Close. */
function EndedBar({ state, onReconnect }: { state: Extract<ShellState, { kind: "ended" | "failed" }>; onReconnect: () => void }) {
  const t = useT();
  const message =
    state.kind === "failed" ? state.message : state.code ? t("shell.terminal.shellEndedWithCode", { code: state.code }) : t("shell.terminal.shellEnded");
  return <WindowEndedBar failed={state.kind === "failed"} message={message} retry={t("shell.terminal.reconnect")} onRetry={onReconnect} />;
}

export default function ShellWindow() {
  return (
    <DevMockGate>
      <Suspense>
        <Shell />
      </Suspense>
    </DevMockGate>
  );
}
