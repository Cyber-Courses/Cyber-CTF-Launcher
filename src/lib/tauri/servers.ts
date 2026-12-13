import { invoke } from "@tauri-apps/api/core";
import { invokeStreaming, invokeUnit } from "@/lib/tauri/invoke";
import type * as Generated from "@/lib/tauri/generated";
import type {
  HostCapacity,
  MonthSpend,
  Bridge,
  NodeChoices,
  Placement,
  SelfTestEvent,
  ServerCheck,
  ServerCheckState,
  ServerIdentity,
  ServerTest,
  SshHostKey,
  SshHostKeys,
  SshKeySignIn,
} from "@/lib/tauri/generated";
import type { CloudProvider } from "@/lib/tauri/cloud";
import { SERVER_PROVIDERS } from "@/lib/tauri/generated/ProviderNames";
import { signal } from "@/lib/event-channel";

/** A Proxmox server's placement choices, as isothrum-machine reads them (`place::proxmox::placement`). */
export type ProxmoxPlacement = Placement;
export type ProxmoxNodeChoices = NodeChoices;
export type ProxmoxBridge = Bridge;

export type { HostCapacity, MonthSpend, ServerCheck, ServerCheckState, ServerIdentity, ServerTest, SshHostKey, SshHostKeys, SshKeySignIn };

// --- Server (the player's own ESXi / Proxmox host) ---

/** The player's own servers' providers (the backend's `Provider::SERVERS`). */
export type ServerProvider = (typeof SERVER_PROVIDERS)[number];

/** A saved host's provider: one of the player's servers, or a cloud account. */
export type RemoteProvider = ServerProvider | CloudProvider;

// A host's provider is a `Provider` on the Rust side, which refuses a local one on save: only
// remote ones are ever stored or submitted.
export type ServerHost = Omit<Generated.ServerHost, "provider"> & { provider: RemoteProvider };
/** Form payload; `id` null creates a host, `password` null keeps the stored one. */
export type ServerHostInput = Omit<Generated.ServerHostInput, "provider"> & { provider: RemoteProvider };
export type ServerList = Omit<Generated.ServerList, "hosts"> & { hosts: ServerHost[] };

/** The player's own servers, as opposed to cloud accounts, in the launcher's order: the backend's
 *  `Provider::SERVERS`, each a host's provider. */
export { SERVER_PROVIDERS };

/** Each kind of server and cloud account (how it signs in, its default port, the cloud CLI it
 *  needs here), and an account's default auto-stop: the backend's. */
export { DEFAULT_AUTO_STOP_HOURS, HOST_KINDS } from "@/lib/tauri/generated/HostKinds";

/** Whether `provider` is one of the player's own servers', not a cloud account's. */
export const isServerProvider = (provider: string | null | undefined): provider is ServerProvider =>
  !!provider && (SERVER_PROVIDERS as readonly string[]).includes(provider);

export const serverList = () => invoke<ServerList>("server_list");
export const serverSave = (input: ServerHostInput) => invoke<ServerHost>("server_save", { input });
/** Saves a Proxmox host set up with the player's SSH key (`input.sshKey`): the launcher signs in
 *  to the node with it, makes its own API token there and authorizes its key, then saves the host
 *  as a token setup. Rejects, saving nothing, when any part fails. */
export const serverSaveSshKey = (input: ServerHostInput) => invoke<ServerHost>("server_save_ssh_key", { input });
/** A Proxmox server's nodes, storages and bridges, read from its API with the form's sign-in (its
 *  password or token secret, else the saved host's). Rejects when the API can't be read. */
export const serverProxmoxPlacement = (input: ServerHostInput) => invoke<ProxmoxPlacement>("server_proxmox_placement", { input });
/** What the form's Proxmox server offers to be confirmed before the launcher signs in to it: its
 *  self-signed certificate's SHA-256 fingerprint, and its node's SSH host keys. Nothing but a TLS
 *  handshake and an SSH key exchange reaches the server. */
export const serverIdentity = (input: ServerHostInput) => invoke<ServerIdentity>("server_identity", { input });
/** Confirms the node's SSH host keys the player was shown (`fingerprints`); rejects when the node
 *  offers others by now. */
export const serverTrustSshKeys = (input: ServerHostInput, fingerprints: string[]) => invokeUnit("server_trust_ssh_keys", { input, fingerprints });
/** The SSH host keys of saved server `id`'s node for the player to confirm before a lab runs
 *  through it (a Proxmox server whose lab bridge is internal to the node); null when none needs
 *  confirming. Rejects with `sshHostKeyRefused` when the node offers other keys than the
 *  confirmed ones. */
export const serverNodeHostKeys = (id: string) => invoke<SshHostKeys | null>("server_node_host_keys", { id });
/** Confirms those keys, shown to the player as `fingerprints`; rejects when the node offers
 *  others by now. */
export const serverTrustNodeHostKeys = (id: string, fingerprints: string[]) => invokeUnit("server_trust_node_host_keys", { id, fingerprints });
/** The first of ~/.ssh/id_ed25519, id_ecdsa, id_rsa that exists (null when none does). */
export const serverDefaultSshKey = () => invoke<string | null>("server_default_ssh_key");
export const serverRemove = (id: string) => invokeUnit("server_remove", { id });
export const serverSetDefault = (id: string | null) => invokeUnit("server_set_default", { id });
export const serverTest = (id: string) => invoke<ServerTest>("server_test", { id });
/** The launcher's SSH public key; token-auth Proxmox hosts must authorize it for SSH. */
export const serverPublicKey = () => invoke<string>("server_public_key");
/** How many installed labs are currently running on each host, keyed by host id. */
export const serverRunningLabs = () => invoke<Record<string, number>>("server_running_labs");
/** This month's spend so far (USD) on a saved account with a budget (`ServerList.budgets`), with
 *  its own credentials, and whether it reached the budget: the launch budget gate's figure and
 *  verdict. Rejects when it can't be read. */
export const serverMonthToDateCost = (id: string) => invoke<MonthSpend>("server_month_to_date_cost", { id });
/** A host's hardware headroom: null for a host that isn't a Proxmox server; rejects when it
 *  can't be read. */
export const serverCapacity = (id: string) => invoke<HostCapacity | null>("server_capacity", { id });
/** The steps each server's VM test reports, in order, by provider (generated from the core's). */
export { SELFTEST_STEPS } from "@/lib/tauri/generated/SelfTestSteps";
import { SELFTEST_STEPS as STEPS } from "@/lib/tauri/generated/SelfTestSteps";

/** Whether the core has a VM test for hosts of `provider` (Proxmox and ESXi; an XCP-ng host's
 *  is to come). */
export const hasVmTest = (provider: string): provider is keyof typeof STEPS => Object.hasOwn(STEPS, provider);
/** Real-VM self-test: provisions a throwaway VM on the host, checks it, then destroys it. */
export const serverSelftest = (id: string, onEvent: (e: SelfTestEvent) => void) => invokeStreaming("server_selftest", { id }, onEvent, "events");
/** Opens (or focuses) the setup window, for a new host or to edit `id`. A new cloud account's
 *  setup opens on `provider` when one is named (the Cloud page's Connect rows). */
export const serverOpenSetup = (id: string | null, kind: "server" | "cloud" = "server", provider: CloudProvider | null = null) =>
  invokeUnit("server_open_setup", provider ? { id, kind, provider } : { id, kind });
/** Emitted by the setup window after a save; the main window reloads its host list. */
export const SERVER_CHANGED = "server:changed";
/** A host was saved in the setup window. */
export const serverChanged = signal(SERVER_CHANGED);
