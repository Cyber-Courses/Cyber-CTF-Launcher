import { useEffect, useRef, useState } from "react";
import { type SelfTestResult } from "@/features/machine/self-test";
import { getVmProvider, setVmProvider } from "@/lib/settings";
import type { Provider } from "@/lib/tauri";
import {
  installDependency,
  installVagrantPlugin,
  machineReboot,
  machineRestart,
  machineSelftestPrefetch,
  shareVirtualization,
  type Dependency,
  type DockerEngine,
  type InstallProgress,
  type Interaction,
  type SystemReport,
  type WindowsFeature,
} from "@/lib/tauri";
import { hasHypervisor, isDockerReady } from "@/features/machine/setup-steps/steps";
import { useRunLog } from "@/lib/use-run-log";
import { ignore, tell } from "@/lib/failure";
import { describeError } from "@/lib/errors";
import { translate } from "@/lib/i18n";
import { useToolInstallsOff } from "@/lib/use-managed";
import { asksOf, type PendingInstall } from "@/features/machine/install-asks";
import { useReopenAtSignIn } from "@/features/machine/setup-steps/use-reopen-at-sign-in";

/** Starts each self-test's download in the background as soon as the machine can run it, while
 *  `on` (the guided setup's tests, on the current engine and the chosen hypervisor: "Add a
 *  provider" tests the one it adds, and fetches for it itself). */
function usePrefetch(report: SystemReport | null, on: boolean) {
  const prefetched = useRef({ docker: false, vm: false });
  const dockerReady = on && isDockerReady(report);
  const vmReady = on && hasHypervisor(report) && !!report?.vagrant.installed;
  useEffect(() => {
    if (dockerReady && !prefetched.current.docker) {
      prefetched.current.docker = true;
      machineSelftestPrefetch("docker", null).catch(ignore("a head start only; the self-test pulls the image when it runs"));
    }
    if (vmReady && !prefetched.current.vm) {
      prefetched.current.vm = true;
      machineSelftestPrefetch("vm", getVmProvider()).catch(ignore("a head start only; the self-test pulls the box when it runs"));
    }
  }, [dockerReady, vmReady]);
}

/** An install waiting for the player to have read what it asks of them. */
type Asked = PendingInstall & { start: () => void };

/** What a flow's installs ask of the player: the install waiting for their consent (`pending`),
 *  and what the step running now asks (`asking`), which an install's progress sets (`progress`). */
function useAsking() {
  const [pending, setPending] = useState<Asked | null>(null);
  const [asking, setAsking] = useState<Interaction[] | null>(null);
  /** `onLog` as the sink of an install's progress: its lines into the log, what a step asks into
   *  the live hint. */
  const progress =
    (onLog: (line: string) => void) =>
    (p: InstallProgress): void => {
      if (p.kind === "line") onLog(p.line);
      else setAsking(p.interactions);
    };
  /** Drops the install waiting for the player: nothing runs. */
  const cancelPending = () => {
    setPending(null);
  };
  return { pending, setPending, cancelPending, asking, setAsking, progress };
}

/** Where one install is (`useInstalls().phase`). */
export type InstallPhase = "installing" | "checking" | "finished" | null;

/** Which install runs, which one's machine check runs after it, and which finished in this flow
 *  (until run again): a row the check still misses once its install finished offers to check
 *  again rather than to install again. */
function usePhases(onRefresh: () => unknown) {
  const [installing, setInstalling] = useState<string | null>(null);
  const [checking, setChecking] = useState<string | null>(null);
  const [finished, setFinished] = useState<Partial<Record<string, true>>>({});
  // Why each install that failed in this flow failed, by its id, until it is run again: its row
  // says so instead of reading as still to do (or, worse, as done).
  const [failures, setFailures] = useState<Partial<Record<string, string>>>({});
  /** Checks the machine again for install `id`, `checking` set until the check has answered. */
  async function check(id: string) {
    setChecking(id);
    try {
      await onRefresh();
    } finally {
      setChecking(null);
    }
  }
  return {
    installing,
    idle: installing === null && checking === null,
    started: (id: string) => {
      setInstalling(id);
      setFinished((f) => ({ ...f, [id]: undefined }));
      setFailures((f) => ({ ...f, [id]: undefined }));
    },
    succeeded: (id: string) => {
      setFinished((f) => ({ ...f, [id]: true }));
    },
    failed: (id: string, why: string) => {
      setFailures((f) => ({ ...f, [id]: why }));
    },
    /** Why install `id` failed in this flow, if it did (and wasn't run again since). */
    failure: (id: string): string | null => failures[id] ?? null,
    /** The install ended: the machine check after it runs. */
    ended: async (id: string) => {
      setInstalling(null);
      await check(id);
    },
    phase: (id: string): InstallPhase => (installing === id ? "installing" : checking === id ? "checking" : finished[id] ? "finished" : null),
    checkAgain: (id: string) => {
      void check(id);
    },
  };
}

/** The installs the steps run (a tool, a Vagrant plugin), one at a time, with their log, each
 *  followed by a new machine check. One that asks something of the player (a password prompt, the
 *  agreement a vendor's app will show them, a restart: the report's setup options say what) tells
 *  them first and waits for Install (`pending`), and what the step running asks shows while it
 *  runs (`asking`). Nothing accepts an agreement for them. */
function useInstalls(report: SystemReport | null, onRefresh: () => unknown) {
  // `installing`, `phase`, `checkAgain`, `failure`: what each install is at (`usePhases`).
  const { idle, started, succeeded, failed, ended, ...phases } = usePhases(onRefresh);
  const [installerOpened, setInstallerOpened] = useState(false);
  // "Turn on WSL 2" finished here: Windows needs a restart, whatever the last check said.
  const [wslTurnedOn, setWslTurnedOn] = useState(false);
  const { lines, run: runLog } = useRunLog();
  // What the log is about (an install id or a plugin): each step shows only its own.
  const [logsFor, setLogsFor] = useState<string | null>(null);
  // `pending` (the install waiting for the player), `cancelPending`, `asking` (what the step running asks).
  const { setPending, setAsking, progress, ...consent } = useAsking();

  /** Runs install `id`, its log starting at `first`; a failure ends the log with "✗ <why>" and
   *  is kept as the install's failure. */
  async function run(id: string, first: string, task: (onLog: (line: string) => void) => Promise<void>) {
    started(id);
    setLogsFor(id);
    setAsking(null);
    await runLog(first, async (onLog) => {
      try {
        await task(onLog);
        succeeded(id);
      } catch (e) {
        failed(id, describeError(e));
        throw e;
      }
    });
    setAsking(null);
    await ended(id);
  }

  const installsOff = useToolInstallsOff();
  /** Installs `dep` under `id` (`name`: what the player calls it): at once when it asks nothing
   *  of them, else once they have read what it asks and pressed Install. */
  const install = (id: string, dep: Dependency, first: string, name: string) => {
    if (installsOff) return;
    const start = () => {
      setPending(null);
      void run(id, first, async (onLog) => {
        await installDependency(dep, progress(onLog));
        if (dep === "docker") setInstallerOpened(true);
        if (dep === "wsl") setWslTurnedOn(true);
      });
    };
    const asks = asksOf(report, dep);
    if (asks.length === 0) start();
    else setPending({ name, asks, start });
  };
  /** Adds the Vagrant plugin a hypervisor needs (e.g. vagrant-vmware-desktop). */
  const installPlugin = (plugin: string) => {
    if (installsOff) return;
    void run(plugin, translate("machine.vm.pluginLog", { plugin }), (onLog) => installVagrantPlugin(plugin, onLog));
  };
  /** Lets VirtualBox share the CPU's virtualization with KVM, under `id` (its hypervisor). */
  const share = (id: string) => {
    if (installsOff) return;
    void run(id, translate("machine.vm.shareLog"), (onLog) => shareVirtualization(progress(onLog)));
  };
  /** No install runs, nor the check after one, and the policy allows one. */
  const canInstall = idle && !installsOff;
  return { ...phases, installsOff, canInstall, installerOpened, wslTurnedOn, logs: lines ?? [], logsFor, install, installPlugin, share, ...consent };
}

/** Windows counts down to the restart that finishes WSL 2 (or Hyper-V): kept with the flow, not
 *  the step, so a remounted step (the onboarding draws each step afresh) can't ask for it a second
 *  time. */
function useRestart() {
  const [restarting, setRestarting] = useState(false);
  /** Restarts Windows to finish turning `feature` on; `reason` is the note Windows shows. */
  const restart = (reason: string, feature: WindowsFeature) => {
    if (restarting) return;
    setRestarting(true);
    machineRestart(reason, feature).catch((e: unknown) => {
      setRestarting(false);
      tell(translate("machine.body.wsl.restartFailed"))(e);
    });
  };
  /** Restarts Linux now, for a group joined since the session started (kvm). */
  const reboot = () => {
    if (restarting) return;
    setRestarting(true);
    machineReboot().catch((e: unknown) => {
      setRestarting(false);
      tell(translate("machine.engine.reboot.failed"))(e);
    });
  };
  return { restarting, restart, reboot };
}

/** Install and test state for the setup steps. One per flow, passed to every step body. */
export function useMachineSetup(report: SystemReport | null, onRefresh: () => unknown, { prefetch = true }: { prefetch?: boolean } = {}) {
  usePrefetch(report, prefetch);
  useReopenAtSignIn(report);
  const installs = useInstalls(report, onRefresh);
  const restart = useRestart();
  const [dockerTest, setDockerTest] = useState<SelfTestResult>("idle");
  const [vmTest, setVmTest] = useState<SelfTestResult>("idle");
  // The option the player picked on the engine / hypervisor steps (null = not picked yet).
  const [engine, setEngine] = useState<DockerEngine | null>(null);
  const [hypervisor, pickHypervisor] = useState<string | null>(null);
  // The hypervisor picked here is the one labs run on from now on (the header and the lab page
  // follow), not only the one this flow sets up.
  const setHypervisor = (p: Provider | null) => {
    pickHypervisor(p);
    setVmProvider(p);
  };
  return {
    /** The installs the steps run, their log and their failures (`useInstalls`). */
    installs,
    /** The Windows restart that finishes WSL 2 or Hyper-V, and the Linux one a new group waits for (`useRestart`). */
    restarts: restart,
    dockerTest,
    setDockerTest,
    vmTest,
    setVmTest,
    onRefresh,
    engine,
    setEngine,
    hypervisor,
    setHypervisor,
    /** Picks the hypervisor this flow sets up, without making it the one labs run on (a row's Fix). */
    pickHypervisor,
    /** Something is running: the flow should not move to another step. */
    busy: installs.installing !== null || dockerTest === "running" || vmTest === "running",
  };
}
export type MachineSetupState = ReturnType<typeof useMachineSetup>;
/** The installs a setup flow runs (`MachineSetupState["installs"]`). */
export type SetupInstalls = MachineSetupState["installs"];
