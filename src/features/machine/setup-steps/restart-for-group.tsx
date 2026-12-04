"use client";

import { RotateCcw } from "lucide-react";
import { Button } from "@/components/ui/button";
import { StatusDot } from "@/components/ui/status-pill";
import { MachineSetupState } from "@/features/machine/setup-steps/use-machine-setup";
import { confirmDestructive } from "@/lib/confirm";
import { useT } from "@/lib/i18n";

/** A group the account joined since its session started (Linux: kvm for Docker Desktop, libvirt)
 *  applies only to a new session, and a session that lingers outlives signing out: `message` says
 *  which, and the button restarts the computer (asked first: open apps close). */
export function RestartForGroup({ setup, message }: { setup: MachineSetupState; message: string }) {
  const t = useT();
  const { restarting, reboot } = setup.restarts;
  return (
    <div role="status" className="flex min-w-0 flex-1 items-center gap-3 text-[0.8125rem] text-foreground">
      <StatusDot tone="warn" />
      <span className="min-w-0 flex-1">{restarting ? t("machine.engine.reboot.restarting") : message}</span>
      <Button
        variant="primary"
        size="sm"
        className="shrink-0"
        disabled={setup.busy || restarting}
        onClick={() => {
          void confirmDestructive({
            title: t("machine.engine.reboot.confirmTitle"),
            message: t("machine.engine.reboot.confirmBody"),
            confirm: t("machine.engine.reboot.now"),
          }).then((yes) => {
            if (yes) reboot();
          });
        }}
      >
        <RotateCcw className="size-3.5" /> {t("machine.engine.reboot.now")}
      </Button>
    </div>
  );
}
