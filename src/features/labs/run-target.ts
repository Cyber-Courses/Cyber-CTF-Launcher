import type { DockerEngine, Provider } from "@/lib/tauri";
import type { PortMode } from "@/lib/settings";
import type { LocalVmPick } from "@/features/labs/lab-operations";

/** Where a lab starts: this machine (Docker; or, for a lab with VM recipes too, one VM per
 *  machine on a local hypervisor), or a saved host: on a cloud account, a container lab's form
 *  there — one VM (neither flag), one VM per machine (`perMachine`) or its container service
 *  (`service`).
 *  `ports` on this machine: chosen in the dialog (container labs), else asked at the start. */
export type RunTarget =
  | { kind: "local"; ports?: PortMode; engine?: DockerEngine; provider?: Provider }
  | { kind: "local-vms"; provider: Provider }
  | { kind: "host"; id: string; perMachine?: boolean; service?: boolean };

/** A container lab's VM form here, on a hypervisor: one VM per machine (`local-vms`), its VM
 *  recipes run as a VM lab's. */
export type LocalVmForm = Extract<RunTarget, { kind: "local-vms" }>;

/** Whether `target` is this machine's VM form of a container lab ([`LocalVmForm`]). */
export const isLocalVmForm = (target: RunTarget): target is LocalVmForm => target.kind === "local-vms";

/** How a chosen target runs beyond plain containers, for the launch: a VM lab here on a
 *  hypervisor, a container lab as one VM per machine here, or a cloud account's
 *  one-VM-per-machine form (cloud-vm, no local hypervisor) or container service
 *  (cloud-container). Nothing for plain containers, a server, or a cloud account's one-VM form. */
export function localVmPick(target: RunTarget): LocalVmPick | undefined {
  // A VM lab here on the hypervisor it ran on (Reset), or the backend's when none is named.
  if (target.kind === "local" && target.provider) return { provider: target.provider };
  if (target.kind === "local-vms") return { provider: target.provider, perMachine: true };
  if (target.kind === "host" && target.perMachine) return { perMachine: true };
  if (target.kind === "host" && target.service) return { service: true };
  return undefined;
}
