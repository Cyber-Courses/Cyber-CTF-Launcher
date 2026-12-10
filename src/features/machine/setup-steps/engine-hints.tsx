"use client";

import { type SystemReport } from "@/lib/tauri";
import { type Engine } from "@/features/machine/setup-steps/engines";
import { CmdRow } from "@/features/machine/setup-steps/parts";
import { useT } from "@/lib/i18n";

// The notes under the engine's setup while Docker isn't ready. `busy`: the engine is starting,
// and the reboot note waits for the start to end. `tried`: a start of this engine has ended, and
// Docker still isn't ready: only then the Linux group notes, not before the player pressed Start.

/** While Docker isn't ready: Docker Desktop's licence before it is installed, finish the
 *  installer, reboot on Windows, the Linux post-install steps (Docker Engine's service and group,
 *  Docker Desktop's access to KVM). */
export function EngineHints({
  report,
  choice,
  installerOpened,
  busy,
  tried,
}: {
  report: SystemReport;
  choice: Engine;
  installerOpened: boolean;
  busy: boolean;
  tried: boolean;
}) {
  const t = useT();
  const isWin = report.os === "windows";
  const isMac = report.os === "macos";
  const linuxGroups = !isMac && !isWin && tried && !busy;
  return (
    <>
      {choice.id === "docker-desktop" && !report.docker.installed && (
        <p className="text-[0.75rem] text-muted-foreground">{t("machine.engine.dockerDesktopLicence")}</p>
      )}
      {installerOpened && (
        <p className="text-[0.75rem] text-muted-foreground">
          {choice.id === "docker-desktop"
            ? `${t("machine.engine.finishDockerDesktop")} ${t("machine.asks.dockerSignIn")}`
            : t("machine.engine.finishOther", { engine: choice.name })}
        </p>
      )}
      {isWin && !busy && <p className="text-[0.75rem] text-muted-foreground">{t("machine.engine.windowsReboot")}</p>}
      {linuxGroups && choice.id === "docker-engine" && (
        <div className="space-y-2 rounded-control bg-glass shadow-[inset_0_0_0_1px_var(--border)] p-3 text-left text-[0.75rem] text-muted-foreground">
          <p>{t("machine.engine.linuxPostInstall")}</p>
          <CmdRow cmd="sudo usermod -aG docker $USER" />
          <CmdRow cmd="sudo systemctl enable --now docker" />
          <p>{t("machine.engine.linuxRelog")}</p>
        </div>
      )}
      {linuxGroups && choice.id === "docker-desktop" && (
        <div className="space-y-2 rounded-control bg-glass shadow-[inset_0_0_0_1px_var(--border)] p-3 text-left text-[0.75rem] text-muted-foreground">
          <p>{t("machine.engine.linuxDesktopKvm")}</p>
          <CmdRow cmd="sudo usermod -aG kvm $USER" />
          <p>{t("machine.engine.linuxRelog")}</p>
        </div>
      )}
    </>
  );
}
