"use client";

import { HardDrive } from "lucide-react";
import { Button } from "@/components/ui/button";
import { Spinner } from "@/components/ui/spinner";
import { LogConsole } from "@/components/ui/log-console";
import { Requirement } from "@/features/machine/setup-steps/parts";
import { PROVIDER_NAMES, installVagrantPlugin } from "@/lib/tauri";
import { Step } from "@/features/servers/host-setup/form";
import { BackNav, ContinueButton } from "@/features/servers/host-setup/step-nav";
import { InstallToolButton } from "@/features/servers/host-setup/install-tool-button";
import type { HostSetup } from "@/features/servers/host-setup/use-host-setup";
import { useT, type T } from "@/lib/i18n";
import { InstallsOffNote } from "@/components/installs-off-note";

/** The install log's title: the tool it installs, once one is (the log's own title before). */
const logTitle = (t: T, tool: string | null) => (tool ? t("servers.setup.tools.install", { name: tool }) : undefined);

/** What the step is for: the cloud's CLI (or none) and Terraform, or the server's tools. */
function description(t: T, s: HostSetup): string {
  const { provider } = s.form.v;
  if (s.traits.cloud) {
    const cloud = PROVIDER_NAMES[s.cloudProvider];
    return s.tools.cloudHasCli ? t("servers.setup.tools.descriptionCli", { cloud }) : t("servers.setup.tools.descriptionToken", { cloud });
  }
  if (provider === "vmware_esxi") return t("servers.setup.tools.descriptionEsxi");
  return t("servers.setup.tools.descriptionServer", { kind: PROVIDER_NAMES[provider] });
}

export function ToolsStep({ s }: { s: HostSetup }) {
  const t = useT();
  const { report, onRefresh, onDone } = s;
  const { v } = s.form;
  const { cloud } = s.traits;
  const { i, next, back } = s.nav;
  const { pluginLog, toolLabel, toolBusy, toolsOk } = s.tools;
  return (
    <Step icon={HardDrive} title={cloud ? t("servers.setup.tools.titleCloud") : t("servers.setup.tools.titleServer")} description={description(t, s)}>
      <div className="surface-panel overflow-hidden rounded-control">
        {!report ? (
          <div className="flex items-center gap-2 px-4 py-3 text-[0.8125rem] text-muted-foreground">
            <Spinner className="size-4" /> {t("servers.setup.tools.checking")}
          </div>
        ) : cloud ? (
          <CloudTools s={s} />
        ) : v.provider === "vmware_esxi" ? (
          <EsxiTools s={s} />
        ) : (
          <TerraformRequirement
            s={s}
            detail={report.terraform.installed ? null : t("servers.setup.tools.terraformServer", { kind: PROVIDER_NAMES[v.provider] })}
          />
        )}
      </div>
      {s.tools.installsOff && !toolsOk && <InstallsOffNote className="mt-2" />}
      {pluginLog && (
        <div className="mt-3">
          <LogConsole lines={pluginLog} running={toolBusy} title={logTitle(t, toolLabel)} />
        </div>
      )}
      {/* First when the provider was chosen before the window opened: Cancel, not Back. */}
      <BackNav onBack={back} onCancel={i === 0 ? onDone : undefined}>
        <span className="flex gap-2">
          {!toolsOk && (
            <Button
              variant="outline"
              onClick={() => {
                onRefresh();
              }}
            >
              {t("servers.setup.nav.recheck")}
            </Button>
          )}
          <ContinueButton onClick={next} disabled={!toolsOk} />
        </span>
      </BackNav>
    </Step>
  );
}

/** A cloud account's tools: its CLI (for the clouds that sign in with one), then Terraform; on
 *  AWS, its Session Manager plugin last, optional (container service labs' shells and checks). */
function CloudTools({ s }: { s: HostSetup }) {
  const t = useT();
  const { cloudProvider } = s;
  const { cloudCli, cloudCliTool, cloudCliOk, terraformOk, execPlugin } = s.tools;
  return (
    <>
      {cloudCli && (
        <Requirement
          ok={cloudCliOk}
          title={t("servers.setup.tools.cliTitle", { cloud: PROVIDER_NAMES[cloudProvider] })}
          detail={cloudCliOk ? (cloudCliTool?.version ?? t("servers.setup.tools.installed")) : t("servers.setup.tools.cliDetail", { cli: cloudCli.program })}
          action={<InstallToolButton s={s} dependency={cloudCli.dependency} name={cloudCli.program} label={`${cloudCli.program} CLI`} />}
        />
      )}
      <TerraformRequirement s={s} detail={terraformOk ? null : t("servers.setup.tools.terraformCloud")} />
      {execPlugin && (
        <Requirement
          ok={execPlugin.installed}
          title={t("servers.setup.tools.sessionManagerTitle")}
          detail={execPlugin.installed ? (execPlugin.version ?? t("servers.setup.tools.installed")) : t("servers.setup.tools.sessionManagerDetail")}
          action={
            <InstallToolButton s={s} dependency="session-manager-plugin" name="session-manager-plugin" label={t("servers.setup.tools.sessionManagerTitle")} />
          }
        />
      )}
    </>
  );
}

/** An ESXi host's tools: Vagrant and its ESXi plugin, both installed here (VMware's OVF Tool,
 *  which isn't, has the next step). */
function EsxiTools({ s }: { s: HostSetup }) {
  const t = useT();
  const { report } = s;
  const { canInstallTools, installTool, vagrantOk, esxiPluginOk, esxiPlugin } = s.tools;
  const plugin = esxiPlugin ?? "";
  return (
    <>
      <Requirement
        ok={vagrantOk}
        title="Vagrant"
        detail={vagrantOk ? (report?.vagrant.version ?? t("servers.setup.tools.installed")) : t("servers.setup.tools.vagrant")}
        action={<InstallToolButton s={s} dependency="vagrant" name="Vagrant" />}
      />
      <Requirement
        ok={esxiPluginOk}
        title={t("servers.setup.tools.esxiPlugin")}
        detail={vagrantOk || esxiPluginOk ? plugin : t("servers.setup.tools.esxiPluginPending", { plugin })}
        action={
          <Button
            variant="outline"
            size="xs"
            disabled={!canInstallTools || !vagrantOk || !plugin}
            onClick={() => {
              installTool(plugin, (log) => installVagrantPlugin(plugin, log));
            }}
          >
            {t("servers.setup.tools.installPlugin")}
          </Button>
        }
      />
    </>
  );
}

/** Terraform, with its version once installed; `detail` says why it's needed while it isn't. */
function TerraformRequirement({ s, detail }: { s: HostSetup; detail: string | null }) {
  const t = useT();
  const { report } = s;
  const { terraformOk } = s.tools;
  return (
    <Requirement
      ok={terraformOk}
      title="Terraform"
      detail={detail === null ? (report?.terraform.version ?? t("servers.setup.tools.installed")) : detail}
      action={<InstallToolButton s={s} dependency="terraform" name="Terraform" />}
    />
  );
}
