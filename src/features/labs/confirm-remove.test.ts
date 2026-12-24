// @vitest-environment jsdom
import { renderHook } from "@testing-library/react";
import { describe, expect, it } from "vitest";
import { confirmRemoveOnPage, confirmRemoveOnRow, keepOf } from "@/features/labs/confirm-remove";
import { removeLabFiles } from "@/features/labs/lab-detail/use-remove-lab";
import { importedLab } from "@/features/labs/imported-labs";
import { testLab } from "@/features/labs/labs-test-kit";
import { useT } from "@/lib/i18n";
import { commands, dialogsAsked, installTauri } from "@/test/tauri";
import { flush } from "@/test/ui";

/** The app's translations, in English. */
const translate = renderHook(() => useT()).result.current;

// Delete's question, from the lab's page and from a list row, and its second half: the lab's
// files, once its machines went.

describe("Delete's question", () => {
  it("names what keeps the machines where the lab runs: Pause first, Shut down, or nothing", () => {
    expect(keepOf({ pause: true, shutdown: true })).toBe("pause");
    expect(keepOf({ pause: false, shutdown: true })).toBe("shutdown");
    expect(keepOf({ pause: false, shutdown: false })).toBeNull();
  });

  it("says a cloud lab's services are destroyed, and offers to shut down only where the lab can be", async () => {
    const calls = installTauri();
    await confirmRemoveOnPage(translate, { title: "Leaky bucket", keep: null, cloud: true });
    await confirmRemoveOnPage(translate, { title: "Leaky bucket", keep: "shutdown", cloud: false });
    await confirmRemoveOnRow(translate, { title: "Leaky bucket", keep: null, cloud: true });
    await confirmRemoveOnRow(translate, { title: "Leaky bucket", keep: "shutdown", cloud: false });
    const [cloudPage, shutPage, cloudRow, shutRow] = dialogsAsked(calls).map((d) => d.message);
    for (const cloud of [cloudPage, cloudRow]) {
      expect(cloud).toMatch(/Its cloud services are destroyed in your account/);
      expect(cloud).not.toMatch(/To keep them/);
    }
    expect(shutPage).toMatch(/To keep them, shut the lab down instead\.$/);
    expect(shutRow).toMatch(/To keep them, open the lab and shut it down instead\.$/);
  });
});

describe("Delete's second half: the lab's files", () => {
  const imported = importedLab({
    id: "local-supplier-portal",
    name: "supplier-portal",
    runtime: "DOCKER",
    metadata: { title: "Supplier portal", description: null, category: null, difficulty: null, capabilities: [], launchMinutes: null },
    objectives: null,
    problems: [],
  });

  it("names the files that stayed in a dialog, and reads an imported lab's list again", async () => {
    const left = [{ path: "/data/labs/.local-supplier-portal.removing", error: "Resource busy (os error 16)" }];
    const calls = installTauri({ lab_remove: () => ({ left }) });
    await removeLabFiles(translate, imported);
    await flush();
    expect(calls.filter((c) => c.cmd === "lab_remove").map((c) => c.args)).toEqual([{ id: "local-supplier-portal" }]);
    expect(dialogsAsked(calls).map((d) => d.title)).toEqual(["Supplier portal removed, but some files stayed"]);
    expect(commands(calls)).toContain("imported_labs");
  });

  it("says nothing more when every file went, and reads a catalogue lab's status again", async () => {
    const calls = installTauri({ lab_remove: () => ({ left: [] }) });
    await removeLabFiles(translate, testLab("lab-s3", { title: "Leaky bucket" }));
    await flush();
    expect(dialogsAsked(calls)).toEqual([]);
    expect(commands(calls)).toContain("lab_status");
    expect(commands(calls)).not.toContain("imported_labs");
  });
});
