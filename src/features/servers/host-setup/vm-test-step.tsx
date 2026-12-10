"use client";

import { useState } from "react";
import { FlaskConical, Play } from "lucide-react";
import { Button } from "@/components/ui/button";
import { Step } from "@/features/servers/host-setup/form";
import { BackNav } from "@/features/servers/host-setup/step-nav";
import type { HostSetup } from "@/features/servers/host-setup/use-host-setup";
import { ServerSelfTest } from "@/features/servers/server-self-test";
import { useT } from "@/lib/i18n";

/** A server setup's last step: a real throwaway lab on the saved server (Proxmox or ESXi), run
 *  the way a lab is, then removed; it starts on arrival, and again, as a new run, on Run again.
 *  Done once it ended; while it runs, Close leaves it running. */
export function VmTestStep({ s }: { s: HostSetup }) {
  const t = useT();
  const { onDone } = s;
  const { saved } = s.save;
  const { back } = s.nav;
  const [round, setRound] = useState(0);
  const [running, setRunning] = useState(true);
  return (
    <Step icon={FlaskConical} title={t("servers.setup.vmTest.title")} description={t("servers.setup.vmTest.description")}>
      {saved && (
        <ServerSelfTest
          key={round}
          id={saved.id}
          provider={saved.provider}
          onDone={() => {
            setRunning(false);
          }}
        />
      )}
      <BackNav onBack={back}>
        <span className="flex gap-2">
          <Button
            variant="outline"
            disabled={running || !saved}
            onClick={() => {
              setRunning(true);
              setRound((n) => n + 1);
            }}
          >
            {t("servers.setup.vmTest.again")}
          </Button>
          {/* Leaving doesn't stop the test on the server (opening it again shows it), but it
              isn't done until it ends. */}
          {running ? (
            <Button variant="outline" onClick={onDone}>
              {t("servers.setup.vmTest.closeRunning")}
            </Button>
          ) : (
            <Button onClick={onDone}>
              <Play className="size-4" /> {t("servers.setup.nav.done")}
            </Button>
          )}
        </span>
      </BackNav>
    </Step>
  );
}
