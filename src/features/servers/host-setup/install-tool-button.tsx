"use client";

import { ExternalLink } from "lucide-react";
import { Button } from "@/components/ui/button";
import { installDependency, type Dependency } from "@/lib/tauri";
import { OWN_INSTALL_URLS } from "@/lib/tauri/generated/SetupTables";
import { progressAsLog } from "@/features/machine/install-asks";
import type { HostSetup } from "@/features/servers/host-setup/use-host-setup";
import { openExternal } from "@/lib/failure";
import { useT } from "@/lib/i18n";

/** A server tool's Install, or, where the setup doesn't install it here (the core's
 *  `ownInstalls`: no build for this CPU, apt only on a dnf distribution, no package manager), its
 *  own install page instead of an install that would be refused. */
export function InstallToolButton({ s, dependency, name, label }: { s: HostSetup; dependency: Dependency; name: string; label?: string }) {
  const t = useT();
  const { canInstallTools, installTool } = s.tools;
  const ownUrl = OWN_INSTALL_URLS[dependency];
  if (s.report?.setup.ownInstalls.includes(dependency) && ownUrl) {
    return (
      <Button
        variant="outline"
        size="xs"
        onClick={() => {
          openExternal(ownUrl);
        }}
      >
        <ExternalLink className="size-3.5" /> {t("machine.engine.get", { name })}
      </Button>
    );
  }
  return (
    <Button
      variant="outline"
      size="xs"
      disabled={!canInstallTools}
      onClick={() => {
        installTool(label ?? name, (log) => installDependency(dependency, progressAsLog(log)));
      }}
    >
      {t("servers.setup.tools.install", { name })}
    </Button>
  );
}
