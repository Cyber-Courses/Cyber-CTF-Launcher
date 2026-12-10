"use client";

import { ExternalLink } from "lucide-react";
import { Button } from "@/components/ui/button";
import { CmdRow, Requirement } from "@/features/machine/setup-steps/parts";
import { type SystemReport } from "@/lib/tauri";
import { openExternal } from "@/lib/failure";
import { useT } from "@/lib/i18n";

/** macOS's Software Update pane, in System Settings: where the Command Line Tools are updated. */
const SOFTWARE_UPDATE = "x-apple.systempreferences:com.apple.Software-Update-Settings.extension";
const BREW_INSTALL = '/bin/bash -c "$(curl -fsSL https://raw.githubusercontent.com/Homebrew/install/HEAD/install.sh)"';
/** MacPorts' installer packages, one per macOS version, and what they need first. */
const MACPORTS_INSTALL = "https://www.macports.org/install.php";
const XCODE_TOOLS = "xcode-select --install";

/** The package manager the installs go through: found, or how to get it on this OS. */
export function PackageManagerStep({ report }: { report: SystemReport }) {
  const t = useT();
  // Homebrew builds from source on Intel Macs (no bottles since macOS 26): an Intel Mac that
  // still installs through Homebrew is told so before the installs, so a long "Installing…" isn't
  // taken for a hang. One without a package manager is sent to MacPorts instead.
  const intelBrew = report.os === "macos" && report.arch === "x86_64" && report.pkgManager.installed && report.pkgManager.name === "Homebrew" && (
    <p className="mt-3 text-[0.75rem] text-muted-foreground">{t("machine.body.pkgmgr.intelMac")}</p>
  );
  if (report.pkgManager.installed) {
    return (
      <>
        <div className="overflow-hidden rounded-control bg-glass shadow-[inset_0_0_0_1px_var(--border)]">
          <Requirement ok title={report.pkgManager.name} detail={report.pkgManager.version ?? t("machine.body.installed")} action={null} />
          {/* Homebrew's own check (the machine check asks it): said here, before an install
              minutes into the setup fails on it. */}
          {report.commandLineToolsOutdated && <OutdatedTools />}
        </div>
        {intelBrew}
      </>
    );
  }
  return <GetPackageManager report={report} />;
}

/** MacPorts' installer on an Intel Mac, which Homebrew no longer supports: the Command Line Tools
 *  first, then the package for this macOS from MacPorts' site. */
function GetMacPorts() {
  const t = useT();
  return (
    <div className="space-y-2">
      <p className="text-[0.75rem] text-muted-foreground">{t("machine.body.pkgmgr.intelMacPorts")}</p>
      <p className="text-[0.8125rem] text-muted-foreground">{t("machine.body.pkgmgr.macportsTools")}</p>
      <CmdRow cmd={XCODE_TOOLS} />
      <p className="text-[0.8125rem] text-muted-foreground">{t("machine.body.pkgmgr.macportsRun")}</p>
      <button
        onClick={() => {
          openExternal(MACPORTS_INSTALL);
        }}
        className="inline-flex items-center gap-1.5 text-[0.75rem] text-jewel-text hover:underline"
      >
        <ExternalLink className="size-3.5" /> macports.org
      </button>
    </div>
  );
}

/** The Command Line Tools found too old: the state and the way to Software Update on one line,
 *  as the other requirements read, then why it matters and what to install there. */
function OutdatedTools() {
  const t = useT();
  return (
    <>
      <Requirement
        ok={false}
        title={t("machine.body.pkgmgr.clt")}
        detail={t("machine.body.pkgmgr.cltOutdatedShort")}
        action={
          <Button
            variant="outline"
            size="xs"
            onClick={() => {
              openExternal(SOFTWARE_UPDATE);
            }}
          >
            <ExternalLink className="size-3.5" /> {t("machine.body.pkgmgr.cltOpen")}
          </Button>
        }
      />
      {/* Under the title (past the row's dot and gap). */}
      <p className="-mt-1 pr-4 pb-3 pl-[2.85rem] text-left text-[0.75rem] leading-relaxed text-muted-foreground">{t("machine.body.pkgmgr.cltOutdated")}</p>
    </>
  );
}

/** MacPorts' installer on an Intel Mac, Homebrew's install line on Apple silicon, winget from the
 *  Store on Windows, the distro's own on Linux. */
function GetPackageManager({ report }: { report: SystemReport }) {
  const t = useT();
  if (report.os === "macos" && report.arch === "x86_64") return <GetMacPorts />;
  if (report.os === "macos")
    return (
      <div className="space-y-2">
        <p className="text-[0.8125rem] text-muted-foreground">{t("machine.body.pkgmgr.macRun")}</p>
        <CmdRow cmd={BREW_INSTALL} />
        <button
          onClick={() => {
            openExternal("https://brew.sh");
          }}
          className="inline-flex items-center gap-1.5 text-[0.75rem] text-jewel-text hover:underline"
        >
          <ExternalLink className="size-3.5" /> brew.sh
        </button>
      </div>
    );
  if (report.os === "windows")
    return (
      <div className="flex items-center justify-between gap-3 rounded-control bg-glass shadow-[inset_0_0_0_1px_var(--border)] px-4 py-3">
        <div>
          <p className="text-[0.8125rem] font-medium text-foreground">{t("machine.body.pkgmgr.winget")}</p>
          <p className="text-[0.75rem] text-muted-foreground">{t("machine.body.pkgmgr.wingetHint")}</p>
        </div>
        <Button
          variant="primary"
          size="sm"
          onClick={() => {
            openExternal("https://apps.microsoft.com/detail/9nblggh4nns1");
          }}
        >
          <ExternalLink className="size-3.5" /> {t("machine.body.pkgmgr.get")}
        </Button>
      </div>
    );
  return (
    <p className="text-[0.8125rem] text-muted-foreground">
      {report.pkgManager.name ? t("machine.body.pkgmgr.linuxNamed", { name: report.pkgManager.name }) : t("machine.body.pkgmgr.linux")}
    </p>
  );
}
