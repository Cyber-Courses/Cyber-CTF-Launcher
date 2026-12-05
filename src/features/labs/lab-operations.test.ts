// @vitest-environment jsdom
import { afterEach, describe, expect, it, vi } from "vitest";
import { CALLED_OFF, runOperation } from "@/features/labs/lab-operations";
import { endDeploy, getDeploySnapshot } from "@/features/labs/runs/deploy-runs";
import type { Lab } from "@/features/labs/use-labs";

const lab = {
  id: "lab-takeover",
  slug: "takeover",
  title: "Takeover",
  description: "",
  question: null,
  difficulty: 1,
  category: "Web",
  runtime: { runtime: "DOCKER", architectures: ["x86_64"], providers: [] },
  skills: [],
} satisfies Lab;

afterEach(() => {
  endDeploy(lab.id);
  vi.useRealTimers();
});

/** A body that runs until it is told how it ends. */
function pending() {
  let end: (e?: Error) => void = () => undefined;
  const body = () =>
    new Promise<void>((resolve, reject) => {
      end = (e) => {
        if (e) reject(e);
        else resolve();
      };
    });
  return {
    body,
    end: (e?: Error) => {
      end(e);
    },
  };
}

// Regression: a stop started while a start ran (Cancel start) left the start's own end to mark
// the lab failed ("Couldn't start") and to settle the run, which ended the stop's before it did.
describe("runOperation taken over by another operation", () => {
  it("ends quietly, leaving the run to the operation that took the lab over", async () => {
    vi.useFakeTimers({ toFake: ["Date"] });
    const settle = vi.fn(() => Promise.resolve());
    const launch = pending();
    const stop = pending();
    const started = runOperation(lab, "launch", launch.body, settle);
    vi.setSystemTime(Date.now() + 1000);
    const stopping = runOperation(lab, "stop", stop.body, settle);
    launch.end(new Error("cancelled"));
    expect(await started).toBe(CALLED_OFF);
    expect(settle).not.toHaveBeenCalled();
    const run = getDeploySnapshot().runs[lab.id];
    expect(run?.op).toBe("stop");
    expect(run?.busy).toBe(true);
    expect(run?.logs.join("\n") ?? "").not.toMatch(/cancelled/);
    stop.end();
    expect(await stopping).toBeNull();
    expect(settle).toHaveBeenCalledOnce();
  });
});
