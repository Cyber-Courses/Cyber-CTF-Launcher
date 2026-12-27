// @vitest-environment jsdom
import { act, renderHook } from "@testing-library/react";
import { describe, expect, it } from "vitest";
import { refreshImported, useImportedLabs } from "@/features/labs/imported-labs";
import { labStatus } from "@/features/labs/labs-test-kit";
import type { ImportedLab } from "@/lib/tauri";
import { commands, installTauri } from "@/test/tauri";
import { flush } from "@/test/ui";

// Reading the imported labs: one read at a time, but a read asked right after an import or a
// removal never joins the one under way, which may have listed the labs before that change.

const supplier: ImportedLab = { id: "local-supplier-portal", name: "supplier-portal", runtime: "DOCKER", metadata: null, objectives: null, problems: [] };

/** The core's answers to `imported_labs`, each given when the test says so, in the order asked. */
function heldReads() {
  const answers: ((list: ImportedLab[]) => void)[] = [];
  const imported_labs = () => new Promise<ImportedLab[]>((answer) => answers.push(answer));
  const calls = installTauri({ imported_labs, lab_status: () => labStatus(), busy_labs: () => [], active_operations: () => [] });
  const reads = () => commands(calls).filter((c) => c === "imported_labs").length;
  return { answers, reads };
}

const titles = (labs: { title: string }[] | null) => labs?.map((l) => l.title) ?? null;

describe("reading the imported labs", () => {
  it("joins the read under way", async () => {
    const { answers, reads } = heldReads();
    const shown = renderHook(() => useImportedLabs(false));
    void refreshImported();
    void refreshImported();
    expect(reads()).toBe(1);
    await act(async () => {
      answers[0]([supplier]);
      await flush();
    });
    expect(titles(shown.result.current)).toEqual(["supplier-portal"]);
  });

  it("starts a read of its own right after a removal, and drops the older one's answer", async () => {
    // Regression: the read asked after `lab_remove` joined one started before it, whose answer
    // still listed the removed lab, which stayed in the list.
    const { answers, reads } = heldReads();
    const shown = renderHook(() => useImportedLabs(false));
    void refreshImported();
    void refreshImported({ fresh: true });
    expect(reads()).toBe(2);
    await act(async () => {
      answers[1]([]);
      await flush();
    });
    expect(shown.result.current).toEqual([]);
    // The read from before the removal answers last: not shown.
    await act(async () => {
      answers[0]([supplier]);
      await flush();
    });
    expect(shown.result.current).toEqual([]);
    // Nothing under way now: the next read starts.
    void refreshImported();
    expect(reads()).toBe(3);
  });
});
