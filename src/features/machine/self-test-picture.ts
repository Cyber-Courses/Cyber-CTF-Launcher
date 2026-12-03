import type { LabMachine, LabNetwork, SelfTestEvent } from "@/lib/tauri";

/** What a self-test is doing, as a lab to draw: the test's machines on its lab network, each in
 *  the state the steps reported so far. The names are the picture's own (the test names nothing
 *  the player would look for); addresses and ports aren't known here, so none are drawn. */
export type TestPicture = { machines: LabMachine[]; networks: LabNetwork[] };

/** The step that makes the machines, and the one that removes them. */
const MADE_BY = { docker: "start", vm: "boot" } as const;

type Events = Partial<Record<string, SelfTestEvent>>;

/** A machine's state from the run: not there yet, starting, running, or gone again. */
function machineState(kind: "docker" | "vm", events: Events): string {
  const made = events[MADE_BY[kind]]?.state;
  const cleaned = events.cleanup?.state;
  if (cleaned === "ok" || made === "fail") return "exited";
  if (made === "ok") return "running";
  return made === "running" ? "starting" : "created";
}

/** The picture of a `kind` test at this point of its run, built up as its steps go: its lab
 *  network (`network`) from the start, its machines (`names`: two containers, or one VM) once the
 *  step that makes them has begun. */
export function testPicture(kind: "docker" | "vm", events: Events, names: readonly string[], network: string): TestPicture {
  const state = machineState(kind, events);
  const made = events[MADE_BY[kind]] !== undefined;
  const machines = (made ? names : []).map((name) => ({
    name,
    state,
    ip: "",
    ports: [],
    interfaces: [{ network, ip: "" }],
    services: [],
    infra: false,
    console: null,
  }));
  return { machines, networks: [{ name: network, subnet: "", internal: false }] };
}
