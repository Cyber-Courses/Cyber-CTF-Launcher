"use client";

import { useCallback, useState } from "react";
import { cloudAccountsFor, formProviders, hostSupports, isCloudLab, isContainerLab, vmFormTarget } from "@/features/labs/lab-runtime";
import type { PickerStep, Platform } from "@/features/labs/run-on";
import { isLocalVmForm, type LocalVmForm, type RunTarget } from "@/features/labs/run-target";
import type { LabRuntimeInfo } from "@/features/labs/use-labs";
import {
  getDockerEngine,
  getLocalVmForm,
  getPortMode,
  getVmProvider,
  setDockerEngine,
  setLocalVmForm,
  setPortMode,
  setVmProvider,
  type PortMode,
} from "@/lib/settings";
import { type DockerEngine, type LabPlacement, type LabRunOptions, type LocalLab, type Provider, type ServerHost } from "@/lib/tauri";
import { useLabAnswer, useLabRunOptions } from "@/features/labs/use-lab-answer";
import { askStartPlacement } from "@/features/labs/lab-operations";
import { useSavedHosts } from "@/features/servers/use-server-list";

/** A container lab's forms on cloud account `id`, those its run options have there: one VM
 *  (cloud-docker), one VM per machine (cloud-vm) and the cloud's container service
 *  (cloud-container). Picked on the form step after the account, so offered only when there are
 *  two or more; one alone is the account's (its row starts it as the backend's rule decides). */
function cloudForms(options: LabRunOptions | null, hosts: ServerHost[], id: string): RunTarget[] {
  const h = hosts.find((x) => x.id === id);
  const on = (paths: LabRunOptions["cloudVm"]) => !!h && paths.some((p) => p.provider === h.provider);
  if (!options) return [];
  const forms: RunTarget[] = [
    ...(on(options.cloudDocker) ? [{ kind: "host", id } as const] : []),
    ...(on(options.cloudVm) ? [{ kind: "host", id, perMachine: true } as const] : []),
    ...(on(options.cloudContainer) ? [{ kind: "host", id, service: true } as const] : []),
  ];
  return forms.length >= 2 ? forms : [];
}

/**
 * Where and how a lab starts, across the dialog's steps: the place ("Where should it run?"), then —
 * only when there is a choice — the form, its hypervisor, or the container engine and ports. Each
 * extra choice is its own step (full rows, no inline switches); a step with nothing to choose, or a
 * remembered choice, is skipped, and "don't ask again" on the last step remembers the whole path.
 * `folder`: a lab about to be imported, whose answers were read with its folder (`labLocal`), not
 * from the catalogue's spec.
 */
export function useRunTarget(
  lab: { id: string; runtime: LabRuntimeInfo | null },
  readyVms: Provider[],
  dockerEngine: DockerEngine | null = null,
  dockerEnginesRunning: DockerEngine[] = [],
  folder: Pick<LocalLab, "options" | "place"> | null = null,
) {
  const rt = lab.runtime;
  const isCloud = isCloudLab(rt);
  const isDocker = isContainerLab(rt);
  // The container engines that answer here and the one a lab here runs on (see useEngineChoice).
  const { engine, engines, chosenEngine, setPickedEngine } = useEngineChoice(isDocker, dockerEngine, dockerEnginesRunning);
  // "Don't ask again": checked, Start saves the path's choices so next time skips the steps.
  const [remember, setRemember] = useState(false);
  // The player's own pick, kept over what Start points at first (late answers must not reset it).
  const [picked, setRunOn] = useState<RunTarget | null>(null);
  // A container lab here: its host ports (Settings' choice first).
  const [ports, setPorts] = useState<PortMode>(() => getPortMode() ?? "random");
  // Every way the lab starts, and where it starts with nothing picked: the backend's answers.
  const catalogued = useLabRunOptions(lab.id, rt);
  const optionsRead = folder ? { value: folder.options, pending: false, error: null } : catalogued;
  const options = optionsRead.value;
  const startPlace = useLabAnswer(lab.id, rt, askStartPlacement).value;
  const place = folder ? folder.place : startPlace;
  // The VM form a container lab can run here as, and the hypervisors it can run on.
  const vm = useLocalVmChoice(rt, { readyVms, options }, setRunOn);
  const { perMachineVm, perMachineVms, perMachine, pickProvider } = vm;
  const hostOk = useCallback((h: ServerHost) => hostSupports(rt, h, options), [rt, options]);
  const { hosts } = useSavedHosts();
  const cloudAccounts = cloudAccountsFor(rt, hosts, options);
  // A server picked, then removed in its setup window: back to where Start points at first.
  const runOn = picked && (picked.kind !== "host" || hosts.some((h) => h.id === picked.id)) ? picked : initialTarget(rt, hosts, place, options);
  const vmForms = vmFormTargets(isCloud, isDocker, perMachineVm);
  const cloudFormsFor = (id: string) => cloudForms(options, hosts, id);
  const pickedHost = runOn.kind === "host" ? hosts.find((h) => h.id === runOn.id) : undefined;
  // What the form step offers: the cloud account's forms when one is picked, else this machine's.
  const formTargets = runOn.kind === "host" ? cloudFormsFor(runOn.id) : vmForms;
  const hypervisorsFor = (form: RunTarget): Provider[] => (form.kind === "local-vms" ? perMachineVms : []);
  // Every port the lab publishes fixed: no ports step, and none sent or saved.
  const portsFixed = options?.portsFixed ?? false;
  const steps = usePickerSteps({ runOn, setRunOn, setPickedEngine, pickProvider, vmForms, cloudFormsFor, hypervisorsFor, engines, portsFixed });
  // Start, with "don't ask again" checked, saves what the path chose so the steps are skipped next time.
  const commitChoice = () => {
    const asked = portsFixed ? null : ports;
    if (remember) saveLaunchChoice(runOn, { ports: asked, engine, engineCount: engines.length, hypervisorCount: hypervisorsFor(runOn).length });
  };

  return {
    hosts,
    hostOk,
    /** The lab's run options (each place's launch path and badge); null while they load, or when
     *  they couldn't be read. */
    runOptions: options,
    /** The run options as read: still being read, or why they couldn't be. */
    runOptionsRead: optionsRead,
    runOn,
    setRunOn,
    /** The step flow: where the dialog is, what each step picks, Back (see usePickerSteps). */
    steps,
    ports,
    setPorts,
    /** The VM forms This machine's "In a VM" row offers (a VM lab's own VMs, or a container lab's
     *  one VM per machine). */
    vmForms,
    /** The form step's rows: a picked cloud account's forms (one VM / one VM per machine), else
     *  This machine's VM forms. Empty when there is no form to choose. */
    formTargets,
    /** The cloud account the form step's rows belong to (for their logo and badge), when the
     *  form step shows a cloud account's forms rather than this machine's. */
    formAccount: pickedHost,
    /** The hypervisor rows' default (marked, preselected): the Settings choice, else the first ready. */
    defaultHypervisor: hypervisorsFor(runOn).at(0) ?? null,
    /** The container engines: the one a lab here runs on (`current`), every engine that answers
     *  (`all`, the engine step's rows when more than one), what the launch records (`chosen`, null
     *  = the current context), and the row marked and preselected (`preselected`: the current
     *  context, else the first). */
    engines: { current: engine, all: engines, chosen: chosenEngine, preselected: runningOf(dockerEngine, engines) ?? engines.at(0) ?? null },
    /** "Don't ask again" on the last step: checked, Start saves the path (`commit`). */
    dontAskAgain: { checked: remember, set: setRemember, commit: commitChoice },
    /** The per-machine VM form here (null: not this lab, or no ready hypervisor can run it). */
    perMachine,
    /** A cloud lab: the player's accounts it can run on, and the one picked. */
    cloudAccounts,
    pickedAccount: runOn.kind === "host" ? cloudAccounts.find((h) => h.id === runOn.id) : undefined,
    /** With servers saved, a VM here, several container engines not yet settled, or a cloud lab,
     *  Start asks first; otherwise it runs here at once (carrying any saved engine). */
    hasChoice: isCloud || asksWhere({ hosts, vmsHere: perMachineVms, engines }),
    /** The target picked, with the host ports and chosen engine for a container lab here. */
    chosen: (): RunTarget =>
      runOn.kind === "local" && isDocker ? { kind: "local", ports: portsFixed ? undefined : ports, engine: chosenEngine ?? undefined } : runOn,
  };
}

/** Whether a lab of machines has somewhere to choose: servers saved, a container lab's VMs here
 *  (`vmsHere`, the hypervisors ready for them), or several container engines not yet settled. */
export const asksWhere = ({ hosts, vmsHere, engines }: { hosts: ServerHost[]; vmsHere: Provider[]; engines: DockerEngine[] }) =>
  hosts.length > 0 || vmsHere.length > 0 || (engines.length > 1 && getDockerEngine() === null);

/** The hypervisors ready here a container lab can run on, as one VM per machine. */
export const vmsHereOf = (rt: LabRuntimeInfo | null, readyVms: Provider[], options: LabRunOptions | null): Provider[] =>
  isContainerLab(rt) && options ? readyVms.filter((p) => formProviders(options.vms).includes(p)) : [];

/** `e` when it is one of the container engines that answer here, else null. */
function runningOf(e: DockerEngine | null, engines: DockerEngine[]): DockerEngine | null {
  return e && engines.includes(e) ? e : null;
}

/** The saved hypervisor (Settings' choice) when it is one of `hyps`, else null: its step is then
 *  skipped straight to it ("don't ask again"). */
function savedHyp(hyps: Provider[]): Provider | null {
  const p = getVmProvider();
  return p && hyps.includes(p) ? p : null;
}

/** The saved VM form's target when it is still available in `vmForms`, else null: its step is then
 *  skipped straight to it. */
function savedFormTarget(vmForms: RunTarget[]): RunTarget | null {
  return getLocalVmForm() === "vms" ? (vmForms.find(isLocalVmForm) ?? null) : null;
}

/** The container engines that answer here and the one a lab runs on: the engine-step pick, else the
 *  saved choice, else the current context, else the first. `chosenEngine` is what the launch records
 *  (null = follow the current context). Empty for a VM/cloud lab. */
function useEngineChoice(isDocker: boolean, current: DockerEngine | null, running: DockerEngine[]) {
  const engines = isDocker ? running : [];
  const [picked, setPicked] = useState<DockerEngine | null>(null);
  const saved = isDocker ? getDockerEngine() : null;
  const chosenEngine = runningOf(picked, engines) ?? runningOf(saved, engines) ?? null;
  const engine = chosenEngine ?? runningOf(current, engines) ?? engines.at(0) ?? null;
  return { engine, engines, chosenEngine, setPickedEngine: setPicked };
}

/** What the path chose, and how many engines and hypervisors it had to choose from. */
type LaunchChoice = { ports: PortMode | null; engine: DockerEngine | null; engineCount: number; hypervisorCount: number };

/** Saves the path's choices for next time: the engine (when there was one to choose) and the ports
 *  (when they were asked) for the container path; the VM form and its hypervisor (when there was one to choose, as
 *  Settings' choice) for the VM path. Nothing else saves them: browsing the steps changes nothing. */
function saveLaunchChoice(runOn: RunTarget, { ports, engine, engineCount, hypervisorCount }: LaunchChoice) {
  if (runOn.kind === "local") {
    if (ports) setPortMode(ports);
    if (engineCount > 1) setDockerEngine(engine);
  } else if (isLocalVmForm(runOn)) {
    setLocalVmForm("vms");
    if (hypervisorCount > 1) setVmProvider(runOn.provider);
  }
}

/** This machine's VM form for a dual-form container lab: one VM per machine (`perMachine`, on
 *  `perMachineVms`: the hypervisors Isoloom takes the lab's VMs on). `pickProvider` selects the
 *  form and its hypervisor for this launch only (Start saves it with "don't ask again"). It
 *  defaults to the hypervisor chosen in Settings (readyVms lists it first), else the first ready. */
function useLocalVmChoice(
  rt: LabRuntimeInfo | null,
  { readyVms, options }: { readyVms: Provider[]; options: LabRunOptions | null },
  setRunOn: (t: RunTarget) => void,
) {
  // One VM per machine runs the lab's own CPU, on an emulator only when that is another (the
  // backend's run options say which).
  const perMachineVms = vmsHereOf(rt, readyVms, options);
  const [switched, setSwitched] = useState<Provider | null>(null);
  const resolved = (list: Provider[]) => (switched && list.includes(switched) ? switched : list.at(0)) ?? null;
  const perMachineVm = resolved(perMachineVms);
  const perMachine = perMachineVm ? { provider: perMachineVm, providers: perMachineVms } : null;
  const pickProvider = (form: LocalVmForm["kind"], provider: Provider) => {
    setSwitched(provider);
    setRunOn(vmFormTarget(form, provider));
  };
  return { perMachineVm, perMachineVms, perMachine, pickProvider };
}

/** The VM forms This machine's "In a VM" row offers: a VM lab runs its own VMs (`local`); a
 *  dual-form container lab, one VM per machine (`local-vms`); never containers inside a VM. */
function vmFormTargets(isCloud: boolean, isDocker: boolean, perMachineVm: Provider | null): RunTarget[] {
  if (isCloud) return [];
  if (!isDocker) return [{ kind: "local" }];
  return perMachineVm ? [{ kind: "local-vms", provider: perMachineVm }] : [];
}

type StepsDeps = {
  runOn: RunTarget;
  setRunOn: (t: RunTarget) => void;
  setPickedEngine: (e: DockerEngine) => void;
  pickProvider: (form: LocalVmForm["kind"], provider: Provider) => void;
  vmForms: RunTarget[];
  cloudFormsFor: (id: string) => RunTarget[];
  hypervisorsFor: (form: RunTarget) => Provider[];
  engines: DockerEngine[];
  /** Every port the lab publishes is fixed: the ports step has nothing to ask. */
  portsFixed: boolean;
};

/**
 * The dialog's steps. Step 1 picks a place (`pickPlatform`). The container path then asks for the
 * engine (`pickEngine`, only with more than one) and the host ports; the VM path asks for the form
 * (`pickForm`, only with two) and its hypervisor (`pickHypervisor`, only with more than one). A step
 * with nothing to choose, or a remembered choice, is skipped. `isLastStep` marks the step that
 * finishes the path (where "don't ask again" sits); `back` walks one step back.
 */
function usePickerSteps(d: StepsDeps) {
  const [step, setStep] = useState<PickerStep>("platform");
  const { runOn, vmForms, hypervisorsFor, engines } = d;
  const savedEngine = () => runningOf(getDockerEngine(), engines);
  // No ports step: Settings remember them, or every port the lab publishes is fixed.
  const savedPorts = () => d.portsFixed || getPortMode() !== null;
  const hasEngineStep = engines.length > 1 && !savedEngine();
  const hasFormStep = vmForms.length >= 2 && !savedFormTarget(vmForms);
  const curHyps = hypervisorsFor(runOn);
  // Whether this step finishes the path (no further choice): the engine step when the ports are
  // remembered, the form step when the chosen form needs no hypervisor choice, else ports/hypervisor.
  const isLastStep =
    step === "ports" || step === "hypervisor" || (step === "engine" && savedPorts()) || (step === "form" && (curHyps.length <= 1 || !!savedHyp(curHyps)));

  const pickForm = (form: RunTarget) => {
    // A cloud account's form (one VM / one VM per machine) is the last step: set it and let Start
    // finish, no hypervisor to pick.
    if (form.kind === "host") {
      d.setRunOn(form);
      return;
    }
    const formHyps = hypervisorsFor(form);
    const saved = savedHyp(formHyps);
    if (isLocalVmForm(form)) d.pickProvider(form.kind, saved ?? form.provider);
    else d.setRunOn(form);
    // More than one hypervisor (not remembered) → its step; else this form is settled (stay on the
    // form step, Start finishes it, or the platform step when the form step was skipped).
    setStep(formHyps.length > 1 && !saved ? "hypervisor" : hasFormStep ? "form" : "platform");
  };
  const pickPlatform = (p: Platform) => {
    if (p.kind === "host") {
      // A cloud account offering two forms or more opens the form step ("How should it run?") on
      // its first; otherwise the account is settled and Start runs there.
      const forms = d.cloudFormsFor(p.id);
      d.setRunOn(forms.at(0) ?? { kind: "host", id: p.id });
      setStep(forms.length >= 2 ? "form" : "platform");
      return;
    }
    if (p.kind === "containers") {
      d.setRunOn({ kind: "local" });
      setStep(hasEngineStep ? "engine" : savedPorts() ? "platform" : "ports");
      return;
    }
    // "In a VM": two forms (not remembered) open the form step; one goes straight to its form.
    if (hasFormStep) {
      d.setRunOn(vmForms[0]);
      setStep("form");
    } else {
      pickForm(savedFormTarget(vmForms) ?? vmForms.at(0) ?? { kind: "local" });
    }
  };
  const pickEngine = (e: DockerEngine) => {
    d.setPickedEngine(e);
    setStep(savedPorts() ? "engine" : "ports");
  };
  const pickHypervisor = (provider: Provider) => {
    if (isLocalVmForm(runOn)) d.pickProvider(runOn.kind, provider);
  };
  const back = () => {
    if (step === "ports") setStep(hasEngineStep ? "engine" : "platform");
    else if (step === "hypervisor") setStep(hasFormStep ? "form" : "platform");
    else setStep("platform");
  };
  const resetSteps = () => {
    setStep("platform");
  };
  return { step, isLastStep, hypervisors: curHyps, pickPlatform, pickForm, pickHypervisor, pickEngine, back, resetSteps };
}

/** Where Start points at first: a cloud lab's first account it runs on; else where the lab
 *  starts with nothing picked (`place`, the backend's one rule: the saved hypervisor or the first
 *  ready one, else the default server; a container lab here), in the form and on the hypervisor
 *  it says; here until it answers. */
export function initialTarget(rt: LabRuntimeInfo | null, hosts: ServerHost[], place: LabPlacement | null, options: LabRunOptions | null = null): RunTarget {
  if (isCloudLab(rt)) {
    const account = cloudAccountsFor(rt, hosts, options).at(0);
    return account ? { kind: "host", id: account.id } : { kind: "local" };
  }
  if (place?.kind === "server") return hosts.some((h) => h.id === place.host) ? { kind: "host", id: place.host } : { kind: "local" };
  if (place?.kind !== "vms") return { kind: "local" };
  // A container lab on a hypervisor runs as one VM per machine there.
  return isContainerLab(rt) ? vmFormTarget("local-vms", place.provider) : { kind: "local", provider: place.provider };
}

export type RunTargetChoice = ReturnType<typeof useRunTarget>;
