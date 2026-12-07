import { beforeEach, describe, expect, it, vi } from "vitest";
import type { Lab } from "@/features/labs/use-labs";
import type { LabStatus } from "@/lib/tauri";
import { labRunning } from "@/features/labs/lab-running";

// labStatus answers from a queue of deferred replies, so a test decides which read lands first.
const replies: { resolve: (s: LabStatus) => void }[] = [];
vi.mock("@/lib/tauri", () => ({
  labStatus: () => new Promise<LabStatus>((resolve) => replies.push({ resolve })),
}));

const lab = { id: "lab-1", runtime: { runtime: "DOCKER", architectures: [], providers: [] } } as unknown as Lab;
const status = (running: boolean) =>
  ({
    running,
    parked: running ? null : "shutdown",
    machines: [],
    networks: [],
    url: null,
    host: null,
    expiresAt: null,
    place: null,
    provider: null,
  }) as unknown as LabStatus;

/** Whether lab `id` runs, by the shared rule over a store's state. */
const runsIn = (s: ReturnType<Awaited<ReturnType<typeof freshStore>>["getLabState"]>, id: string) =>
  labRunning({ status: s.statuses[id], readError: s.statusErrors[id], scanned: s.scanRunning.has(id) });

async function freshStore() {
  vi.resetModules();
  replies.length = 0;
  return import("@/features/labs/lab-store");
}

describe("lab-store", () => {
  beforeEach(() => {
    replies.length = 0;
  });

  it("a poll joins the read in flight instead of stacking another", async () => {
    const { refreshStatus } = await freshStore();
    void refreshStatus(lab);
    void refreshStatus(lab);
    expect(replies).toHaveLength(1);
  });

  it("a poll begun before an operation ended can't overwrite the fresh read after it", async () => {
    // Regression: after a shutdown, an older poll landed with "running" and brought back the
    // Shut down button; a click there shut the lab down again.
    const { refreshStatus, getLabState } = await freshStore();
    const poll = refreshStatus(lab);
    const fresh = refreshStatus(lab, { fresh: true });
    expect(replies).toHaveLength(2);
    replies[1].resolve(status(false));
    await fresh;
    replies[0].resolve(status(true));
    await poll;
    expect(getLabState().statuses["lab-1"].running).toBe(false);
    expect(getLabState().probed.has("lab-1")).toBe(true);
  });

  it("keeps the same statuses and scan objects when a read says nothing new", async () => {
    const { refreshStatus, setScanRunning, getLabState } = await freshStore();
    const first = refreshStatus(lab);
    replies[0].resolve(status(true));
    await first;
    const statuses = getLabState().statuses;
    const again = refreshStatus(lab);
    replies[1].resolve(status(true));
    await again;
    expect(getLabState().statuses).toBe(statuses);
    setScanRunning(["lab-1"]);
    const scan = getLabState().scanRunning;
    setScanRunning(["lab-1"]);
    expect(getLabState().scanRunning).toBe(scan);
    setScanRunning([]);
    expect(getLabState().scanRunning.size).toBe(0);
  });

  it("a lab doesn't read as running once Docker is down, and does again when a read says so", async () => {
    const { refreshStatus, takeLabEvent, getLabState } = await freshStore();
    const runs = () => runsIn(getLabState(), "lab-1");
    vi.spyOn(console, "warn").mockImplementation(() => undefined);
    const first = refreshStatus(lab);
    replies[0].resolve({ ...status(true), controls: ["stop"] } as unknown as LabStatus);
    await first;
    takeLabEvent({ kind: "status", labId: "lab-1", status: null, error: { code: "dockerNotRunning", message: "Docker isn't running" } } as never);
    expect(runs()).toBe("no");
    expect(getLabState().statusErrors["lab-1"]).toBeDefined();
    // Another failure keeps the last status's word: only Docker being down says the lab is down.
    const second = refreshStatus(lab, { fresh: true });
    replies[1].resolve(status(true));
    await second;
    expect(runs()).toBe("yes");
    takeLabEvent({ kind: "status", labId: "lab-1", status: null, error: { code: "other", message: "unreadable" } } as never);
    expect(runs()).toBe("yes");
  });

  it("a lab whose status was never read is unknown when its read fails or the scan sees it up", async () => {
    const { takeLabEvent, setScanRunning, getLabState } = await freshStore();
    const runs = (id: string) => runsIn(getLabState(), id);
    vi.spyOn(console, "warn").mockImplementation(() => undefined);
    expect(runs("lab-1")).toBe("no");
    takeLabEvent({ kind: "status", labId: "lab-1", status: null, error: { code: "runnerUnreachable", message: "unreachable" } } as never);
    expect(runs("lab-1")).toBe("unknown");
    setScanRunning(["lab-2"]);
    expect(runs("lab-2")).toBe("unknown");
    takeLabEvent({ kind: "status", labId: "lab-2", status: null, error: { code: "dockerNotRunning", message: "Docker isn't running" } } as never);
    expect(runs("lab-2")).toBe("no");
  });
});
