"use client";

import { Fragment } from "react";
import { ExternalLink } from "lucide-react";
import { Button } from "@/components/ui/button";
import { CopyValue } from "@/components/ui/copy-value";
import { Select } from "@/components/ui/input";
import { KeyValue, Panel, PanelHeader } from "@/components/ui/panel";
import { AutoStop } from "@/features/labs/lab-timers";
import { RerunSetupLabel } from "@/features/labs/lab-detail/deployment-panel";
import { bindHost, publishedBinds } from "@/features/labs/lab-detail/lab-state";
import { PasswordValue } from "@/features/labs/password-value";
import { placeText, type Place } from "@/features/labs/place";
import type { LabLogin, LabStatus } from "@/lib/tauri";
import { openExternal } from "@/lib/failure";
import { useT } from "@/lib/i18n";

/** A running lab's details: where it runs, its address or published ports with the sign-in each
 *  service ships with, and (VM labs) the setup to run again. */
export function DetailsPanel({
  status,
  place,
  meta,
  cost = null,
  provision,
}: {
  status: LabStatus | undefined;
  /** Where it runs (the engine, hypervisor, server or cloud), as the header says it. */
  place: Place | null;
  meta: string;
  /** A cloud lab's estimated cost, when it gives one. */
  cost?: string | null;
  /** VM labs whose setup can run again in place. */
  provision: SetupProps | null;
}) {
  const t = useT();
  const url = status?.url;
  const binds = publishedBinds(status?.machines ?? []);
  const here = place ? placeText(t, place) : t("labs.detail.thisMachine");
  return (
    <Panel>
      <PanelHeader title={t("labs.detail.details")} meta={meta} />
      <div>
        <KeyValue k={t("labs.detail.runsOn")}>
          {/* Wraps between its parts only: "this machine · Docker Desktop" broke inside the name. */}
          <span>
            {here.split(" · ").map((part, i) => (
              <Fragment key={part}>
                {i > 0 && " · "}
                <span className="whitespace-nowrap">{part}</span>
              </Fragment>
            ))}
          </span>
        </KeyValue>
        {status?.expiresAt && (
          <KeyValue k={t("labs.detail.autoStop")}>
            <AutoStop at={status.expiresAt} />
          </KeyValue>
        )}
        {cost && <KeyValue k={t("labs.detail.estimatedCost")}>{cost}</KeyValue>}
        {!binds.length && url && (
          <KeyValue k={t("labs.detail.address")}>
            {/* Shown without the scheme and the trailing slash, never broken: Open goes under it
                when the card is too narrow for both. The full URL is what is copied. */}
            <span className="inline-flex flex-wrap items-center justify-end gap-1.5">
              <CopyValue text={url} label={url.replace(/^https?:\/\//, "").replace(/\/$/, "")} className="[&>span]:break-normal [&>span]:whitespace-nowrap" />
              <OpenInBrowser url={url} what={url} />
            </span>
          </KeyValue>
        )}
      </div>
      {binds.length > 0 && <PortBinds binds={binds} url={url} />}
      {provision && <SetupSection {...provision} machines={(status?.machines ?? []).filter((m) => !m.infra).map((m) => m.name)} />}
    </Panel>
  );
}

/** The binds spelled out: which service inside the lab answers on which address (host and port,
 *  where it said ":8080" alone under a header naming the place), that address one click away, and
 *  the sign-in its service ships with. */
function PortBinds({ binds, url }: { binds: ReturnType<typeof publishedBinds>; url: string | null | undefined }) {
  const t = useT();
  return (
    <div className="border-t border-border px-4 py-3">
      <div className="mb-2 flex justify-between gap-3">
        <span className="section-label">{t("labs.detail.insideLab")}</span>
        <span className="section-label">{t("labs.detail.address")}</span>
      </div>
      <div className="space-y-1.5">
        {binds.map((b) => (
          <div key={`${b.machine}:${String(b.target)}`} className="space-y-1">
            <div className="flex items-center justify-between gap-3">
              <span className="min-w-0 truncate font-mono text-[0.75rem] text-muted-foreground">
                {b.machine} :{b.target}
              </span>
              <span className="inline-flex shrink-0 items-center gap-1.5">
                <CopyValue text={`http://${bindHost(url)}:${String(b.published)}`} label={`${bindHost(url)}:${String(b.published)}`} />
                {b.web && <OpenInBrowser url={`http://${bindHost(url)}:${String(b.published)}`} what={`${b.machine} :${String(b.target)}`} />}
              </span>
            </div>
            {b.login && <ServiceLogin login={b.login} />}
          </div>
        ))}
      </div>
    </div>
  );
}

/** Opens a web service's local address in the player's browser. */
function OpenInBrowser({ url, what }: { url: string; what: string }) {
  const t = useT();
  const label = t("labs.detail.openService", { what });
  return (
    <Button
      variant="outline"
      size="xs"
      title={label}
      aria-label={label}
      onClick={() => {
        openExternal(url);
      }}
    >
      <ExternalLink className="size-3" aria-hidden="true" /> {t("labs.row.openButton")}
    </Button>
  );
}

/** The account a service ships with, under its port: the user and the password (masked until
 *  Show), each one click from the clipboard, as the attack box's credentials are. */
function ServiceLogin({ login }: { login: LabLogin }) {
  const t = useT();
  return (
    <div className="flex items-center justify-between gap-3">
      <span className="text-[0.75rem] text-muted-foreground">{t("labs.detail.signIn")}</span>
      <span className="inline-flex flex-wrap items-center justify-end gap-1.5">
        <CopyValue text={login.user} />
        <PasswordValue password={login.password} />
      </span>
    </div>
  );
}

type SetupProps = {
  /** Which machine to provision again ("" = all). */
  target: string;
  onTarget: (machine: string) => void;
  busy: boolean;
  running: boolean;
  onRun: () => void;
};

/** Runs a VM lab's setup (its provisioners) again, on one machine or all, in place. */
function SetupSection({ target, onTarget, busy, running, onRun, machines }: SetupProps & { machines: string[] }) {
  const t = useT();
  return (
    <div className="space-y-2.5 border-t border-border p-4">
      <p className="section-label">{t("labs.detail.setup")}</p>
      <p className="text-[0.75rem] leading-relaxed text-muted-foreground">{t("labs.detail.setupDescription")}</p>
      <Select
        fieldSize="sm"
        aria-label={t("labs.detail.provisionTarget")}
        value={target}
        onChange={(e) => {
          onTarget(e.target.value);
        }}
        disabled={busy}
      >
        <option value="">{t("labs.detail.allMachines")}</option>
        {machines.map((name) => (
          <option key={name} value={name}>
            {name}
          </option>
        ))}
      </Select>
      <Button variant="outline" size="sm" className="w-full" onClick={onRun} disabled={busy} title={t("labs.detail.rerunHint")}>
        <RerunSetupLabel running={running} />
      </Button>
    </div>
  );
}
