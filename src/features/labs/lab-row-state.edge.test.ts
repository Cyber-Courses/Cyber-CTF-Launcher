import { describe, expect, it } from "vitest";
import { rowPhase } from "@/features/labs/lab-row-state";
import type { LabStatus } from "@/lib/tauri";

const status = (p: Partial<LabStatus>) => p as LabStatus;
/** The row's phase, the lab running as its status says. */
const phase = (p: Omit<Parameters<typeof rowPhase>[0], "runs">) => rowPhase({ ...p, runs: p.status?.running ? "yes" : "no" });

// Contradictory facts about one lab: the row picks the most pressing one.
describe("rowPhase: contradictions", () => {
  it("a parked lab that is solved reads as parked, and a busy solved lab as busy", () => {
    expect(phase({ status: status({ parked: "pause" }), busy: false, deploying: false, solved: true })).toBe("paused");
    expect(phase({ status: status({ parked: "shutdown" }), busy: false, deploying: false, solved: true })).toBe("shutDown");
    expect(phase({ status: undefined, busy: true, deploying: false, solved: true })).toBe("busy");
  });

  it("a backend deploy on a lab reported running is running; on one both parked and running too", () => {
    expect(phase({ status: status({ running: true }), busy: false, deploying: true, solved: false })).toBe("running");
    expect(phase({ status: status({ running: true, parked: "pause" }), busy: false, deploying: false, solved: false })).toBe("running");
    expect(phase({ status: status({ parked: "pause" }), busy: false, deploying: true, solved: false })).toBe("starting");
  });
});
