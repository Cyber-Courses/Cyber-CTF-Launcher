"use client";

/**
 * The machine-setup steps, shared by the "Set up this machine" window and the first-run
 * onboarding. Each flow owns its own frame (header style, progress, nav buttons); the step
 * list, titles, bodies and install/test state all live here, so a change shows up in both.
 */

import { InstallsOffNote } from "@/components/installs-off-note";
import { PendingInstallConsent } from "@/features/machine/install-asks";
import { SelfTest, type SelfTestResult } from "@/features/machine/self-test";
import { getLastTest } from "@/lib/settings";
import { type SystemReport } from "@/lib/tauri";
import { AttackStep } from "@/features/machine/setup-steps/attack-step";
import { EngineSetupStep, EngineStep } from "@/features/machine/setup-steps/engine-step";
import { Outcome, Skipped } from "@/features/machine/setup-steps/parts";
import { PackageManagerStep } from "@/features/machine/setup-steps/pkgmgr-step";
import { MachineStep, PATHS, type SetupPath, chosenHypervisor, hasHypervisor, isDockerReady } from "@/features/machine/setup-steps/steps";
import { useVmProvider } from "@/lib/use-vm-provider";
import { MachineSetupState } from "@/features/machine/setup-steps/use-machine-setup";
import { VmStep } from "@/features/machine/setup-steps/vm-steps";
import { HypervStep } from "@/features/machine/setup-steps/hyperv-step";
import { VagrantStep } from "@/features/machine/setup-steps/vagrant-step";
import { WslStep } from "@/features/machine/setup-steps/wsl-step";
import { useT } from "@/lib/i18n";
import { ChoiceAction } from "@/components/ui/choice-card";
import { getActions } from "@/features/machine/setup-steps/plan";
import { RestartForGroup } from "@/features/machine/setup-steps/restart-for-group";
import { unavailableText } from "@/features/machine/unavailable";

/** The body of one setup step (no header, no nav: the flow draws those). */
export function MachineStepBody({ step, report, setup }: { step: MachineStep; report: SystemReport; setup: MachineSetupState }) {
  const body = (
    <>
      <StepContent step={step} report={report} setup={setup} />
      <PendingInstallConsent installs={setup.installs} />
    </>
  );
  if (!setup.installs.installsOff || !INSTALLING_STEPS.has(step)) return body;
  return (
    <>
      <InstallsOffNote className="mb-3" />
      {body}
    </>
  );
}

/** The steps that install a tool: under `DisableToolInstalls` they say why their buttons are off. */
const INSTALLING_STEPS: ReadonlySet<MachineStep> = new Set<MachineStep>(["virtualization", "engine", "vm", "hyperv", "vagrant"]);

/** One step's own content. */
function StepContent({ step, report, setup }: { step: MachineStep; report: SystemReport; setup: MachineSetupState }) {
  switch (step) {
    case "pkgmgr":
      return <PackageManagerStep report={report} />;
    case "virtualization":
      return <WslStep report={report} setup={setup} />;
    case "docker":
      return <EngineStep report={report} setup={setup} />;
    case "engine":
      return <EngineSetupStep report={report} setup={setup} />;
    case "attack":
      return <AttackStep report={report} />;
    case "vm":
      return <VmStep report={report} setup={setup} />;
    case "hyperv":
      return <HypervStep report={report} setup={setup} />;
    case "vagrant":
      return <VagrantStep report={report} setup={setup} />;
    case "docker-test":
      return <DockerTestStep report={report} setup={setup} />;
    case "vm-test":
      return <VmTestStep report={report} setup={setup} />;
  }
}

/** The container self-test, once an engine runs. */
function DockerTestStep({ report, setup }: { report: SystemReport; setup: MachineSetupState }) {
  const t = useT();
  if (!isDockerReady(report)) return <Skipped title={t("machine.body.nothingToTest")} reason={t("machine.body.noEngine")} />;
  return (
    <SelfTest
      flat
      kind="docker"
      title={t("machine.selfTest.containerTitle")}
      description={t("machine.body.dockerTestDescription")}
      auto={setup.dockerTest === "idle"}
      onResult={setup.setDockerTest}
    />
  );
}

/** The VM self-test, once a hypervisor is installed: on the one this flow set up (a row's Fix:
 *  that row's), so a pass says that one runs labs, not the default. */
function VmTestStep({ report, setup }: { report: SystemReport; setup: MachineSetupState }) {
  const t = useT();
  const preferred = useVmProvider();
  if (!hasHypervisor(report)) return <Skipped title={t("machine.body.nothingToTest")} reason={t("machine.body.noHypervisor")} />;
  const choice = chosenHypervisor(report, setup);
  const provider = choice?.provider ?? null;
  // Its group joined since the session started (libvirt): the test waits for the restart that
  // applies it, rather than booting a VM that can't start yet.
  if (choice?.reason && report.os === "linux" && provider && getActions(report, provider).at(0)?.kind === "relogin")
    return (
      <ChoiceAction>
        <RestartForGroup setup={setup} message={unavailableText(choice.reason, t)} />
      </ChoiceAction>
    );
  return (
    <SelfTest
      flat
      kind="vm"
      title={t("machine.selfTest.vmTitle")}
      description={t("machine.body.vmTestDescription")}
      target={{ provider, primary: preferred === null || provider === preferred }}
      // Once per setup: coming back to a passed step shows its run, it doesn't boot another VM.
      auto={setup.vmTest === "idle"}
      onResult={setup.setVmTest}
    />
  );
}

/** A test's result: this flow's run, else the last one saved (a path opened past its test,
 *  done already, still reads as tested). */
const testResult = (run: SelfTestResult, kind: "docker" | "vm") => (run === "idle" ? (getLastTest(kind)?.result ?? "idle") : run);

/** End-of-setup summary: what this machine can run, from the test results. One row per path in
 *  `paths` (the window shows the path just walked; the onboarding, both). */
export function SetupOutcome({ report, setup, paths = PATHS }: { report: SystemReport | null; setup: MachineSetupState; paths?: SetupPath[] }) {
  const t = useT();
  const dockerTest = testResult(setup.dockerTest, "docker");
  const vmTest = testResult(setup.vmTest, "vm");
  const has = (p: SetupPath) => paths.includes(p);
  return (
    <div className="overflow-hidden rounded-control bg-glass shadow-[inset_0_0_0_1px_var(--border)]">
      {has("docker") && (
        <Outcome
          title={t("machine.body.outcome.containerLabs")}
          ok={dockerTest === "ok"}
          detail={
            dockerTest === "ok"
              ? t("machine.body.outcome.ready")
              : dockerTest === "fail"
                ? t("machine.body.outcome.failed")
                : isDockerReady(report)
                  ? t("machine.body.outcome.engineRunning")
                  : t("machine.body.outcome.setUpEngine")
          }
        />
      )}
      {has("vm") && (
        <Outcome
          title={t("machine.body.outcome.vmLabs")}
          ok={vmTest === "ok"}
          detail={
            vmTest === "ok"
              ? t("machine.body.outcome.ready")
              : vmTest === "fail"
                ? t("machine.body.outcome.failed")
                : hasHypervisor(report)
                  ? t("machine.body.outcome.notTested")
                  : t("machine.body.outcome.installHypervisor")
          }
        />
      )}
    </div>
  );
}

// The setup flow's public surface (machine setup window, onboarding, Machine and Servers pages).
export {
  canContinue,
  machineSteps,
  nextLabel,
  nextVariant,
  pathOf,
  pathSteps,
  stepMeta,
  type MachineStep,
  type SetupPath,
} from "@/features/machine/setup-steps/steps";
export { firstPending, type LastTests } from "@/features/machine/setup-steps/step-status";
export { PathChooser } from "@/features/machine/setup-steps/path-step";
export { useMachineSetup, type MachineSetupState } from "@/features/machine/setup-steps/use-machine-setup";
export { EngineMark } from "@/features/machine/engine-logo";
export { engineName } from "@/features/machine/setup-steps/engines";
