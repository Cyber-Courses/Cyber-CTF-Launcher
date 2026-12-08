import { useCallback, useEffect, useState } from "react";
import {
  isCloudProvider,
  ovftoolCheck,
  serverDefaultSshKey,
  serverSave,
  serverSaveSshKey,
  type CloudProvider,
  type RemoteProvider,
  type ServerHost,
  type ServerHostInput,
  type OvftoolCheck,
  type ServerTest,
  type SshKeySignIn,
  type SystemReport,
} from "@/lib/tauri";
import {
  connectionReady,
  initialSignIn,
  initialSshKey,
  isProxmoxToken,
  keepsSecret,
  makesToken,
  sameSshKey,
  savePayload,
  serverReady,
  type SignIn,
  machineTools,
  providerTraits,
  setupSteps,
  setupTitle,
  withProvider,
} from "@/features/servers/host-setup/setup-model";
import { useCloudAccounts } from "@/features/servers/host-setup/use-cloud-accounts";
import { useTrustCheck } from "@/features/servers/host-setup/use-trust-check";
import { useRunLog } from "@/lib/use-run-log";
import { testHost } from "@/features/servers/use-server-list";
import { translate, useT } from "@/lib/i18n";
import { useAction } from "@/lib/use-action";
import { useStepper } from "@/lib/use-stepper";
import { ignore, warn } from "@/lib/failure";
import { useLatest } from "@/lib/use-latest";
import { useToolInstallsOff } from "@/lib/use-managed";

/** The setup's inputs: the host or account it starts from and the machine's tools, and what it
 *  tells its window. */
type SetupInput = {
  initial: ServerHostInput;
  /** A new cloud account opened on its provider already chosen: the setup skips choosing it. */
  providerChosen: boolean;
  report: SystemReport | null;
  onRefresh: () => void;
  /** After every save, so the main window's host list can refresh. */
  onSaved: (h: ServerHost) => void;
  /** Setup finished or cancelled: the window closes. */
  onDone: () => void;
};

/** All the server / cloud setup state and actions, shared by the setup steps. */
export function useHostSetup({ initial, providerChosen, report, onRefresh, onSaved, onDone }: SetupInput) {
  const t = useT();
  const form = useHostForm(initial);
  const { v } = form;
  const editing = initial.id !== null;
  const traits = providerTraits(v.provider);
  // Derived from the saved provider (not separate state) so it stays correct when editing an
  // existing account, where the provider step that would set it is skipped.
  const cloudProvider: CloudProvider = isCloudProvider(v.provider) ? v.provider : "aws";
  const accounts = useCloudAccounts(v, form.setV, editing, cloudProvider);
  const stepper = useSteps(v.provider, editing, providerChosen);
  const tools = useToolInstall(onRefresh);
  const ovftool = useOvftool(v.provider === "vmware_esxi", report);
  const signIn = useSignIn(initial);
  const made = sameSshKey(signIn.madeWith, signIn.sshKey) && isProxmoxToken(v.username);
  const payload = savePayload(v, signIn.signInMethod, signIn.sshKey, made);
  const trust = useTrustCheck(form.setV);
  const saving = useSaveAndTest(payload, trust.ensure, onSaved, stepper.next);
  const connecting = useConnect(payload, trust.ensure, { setV: form.setV, setMadeWith: signIn.setMadeWith }, onSaved, stepper.next);
  const title = setupTitle({ saved: saving.saved, test: saving.test, editing, cloud: traits.cloud, initialName: initial.name });

  // Grouped by concern: each step reads the groups it needs.
  return {
    report,
    onRefresh,
    onDone,
    editing,
    cloudProvider,
    payload,
    serverOk: serverReady(v),
    connectionOk: connectionReady(v, keepsSecret(initial, v), v.provider === "proxmox" && signIn.signInMethod === "sshKey" ? signIn.sshKey : null),
    secretKept: keepsSecret(initial, v),
    title: t(`servers.setup.titles.${title.key}`, { name: title.name }),
    /** The form's values and the helpers that change them. */
    form,
    /** What the chosen provider is: a cloud (which one), a token or CLI sign-in, its defaults. */
    traits,
    /** The cloud accounts' sign-ins and what they see (profiles, subscriptions, projects). */
    accounts,
    /** The steps this setup takes, and where the player is among them. */
    nav: stepper,
    /** How a Proxmox setup signs in, and its SSH key. */
    login: signIn,
    /** Leaving the Connection step (an SSH key sign-in makes its token there). */
    connect: connecting,
    /** The tools this server type needs here, and their install with its log. */
    tools: { ...tools, ...machineTools(v.provider, report, ovftool.found) },
    /** VMware's OVF Tool, for ESXi: null until checked, and for the other providers. */
    ovftool: ovftool.found,
    /** Asks the core for the OVF Tool again (the OVF Tool step, while it waits for it). */
    recheckOvftool: ovftool.recheck,
    /** Saving the host and testing it. */
    save: saving,
    /** The question confirming a Proxmox server's certificate and node keys, while it is asked. */
    trustDialog: trust.dialog,
  };
}

/**
 * VMware's OVF Tool, asked of the core only while the provider is ESXi, again with each new
 * machine report (after an install, or a copy placed), and on `recheck` (the OVF Tool step's own
 * checks while it waits for the player to install it). The machine check leaves it out: Fusion's
 * copy is built for Intel Macs, and running it on Apple silicon has macOS warn about Cyber CTF.
 */
function useOvftool(esxi: boolean, report: SystemReport | null) {
  const [found, setFound] = useState<OvftoolCheck | null>(null);
  // Only the newest check's answer is kept, as the page does for the machine report.
  const begin = useLatest();
  const check = useCallback(() => {
    const isLatest = begin();
    ovftoolCheck()
      .then((c) => {
        if (isLatest()) setFound(c);
      })
      .catch(warn("OVF Tool check"));
  }, [begin]);
  useEffect(() => {
    if (esxi && report) check();
  }, [esxi, report, check]);
  return { found: esxi ? found : null, recheck: check };
}

/** The form's values, and the helpers its fields and the provider tiles change them with. */
function useHostForm(initial: ServerHostInput) {
  const [v, setV] = useState<ServerHostInput>(initial);
  const set = <K extends keyof ServerHostInput>(k: K, value: ServerHostInput[K]) => {
    setV((s) => ({ ...s, [k]: value }));
  };
  const text = (k: "name" | "host" | "username" | "datastore" | "network" | "node" | "imageStorage" | "snippetStorage") => ({
    value: v[k] ?? "",
    onChange: (e: React.ChangeEvent<HTMLInputElement>) => {
      set(k, e.target.value);
    },
  });
  const pickProvider = (id: CloudProvider) => {
    setV((s) => withProvider(s, id));
  };
  return { v, setV, set, text, pickProvider };
}

/** How a Proxmox setup signs in, and its SSH key sign-in (the first usual key offered when none
 *  is picked yet). */
function useSignIn(initial: ServerHostInput) {
  const [signInMethod, setSignInMethod] = useState<SignIn>(() => initialSignIn(initial));
  const [sshKey, setSshKeyState] = useState<SshKeySignIn>(() => initialSshKey(initial));
  const [touched, setTouched] = useState(false);
  // The key the saved token was made with (a saved SSH-key setup's, or the one just used).
  const [madeWith, setMadeWith] = useState<SshKeySignIn | null>(initial.sshKey ?? null);
  useEffect(() => {
    if (touched || initial.sshKey) return;
    serverDefaultSshKey()
      .then((path) => {
        if (path) setSshKeyState((k) => (k.path === "" ? { ...k, path } : k));
      })
      .catch(ignore("no default SSH key: the player picks one"));
  }, [touched, initial.sshKey]);
  const setSshKey = <K extends keyof SshKeySignIn>(k: K, value: SshKeySignIn[K]) => {
    setTouched(true);
    setSshKeyState((s) => ({ ...s, [k]: value }));
  };
  return { signInMethod, setSignInMethod, sshKey, setSshKey, madeWith, setMadeWith };
}

/** Leaving the Connection step. An SSH key sign-in whose token isn't made yet makes it there
 *  (`server_save_ssh_key`, which saves the host as a token setup), so Placement can read the
 *  server's options with it; the form then edits that saved host. */
function useConnect(
  payload: ServerHostInput,
  ensure: Ensure,
  { setV, setMadeWith }: { setV: React.Dispatch<React.SetStateAction<ServerHostInput>>; setMadeWith: (k: SshKeySignIn | null) => void },
  onSaved: (h: ServerHost) => void,
  next: () => void,
) {
  const connect = useAction(async () => {
    // The server's certificate and node keys first: nothing is sent to it before they are confirmed.
    const trusted = await ensure(payload);
    if (!trusted) return;
    if (!makesToken(trusted)) {
      next();
      return;
    }
    const h = await serverSaveSshKey(trusted);
    setV((s) => ({ ...s, id: h.id, username: h.username, password: null }));
    setMadeWith(h.sshKey ?? trusted.sshKey ?? null);
    onSaved(h);
    next();
  });
  return { connecting: connect.running, connectError: connect.error, connect: connect.run };
}

/** The steps this setup takes, and where the player is among them. */
function useSteps(provider: RemoteProvider, editing: boolean, providerChosen: boolean) {
  const steps = setupSteps(provider, editing, providerChosen);
  const { pos, next, back } = useStepper(steps.length);
  return { i: pos, steps, key: steps[pos], next, back };
}

/** Installs one of the tools this server type needs on this machine, logging below, then
 *  re-reads what the machine has. */
function useToolInstall(onRefresh: () => void) {
  const toolLog = useRunLog();
  // The tool the last install was for, which titles its log (none before one).
  const [toolLabel, setToolLabel] = useState<string | null>(null);
  // Set for the whole install: an installer printing its own "✓ …" line mid-run read as done
  // from the log, and a second install could start beside the first.
  const [toolBusy, setToolBusy] = useState(false);
  const installsOff = useToolInstallsOff();
  async function installTool(label: string, run: (onLog: (l: string) => void) => Promise<void>) {
    setToolLabel(label);
    setToolBusy(true);
    // The log says how it went: the run never rejects.
    await toolLog.run(translate("servers.setup.tools.installing", { name: label }), async (onLog) => {
      await run(onLog);
      return translate("servers.setup.tools.installDone");
    });
    setToolBusy(false);
    onRefresh();
  }
  return {
    pluginLog: toolLog.lines,
    toolLabel,
    toolBusy,
    installsOff,
    /** No install runs, and the policy allows one. */
    canInstallTools: !toolBusy && !installsOff,
    installTool: (label: string, run: (onLog: (l: string) => void) => Promise<void>) => {
      if (!toolBusy && !installsOff) void installTool(label, run);
    },
  };
}

/** Saving the host (`v`, as `savePayload` builds it: with an SSH key sign-in, through the node
 *  bootstrap), then moving to the Test step (`next`) and testing the saved host. */
function useSaveAndTest(v: ServerHostInput, ensure: Ensure, onSaved: (h: ServerHost) => void, next: () => void) {
  const [saved, setSaved] = useState<ServerHost | null>(null);
  const [test, setTest] = useState<ServerTest | "testing" | null>(null);

  // A failed test reads as one (`testHost` never rejects).
  async function runTest(id: string) {
    setTest("testing");
    setTest(await testHost(id));
  }

  // Guarded: a second click while the save is under way would save the host twice.
  const save = useAction(async () => {
    // A certificate turned self-signed on this step is confirmed before the save.
    const trusted = await ensure(v);
    if (!trusted) return;
    const h = await (makesToken(trusted) ? serverSaveSshKey(trusted) : serverSave(trusted));
    setSaved(h);
    onSaved(h);
    next();
    void runTest(h.id);
  });

  return {
    saving: save.running,
    error: save.error,
    saved,
    test,
    runTest: (id: string) => {
      void runTest(id);
    },
    saveAndTest: save.run,
  };
}

export type HostSetup = ReturnType<typeof useHostSetup>;

/** Confirms what a Proxmox server offers (`useTrustCheck`): the payload to go on with, or null. */
type Ensure = (v: ServerHostInput) => Promise<ServerHostInput | null>;
