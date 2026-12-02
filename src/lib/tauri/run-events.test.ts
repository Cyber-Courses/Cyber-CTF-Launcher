// @vitest-environment jsdom
import { emit } from "@tauri-apps/api/event";
import { describe, expect, it } from "vitest";
import { awaitOperation, connectRunEvents, inFlight, lastRunOf, onFollowedStep, runEventsNow, takeIn } from "@/lib/tauri/run-events";
import { EVENTS } from "@/lib/tauri/generated/Events";
import type { CommandError, Cursored } from "@/lib/tauri/generated";
import { installTauri, rejects, rejectWith } from "@/test/tauri";
import { flush } from "@/test/ui";

// The webview's one store of the lab operations, driven by a scripted stream of the core's run
// events: what it replays, what it follows live, and what each reader gets of it.

const started = (cursor: number, operation: string, labId: string, at = 0): Cursored => ({
  cursor,
  event: { kind: "started", operation, labId, op: "launch", machine: null, runtime: "DOCKER", deploying: true, at },
});
const log = (cursor: number, operation: string, labId: string, line: string): Cursored => ({ cursor, event: { kind: "log", operation, labId, line } });
const step = (cursor: number, operation: string, labId: string, id: string): Cursored => ({
  cursor,
  event: { kind: "step", operation, labId, step: { step: id, state: "started", label: null, count: null } },
});
const ended = (cursor: number, operation: string, labId: string, error: CommandError | null = null): Cursored => ({
  cursor,
  event: { kind: "ended", operation, labId, op: "launch", error },
});

describe("the run events store", () => {
  it("replays what the core kept, then follows the live events, each taken in once and in order", async () => {
    installTauri({ run_events: () => [started(1, "op-1", "web"), log(2, "op-1", "web", "Get images")] });
    await connectRunEvents();
    expect(runEventsNow().operations.get("op-1")?.lines).toEqual(["Get images"]);
    // Live: one after the replay, and one the replay already had (taken in once).
    await emit(EVENTS.runEvent, log(3, "op-1", "web", "Start containers"));
    await emit(EVENTS.runEvent, log(2, "op-1", "web", "Get images"));
    await flush();
    expect(runEventsNow().operations.get("op-1")?.lines).toEqual(["Get images", "Start containers"]);
    expect(runEventsNow().cursor).toBe(3);
  });

  it("asks the core only for what came after the last event it took in", async () => {
    const calls = installTauri({ run_events: () => [] });
    takeIn([started(1, "op-1", "web"), log(2, "op-1", "web", "a")]);
    await connectRunEvents();
    expect(calls.find((c) => c.cmd === "run_events")?.args).toMatchObject({ after: 2 });
  });

  it("keeps the operations in flight and each lab's last ended one", () => {
    takeIn([started(1, "op-1", "web", 10), started(2, "op-2", "ad", 20)]);
    expect(inFlight().map((r) => r.operation)).toEqual(["op-1", "op-2"]);
    takeIn([ended(3, "op-1", "web"), started(4, "op-3", "web", 30), ended(5, "op-3", "web", { code: "other", message: "no" })]);
    expect(inFlight().map((r) => r.operation)).toEqual(["op-2"]);
    expect(runEventsNow().operations.has("op-1")).toBe(false);
    expect(lastRunOf("web")?.operation).toBe("op-3");
    expect(lastRunOf("web")?.error?.message).toBe("no");
  });

  it("takes in a run that left its standing state without touching the operations (the core's screens hear it)", () => {
    takeIn([started(1, "op-1", "web")]);
    const before = runEventsNow().operations;
    takeIn([{ cursor: 2, event: { kind: "left", labId: "web" } }]);
    expect(runEventsNow().cursor).toBe(2);
    expect(runEventsNow().operations).toEqual(before);
    expect(inFlight().map((r) => r.operation)).toEqual(["op-1"]);
  });

  it("follows an operation to its end for the action that started it: every line, then its outcome", async () => {
    installTauri({ run_events: () => [] });
    takeIn([started(1, "op-1", "web"), log(2, "op-1", "web", "before")]);
    const lines: string[] = [];
    const done = awaitOperation("op-1", (l) => lines.push(l));
    await flush();
    takeIn([log(3, "op-1", "web", "after"), ended(4, "op-1", "web")]);
    await expect(done).resolves.toBeUndefined();
    expect(lines).toEqual(["before", "after"]);

    takeIn([started(5, "op-2", "web")]);
    const failed = awaitOperation("op-2", () => {});
    takeIn([ended(6, "op-2", "web", { code: "dockerNotRunning", message: "Docker isn't running." })]);
    await expect(failed).rejects.toMatchObject({ code: "dockerNotRunning" });
  });

  it("keeps an operation's steps among its lines, and hands each on in its place to whoever follows it", async () => {
    installTauri({ run_events: () => [] });
    takeIn([started(1, "op-1", "web"), log(2, "op-1", "web", "before"), step(3, "op-1", "web", "images")]);
    expect(
      runEventsNow()
        .operations.get("op-1")
        ?.steps.map((s) => [s.step.step, s.line]),
    ).toEqual([["images", 1]]);
    const seen: string[] = [];
    const off = onFollowedStep((labId, s) => seen.push(`${labId}: ${s.step}`));
    const done = awaitOperation("op-1", (l) => seen.push(l));
    await flush();
    takeIn([log(4, "op-1", "web", "after"), step(5, "op-1", "web", "create"), ended(6, "op-1", "web")]);
    await expect(done).resolves.toBeUndefined();
    off();
    expect(seen).toEqual(["before", "web: images", "after", "web: create"]);
  });

  it("starts an operation through its command and follows it, a refusal rejecting at once", async () => {
    const { labResume } = await import("@/lib/tauri");
    installTauri({
      lab_resume: (a) => {
        (a?.logs as { onmessage: (l: string) => void }).onmessage("==> DC01: Resuming");
      },
    });
    const lines: string[] = [];
    await labResume("ad", "VM", (l) => lines.push(l));
    expect(lines).toEqual(["==> DC01: Resuming"]);
    installTauri({
      lab_resume: rejects({ code: "alreadyInProgress", message: "busy" }),
    });
    await expect(labResume("ad", "VM", () => {})).rejects.toMatchObject({ code: "alreadyInProgress" });
  });
  // Regression: a failed subscription was kept, so every later operation in that window failed on
  // it; and its listener, never replayed, held every live event without taking one in.
  it("forgets a subscription that failed, and the next one takes the events in", async () => {
    let down = true;
    installTauri({
      run_events: () => (down ? rejectWith({ code: "other", message: "core restarting" }) : [started(1, "op-1", "web")]),
    });
    await expect(connectRunEvents()).rejects.toMatchObject({ message: "core restarting" });
    down = false;
    await connectRunEvents();
    expect(runEventsNow().operations.has("op-1")).toBe(true);
    const lines: string[] = [];
    const done = awaitOperation("op-1", (l) => lines.push(l));
    await emit(EVENTS.runEvent, log(2, "op-1", "web", "Get images"));
    await emit(EVENTS.runEvent, ended(3, "op-1", "web"));
    await expect(done).resolves.toBeUndefined();
    expect(lines).toEqual(["Get images"]);
  });

  // Regression: another operation of the same lab ending before the followed one was read deleted
  // it, and the action waited for an end it could no longer see.
  it("keeps a followed operation when another one of its lab ends first", async () => {
    installTauri({ run_events: () => [] });
    await connectRunEvents();
    takeIn([started(1, "op-1", "web")]);
    const done = awaitOperation("op-1", () => {});
    takeIn([ended(2, "op-1", "web", { code: "other", message: "no" }), started(3, "op-2", "web"), ended(4, "op-2", "web")]);
    await expect(done).rejects.toMatchObject({ message: "no", operation: "op-1" });
    // Read, it goes with the lab's next end.
    takeIn([started(5, "op-3", "web"), ended(6, "op-3", "web")]);
    expect([...runEventsNow().operations.keys()]).toEqual(["op-3"]);
  });
});
