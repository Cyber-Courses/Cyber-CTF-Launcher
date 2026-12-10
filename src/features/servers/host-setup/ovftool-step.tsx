"use client";

import { useEffect, useState, type ReactNode } from "react";
import { ExternalLink, FolderOpen, PackageSearch } from "lucide-react";
import { Button } from "@/components/ui/button";
import { Spinner } from "@/components/ui/spinner";
import { Requirement } from "@/features/machine/setup-steps/parts";
import { Step } from "@/features/servers/host-setup/form";
import { BackNav, ContinueButton } from "@/features/servers/host-setup/step-nav";
import { useRereadOnFocus } from "@/lib/focus-reread";
import { isVisible } from "@/lib/visibility";
import type { HostSetup } from "@/features/servers/host-setup/use-host-setup";
import { PROVIDER_NAMES, PROVIDER_NAMES_ON, ovftoolPlace, type OvftoolLocation, type OvftoolPlaced, type SystemReport } from "@/lib/tauri";
import { openExternal } from "@/lib/failure";
import { pickFolder } from "@/lib/pickers";
import { describeError } from "@/lib/errors";
import { useAction } from "@/lib/use-action";
import { useT, type T } from "@/lib/i18n";

/** Broadcom's free downloads of each desktop hypervisor, which ships the OVF Tool. */
const FUSION_URL = "https://support.broadcom.com/group/ecx/productdownloads?subfamily=VMware%20Fusion&freeDownloads=true";
const WORKSTATION_URL = "https://support.broadcom.com/group/ecx/productdownloads?subfamily=VMware%20Workstation%20Pro&freeDownloads=true";
/** The standalone OVF Tool's page at Broadcom. */
const OVFTOOL_URL = "https://developer.broadcom.com/tools/open-virtualization-format-ovf-tool/latest";

/** The desktop hypervisor that ships the OVF Tool on this machine, when one runs here: Fusion on
 *  a Mac, Workstation on an x64 PC (Windows or Linux; there is none for Arm). */
function ovftoolHypervisor(report: Pick<SystemReport, "os" | "arch"> | null): { name: string; url: string } | null {
  if (!report) return null;
  // VMware's desktop hypervisor as the core names it on this OS: Fusion on a Mac, Workstation elsewhere.
  const name = (os: "macos" | "windows" | "linux") => PROVIDER_NAMES_ON[os].vmware_desktop ?? PROVIDER_NAMES.vmware_desktop;
  if (report.os === "macos") return { name: name(report.os), url: FUSION_URL };
  // Windows or Linux, the other two: Workstation is x64 only.
  if (report.arch === "x86_64") return { name: name(report.os), url: WORKSTATION_URL };
  return null;
}

/** The row's detail: the version found and where; else why the one found doesn't run; else
 *  what the tool is for. */
function detail(t: T, ok: boolean, version: string | null | undefined, at: OvftoolLocation | null | undefined): string {
  if (ok && at)
    return t("servers.setup.tools.ovftoolFound", {
      version: version ?? t("servers.setup.tools.installed"),
      where: t(`servers.setup.tools.ovftoolWhere.${at.source}`),
      path: at.path,
    });
  if (ok) return version ?? t("servers.setup.tools.installed");
  if (at?.needsRosetta) return t("servers.setup.tools.ovftoolRosetta", { path: at.path });
  if (at) return t("servers.setup.tools.ovftoolNoRun", { path: at.path });
  return t("servers.setup.tools.ovftool");
}

/** What placing a picked folder came to, in the player's words. */
function said(t: T, placed: OvftoolPlaced): string {
  if (placed.outcome === "placed") return placed.needsRosetta ? t("servers.setup.tools.placedRosetta") : t("servers.setup.tools.placed", { path: placed.path });
  if (placed.reason === "notVmware" && !placed.detail) return t("servers.setup.tools.refused.notVmwareUnknown");
  return t(`servers.setup.tools.refused.${placed.reason}`, { detail: placed.detail ?? "", team: placed.detail ?? "" });
}

/** Picks the unpacked OVF Tool folder and has the core place it; what came of it, to say. */
function usePlaceOvftool(onRefresh: () => void) {
  const t = useT();
  const [busy, setBusy] = useState(false);
  const [note, setNote] = useState<{ text: string; ok: boolean } | null>(null);
  const place = async () => {
    const folder = await pickFolder({ title: t("servers.setup.tools.pickOvftool") });
    if (folder === null) return;
    setBusy(true);
    setNote({ text: t("servers.setup.tools.placing"), ok: true });
    try {
      const placed = await ovftoolPlace(folder);
      setNote({ text: said(t, placed), ok: placed.outcome === "placed" });
      if (placed.outcome === "placed") onRefresh();
    } finally {
      setBusy(false);
    }
  };
  // Guarded from the click, the folder picker included: one placement at a time.
  const placing = useAction(() =>
    place().catch((e: unknown) => {
      setNote({ text: describeError(e), ok: false });
    }),
  );
  return { busy, note, choose: placing.run };
}

/** How often the step asks for the OVF Tool again while it waits for the player to install it. */
export const OVFTOOL_RECHECK_MS = 5000;

/** Asks for the OVF Tool again every few seconds while it is missing and the window is on screen,
 *  and when the window comes back (the player installed it elsewhere meanwhile). */
function useAutoCheck(missing: boolean, recheck: () => void) {
  useRereadOnFocus(() => {
    if (missing) recheck();
  });
  useEffect(() => {
    if (!missing) return;
    const timer = setInterval(() => {
      if (isVisible()) recheck();
    }, OVFTOOL_RECHECK_MS);
    return () => {
      clearInterval(timer);
    };
  }, [missing, recheck]);
}

/** One way to get the OVF Tool: its number, what it is, what to do, and its buttons. */
function Way({ n, title, children, actions }: { n: number; title: string; children: ReactNode; actions: ReactNode }) {
  return (
    <li className="flex gap-3 border-t border-border px-4 py-3 first:border-t-0">
      <span className="grid size-5 shrink-0 place-items-center rounded-full bg-glass-2 font-mono text-[0.6875rem] text-muted-foreground shadow-[inset_0_0_0_1px_var(--input)]">
        {n}
      </span>
      <span className="min-w-0 flex-1">
        <span className="block text-[0.8125rem] text-foreground">{title}</span>
        <span className="mt-0.5 block text-[0.75rem] leading-relaxed break-words text-muted-foreground">{children}</span>
        <span className="mt-2 flex flex-wrap gap-2">{actions}</span>
      </span>
    </li>
  );
}

/** A Broadcom page, opened in the browser. */
function LinkButton({ url, label }: { url: string; label: string }) {
  return (
    <Button
      variant="outline"
      size="xs"
      onClick={() => {
        openExternal(url);
      }}
    >
      <ExternalLink className="size-3" /> {label}
    </Button>
  );
}

/** The ways to get the OVF Tool, numbered: the desktop hypervisor that ships it (where one runs
 *  here), or the standalone download, whose unpacked folder the app places. */
function Ways({ s }: { s: HostSetup }) {
  const t = useT();
  const { report, onRefresh } = s;
  const { canInstallTools } = s.tools;
  const { busy, note, choose } = usePlaceOvftool(onRefresh);
  const hypervisor = ovftoolHypervisor(report);
  const linux = report?.os === "linux";
  let n = 0;
  return (
    <div className="surface-panel mt-3 overflow-hidden rounded-control">
      <p className="px-4 pt-3 text-[0.75rem] font-medium text-muted-foreground">{t("servers.setup.ovftool.waysTitle")}</p>
      <ol>
        {hypervisor && (
          <Way
            n={++n}
            title={t("servers.setup.ovftool.hypervisorTitle", { name: hypervisor.name })}
            actions={<LinkButton url={hypervisor.url} label={t("servers.setup.tools.getHypervisor", { name: hypervisor.name })} />}
          >
            {t("servers.setup.ovftool.hypervisorDetail", { name: hypervisor.name })}
            {linux && (
              <>
                {" "}
                {t("servers.setup.ovftool.linuxBundle")} <code className="font-mono text-foreground">sudo sh VMware-Workstation-*.bundle</code>
              </>
            )}
          </Way>
        )}
        <Way
          n={++n}
          title={t("servers.setup.ovftool.standaloneTitle")}
          actions={
            <>
              <LinkButton url={OVFTOOL_URL} label={t("servers.setup.tools.getStandalone")} />
              <Button variant="outline" size="xs" disabled={busy || !canInstallTools} onClick={choose}>
                <FolderOpen className="size-3" /> {t("servers.setup.tools.useDownloaded")}
              </Button>
            </>
          }
        >
          {t("servers.setup.ovftool.standaloneDetail")}
        </Way>
      </ol>
      {note && (
        <p role="status" className={`border-t border-border px-4 py-2 text-[0.75rem] break-words ${note.ok ? "text-muted-foreground" : "text-destructive"}`}>
          {note.text}
        </p>
      )}
    </div>
  );
}

/** ESXi's second tools step, VMware's OVF Tool, which the launcher can't install itself: found
 *  (its version and where), or the ways to get it, while the step looks for it on its own. */
export function OvftoolStep({ s }: { s: HostSetup }) {
  const t = useT();
  const { ovftool, recheckOvftool } = s;
  const { ovftoolOk } = s.tools;
  const { back, next } = s.nav;
  const checked = ovftool !== null;
  useAutoCheck(checked && !ovftoolOk, recheckOvftool);
  return (
    <Step icon={PackageSearch} title={t("servers.setup.ovftool.title")} description={t("servers.setup.ovftool.description")}>
      <div className="surface-panel overflow-hidden rounded-control">
        {!checked ? (
          <div className="flex items-center gap-2 px-4 py-3 text-[0.8125rem] text-muted-foreground">
            <Spinner className="size-4" /> {t("servers.setup.tools.checking")}
          </div>
        ) : (
          <Requirement
            ok={ovftoolOk}
            title="VMware OVF Tool"
            detail={detail(t, ovftoolOk, ovftool.tool.version, ovftool.location)}
            action={
              ovftoolOk ? null : (
                <span className="flex items-center gap-1.5 text-[0.6875rem] text-faint">
                  <span aria-hidden className="size-1.5 animate-pulse rounded-full bg-current" /> {t("servers.setup.ovftool.watching")}
                </span>
              )
            }
          />
        )}
      </div>
      {checked && !ovftoolOk && <Ways s={s} />}
      <BackNav onBack={back}>
        <ContinueButton onClick={next} disabled={!ovftoolOk} />
      </BackNav>
    </Step>
  );
}
