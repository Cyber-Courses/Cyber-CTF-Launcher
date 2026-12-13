"use client";

import { FlaskConical, Pencil, Trash2, Zap } from "lucide-react";
import { Button } from "@/components/ui/button";
import { Spinner } from "@/components/ui/spinner";
import { PROVIDER_NAMES, hasVmTest, type HostCapacity, type ServerHost } from "@/lib/tauri";
import { ServerSelfTest } from "@/features/servers/server-self-test";
import { StatusPill } from "@/components/ui/status-pill";
import { ProviderGlyph } from "@/features/servers/provider-glyph";
import { BetaBadge, isBetaProvider } from "@/components/beta-badge";
import { HostMenu } from "@/features/servers/host-menu";
import { HostExtras, LocalNetworkHint } from "@/features/servers/host-extras";
import { hostStatus, isPrivateHost, type HostTest } from "@/features/servers/servers-model";
import { formatBytes } from "@/lib/format";
import type { VmTest } from "@/features/servers/vm-tests";
import { isMac } from "@/lib/platform";
import { useT, type T } from "@/lib/i18n";

/** What a host row shows beyond the host's saved settings. */
export type HostView = {
  isDefault: boolean;
  /** The labs running on it, as last read. */
  running: number;
  capacity: HostCapacity | null | undefined;
  test: HostTest | "testing" | undefined;
  lastVm: VmTest | undefined;
  /** Whether its VM test is open under the row. */
  vmTesting: boolean;
};

/** What a host row can do, each bound to its host. */
export type HostActions = {
  onTest: () => void;
  onVmTest: () => void;
  onVmTestDone: (result: "ok" | "fail") => void;
  onEdit: () => void;
  onDefault: () => void;
  onRemove: () => void;
};

type Status = ReturnType<typeof hostStatus>;

export function HostRow({ host, view, now, actions }: { host: ServerHost; view: HostView; now: number; actions: HostActions }) {
  const status = hostStatus(view.test);
  return (
    <div className="border-t border-border first:border-t-0">
      <div className="grid min-h-[3.25rem] grid-cols-[2rem_minmax(0,1fr)_auto] items-center gap-3.5 px-4 py-2.5 transition-colors hover:bg-glass">
        <ProviderGlyph provider={host.provider} />
        <HostSummary host={host} view={view} now={now} status={status} onDefault={actions.onDefault} />
        <HostControls view={view} status={status} actions={actions} vmTest={hasVmTest(host.provider)} />
      </div>
      {view.vmTesting && (
        <div className="px-4 pb-3.5">
          <ServerSelfTest id={host.id} provider={host.provider} onDone={actions.onVmTestDone} />
        </div>
      )}
    </div>
  );
}

/** The host's kind, address, node and capacity, as the row's facts line lists them. */
function hostFacts(t: T, host: ServerHost, capacity: HostCapacity | null | undefined): string[] {
  const facts = [PROVIDER_NAMES[host.provider], `${host.username}@${host.host}:${String(host.port)}`];
  if (host.node) facts.push(t("servers.host.node", { node: host.node }));
  if (capacity) {
    facts.push(t("servers.screen.vcpu", { count: capacity.cores }));
    facts.push(t("servers.host.memFree", { free: formatBytes(capacity.memFree), total: formatBytes(capacity.memTotal) }));
  }
  return facts;
}

/** The name and default toggle, the facts, then what is known of the host's labs and tests. */
function HostSummary({ host, view, now, status, onDefault }: { host: ServerHost; view: HostView; now: number; status: Status; onDefault: () => void }) {
  const t = useT();
  const { result, needsPassword, online } = status;
  const failed = result !== null && !result.ok;
  return (
    <div className="min-w-0">
      <p className="flex flex-wrap items-center gap-x-2 gap-y-1 text-[0.8125rem] font-medium text-foreground">
        <span className="truncate">{host.name}</span>
        {isBetaProvider(host.provider) && <BetaBadge />}
        <DefaultToggle isDefault={view.isDefault} onClick={onDefault} />
      </p>
      {/* Wraps between facts (never inside one): CPU and memory stay readable in a narrow
          window or a longer language instead of being cut off. */}
      <p className="mt-0.5 flex flex-wrap gap-x-1.5 font-mono text-[0.6875rem] text-faint">
        {hostFacts(t, host, view.capacity).map((f, i) => (
          <span key={f} className="max-w-full truncate whitespace-nowrap">
            {i > 0 && <span aria-hidden>· </span>}
            {f}
          </span>
        ))}
      </p>
      {/* The running-labs count is filesystem-only and can go stale when a host drops. Only
          trust it once the host answers as Online; an unreachable host must not report a
          phantom count. */}
      <HostExtras running={online ? view.running : 0} lastVm={view.lastVm} now={now} failure={failed ? result.message : null} needsPassword={needsPassword} />
      {/* A denied Local Network permission looks exactly like a host that is down. */}
      {failed && !needsPassword && isMac() && isPrivateHost(host.host) && <LocalNetworkHint />}
    </div>
  );
}

/** The status pill, Test, and the overflow menu (VM test where the core has one, edit, remove). */
function HostControls({ view, status, actions, vmTest }: { view: HostView; status: Status; actions: HostActions; vmTest: boolean }) {
  const t = useT();
  const testing = view.test === "testing";
  const latency = status.result?.latencyMs ?? null;
  return (
    <div className="flex shrink-0 items-center gap-2">
      <StatusPill tone={status.tone} pulse={testing}>
        {t(`servers.host.status.${status.status}`)}
        {latency !== null && <span className="font-mono text-[0.6875rem] font-normal tabular-nums text-faint">{latency} ms</span>}
      </StatusPill>
      <Button variant="outline" size="xs" onClick={actions.onTest} disabled={testing}>
        {testing ? <Spinner className="size-3" /> : <Zap className="size-3" />} {t("servers.host.test")}
      </Button>
      <HostMenu
        items={[
          ...(vmTest
            ? [{ label: view.vmTesting ? t("servers.host.hideVmTest") : t("servers.host.vmTest"), icon: FlaskConical, onClick: actions.onVmTest }]
            : []),
          { label: t("servers.host.edit"), icon: Pencil, onClick: actions.onEdit },
          { label: t("servers.host.remove"), icon: Trash2, danger: true, onClick: actions.onRemove },
        ]}
      />
    </div>
  );
}

/** Beside the host's name, as the Machine page marks its default: an outlined "Default" on the
 *  default host (pressed: a click unsets it), a quiet "Use by default" on the others. */
function DefaultToggle({ isDefault, onClick }: { isDefault: boolean; onClick: () => void }) {
  const t = useT();
  if (!isDefault)
    return (
      <Button variant="ghost" size="xs" className="whitespace-nowrap" onClick={onClick} aria-pressed={false} title={t("servers.host.makeDefaultTitle")}>
        {t("servers.host.setDefault")}
      </Button>
    );
  return (
    <button
      type="button"
      onClick={onClick}
      aria-pressed
      title={t("servers.host.isDefaultTitle")}
      className="rounded-full px-2 py-px font-mono text-[0.625rem] whitespace-nowrap text-jewel-text shadow-[inset_0_0_0_1px_rgb(var(--jewel-rgb)/0.4)]"
    >
      {t("servers.host.default")}
    </button>
  );
}
