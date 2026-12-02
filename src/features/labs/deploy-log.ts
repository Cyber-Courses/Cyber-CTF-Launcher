import type { T } from "@/lib/i18n";
import { machineLabel } from "@/lib/format";
import type { DeployStep, StepCount } from "@/lib/tauri/generated";
import type { SaidStep } from "@/lib/tauri/run-events";
import { ADDING_ATTACK_BOX, ATTACK_BOX_NOT_ADDED, FETCH_LINES, PREPARE_LINES, STEP_IDS } from "@/lib/tauri";

/**
 * A lab's start-up log as named steps, built from the steps the runner says (its `step` run
 * events), never from a tool's words:
 *  - Docker Compose: get the images, create, start, wait until healthy.
 *  - Vagrant: get the boxes, then one step per machine (dc01, ws01, …), started then set up.
 *  - Terraform: set up Terraform, create the infrastructure, then install and start the lab.
 * Before the runner's first step, the launcher's own: the lab's download, and the preparation of
 * this machine. Each log line goes to the step running when it came. Once the lab is up, an attack
 * box added in the same operation is one row of its own, "Add the attack box": the runner's steps
 * of its add (its image's download, its container) go there, not back to the lab's rows.
 */

/** A log line and when it arrived (ms). */
export type Timed = { line: string; at: number };

/** Where a step the runner said stands: running, done, failed, or cut short. */
type SaidState = "running" | "ok" | "fail" | "skipped";

/** A step as the deploy panel shows it: its lines, and, for one the runner said, where it stands
 *  (`said`), when it began and ended, and how far it is (`detail`: "2/5", or what a machine does
 *  now). */
export type Step = {
  id: string;
  label: string;
  rows: Timed[];
  said?: { state: SaidState; from: number; to: number | null; detail: string | null };
};

const startsAny = (starts: readonly string[]) => (l: string) => starts.some((start) => l.startsWith(start));
// A line the launcher prints while fetching/placing the lab, before the runner's steps.
const isDownloadLine = startsAny(FETCH_LINES);
// The launcher's own narration while it readies this machine for a lab's VMs (its memory, QEMU's
// emulation, a previous run's leftovers).
const isPrepLine = startsAny(PREPARE_LINES);

type StepId = (typeof STEP_IDS)[number];
const isStepId = (id: string): id is StepId => (STEP_IDS as readonly string[]).includes(id);

/** A machine's steps (`up`, then `provision`) share the machine's row. */
const MACHINE_STEPS: readonly string[] = ["up", "provision"];

/** The row a step of the runner's goes to: its id and label. */
function rowOf(t: T, { step, label }: DeployStep): { id: string; label: string } {
  if (label && MACHINE_STEPS.includes(step)) return { id: `machine:${label}`, label: machineLabel(label) };
  const name = isStepId(step) ? t(`labs.deploy.phases.${step}`) : step;
  return label ? { id: `${step}:${label}`, label: `${name}: ${label}` } : { id: step, label: name };
}

const SAID: Record<DeployStep["state"], SaidState> = { started: "running", done: "ok", failed: "fail", skipped: "skipped" };

/** How far a step is, as its row says it: "2/5" (or "2" before the total is known). */
const counted = (count: StepCount | null) => (count ? [count.done, count.total].filter((n) => n !== null).join("/") : null);

/** Row `s` as step mark `mark` leaves it. */
function marked(t: T, s: Step, { step, at }: SaidStep): Step {
  const state = SAID[step.state];
  const machine = s.id.startsWith("machine:");
  // A machine's row says what it does while it runs; any other row how far it is.
  const doing = state === "running" && isStepId(step.step) ? t(`labs.deploy.phases.${step.step}`) : null;
  const detail = machine ? doing : (counted(step.count) ?? s.said?.detail ?? null);
  const from = s.said?.from ?? at;
  return { ...s, said: { state, from, to: state === "running" ? null : at, detail } };
}

/** The launcher's own step for `line`, before the runner said one. */
function ownStep(t: T, line: string, last: Step | undefined): { id: string; label: string } {
  if (isDownloadLine(line)) return { id: "download", label: t("labs.deploy.steps.download") };
  if (last && last.id !== "download") return last;
  return { id: "prepare", label: isPrepLine(line) ? t("labs.deploy.steps.prepareMachine") : t("labs.deploy.steps.preparing") };
}

/** The attack box's row: running while any step of its add runs (that step and how far it is, as
 *  its detail), failed once one fails or the box isn't added, done once its steps are. */
type BoxRow = { row: Step; steps: Map<string, SaidState> };

function boxStarted(t: T, at: number): BoxRow {
  return {
    row: { id: "attackBox", label: t("labs.deploy.steps.attackBox"), rows: [], said: { state: "running", from: at, to: null, detail: null } },
    steps: new Map(),
  };
}

/** `box` as step mark `mark` of its add leaves it. */
function boxMarked(t: T, box: BoxRow, { step, at }: SaidStep): void {
  const said = box.row.said;
  if (!said || said.state === "fail") return;
  box.steps.set(step.step, SAID[step.state]);
  const states = [...box.steps.values()];
  const name = isStepId(step.step) ? t(`labs.deploy.phases.${step.step}`) : step.step;
  if (states.includes("fail")) box.row.said = { ...said, state: "fail", to: at, detail: name };
  else if (states.includes("running")) {
    const now = step.state === "started" ? [name, counted(step.count)].filter(Boolean).join(" ") : said.detail;
    box.row.said = { ...said, state: "running", to: null, detail: now };
  } else box.row.said = { ...said, state: "ok", to: at, detail: null };
}

/** Line `row` of the attack box's add: kept in its row, which fails on the line saying the box
 *  isn't added. */
function boxLine(box: BoxRow, row: Timed): void {
  box.row.rows.push(row);
  const said = box.row.said;
  if (said && row.line.startsWith(ATTACK_BOX_NOT_ADDED)) box.row.said = { ...said, state: "fail", to: row.at };
}

/** Builds the ordered step list from the timed log and the steps the runner said in it. */
export function deriveSteps(t: T, timed: Timed[], marks: readonly SaidStep[] = []): Step[] {
  const steps: Step[] = [];
  // The runner's steps running now, the one started last at the end: a line goes to it.
  let running: string[] = [];
  // The runner's step a line went to last: lines go on there once none runs.
  let current: string | null = null;
  const take = (mark: SaidStep) => {
    const { id, label } = rowOf(t, mark.step);
    const at = steps.findIndex((s) => s.id === id);
    const row = marked(t, at >= 0 ? steps[at] : { id, label, rows: [] }, mark);
    if (at >= 0) steps[at] = row;
    else steps.push(row);
    running = running.filter((r) => r !== id);
    if (row.said?.state === "running") running.push(id);
    current = id;
  };
  /** A line of the lab's own start: to the runner's step running, else the launcher's own. */
  const labLine = (row: Timed) => {
    const id = running.at(-1) ?? current;
    let s = id ? steps.find((x) => x.id === id) : undefined;
    if (!s) {
      const own = ownStep(t, row.line, steps.at(-1));
      s = steps.find((x) => x.id === own.id);
      if (!s) {
        s = { ...own, rows: [] };
        steps.push(s);
      }
    }
    s.rows.push(row);
  };
  // Once the lab is up and its attack box is added: its row, where the rest goes.
  let box: BoxRow | null = null;
  const takeAny = (mark: SaidStep) => {
    if (box) boxMarked(t, box, mark);
    else take(mark);
  };
  let next = 0;
  for (const [i, row] of timed.entries()) {
    while (next < marks.length && marks[next].line <= i) takeAny(marks[next++]);
    if (!box && row.line === ADDING_ATTACK_BOX) {
      box = boxStarted(t, row.at);
      steps.push(box.row);
    }
    if (box) {
      boxLine(box, row);
      continue;
    }
    labLine(row);
  }
  while (next < marks.length) takeAny(marks[next++]);
  return steps;
}
