// @vitest-environment jsdom
import { createElement, Fragment, type ReactNode } from "react";
import { cleanup, render } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { HeaderActions } from "@/features/labs/lab-detail/header-actions";
import type { HeaderMode, LabState } from "@/features/labs/lab-detail/lab-state";
import { endButton, labPageRunning } from "./app.mjs";

// The lab page's selectors (support/app.mjs) on its header's own buttons, rendered as the app
// renders them: a WebdriverIO browser's `$` stood in for by the document's XPath (`main` by CSS,
// as `mainText` asks for it). The header's Delete was Stop & remove before the page's "Pause or
// Delete", and the specs went on looking for Stop & remove: every lab they started read as never
// running (labs and attack-shell, on macOS).

/** What the specs' selectors take for WebdriverIO's browser: `$`, its first match. */
const browser = {
  $: (selector: string) => {
    const el = /^[(/]/.test(selector)
      ? (document.evaluate(selector, document, null, XPathResult.FIRST_ORDERED_NODE_TYPE, null).singleNodeValue as HTMLButtonElement | null)
      : document.querySelector<HTMLButtonElement>(selector);
    return {
      isExisting: () => Promise.resolve(el !== null),
      isEnabled: () => Promise.resolve(el !== null && !el.disabled),
      getText: () => Promise.resolve(el?.textContent.trim() ?? ""),
    };
  },
};

/** `endButton` on the stand-in browser, as that browser's `$` answers. */
const end = (options?: { cleanUp?: boolean }) => endButton(browser, options) as ReturnType<typeof browser.$>;

/** A lab that is up here and can be paused; `operation` the one in flight. */
const state = (operation: string | null = null) => ({ canPause: true, canShutdown: false, operation }) as unknown as LabState;

/** The header's buttons in `mode`, in the page's main pane, after `before` (what the page shows
 *  beside them: an imported lab's quiet Delete, a start button). */
function page(mode: Exclude<HeaderMode, "start" | "failed"> | null, { busy = false, operation = null as string | null, before = [] as ReactNode[] } = {}) {
  const actions =
    mode &&
    createElement(HeaderActions, {
      mode,
      state: state(operation),
      busy,
      acting: null,
      resetting: false,
      onAct: vi.fn(),
      onRemove: vi.fn(),
      onStop: vi.fn(() => Promise.resolve(null)),
      onLogin: vi.fn(() => Promise.resolve(true)),
    });
  render(createElement("main", null, createElement(Fragment, null, ...before, actions)));
}

/** A plain button of the page, as one the header shows beside its actions. */
const button = (label: string) => createElement("button", { key: label, type: "button" }, label);

afterEach(cleanup);

describe("the lab page's Delete", () => {
  it("is a running lab's, and the lab runs", async () => {
    page("running");
    expect(await end().getText()).toBe("Delete");
    expect(await labPageRunning(browser)).toBe(true);
  });

  it("is a parked lab's too, which doesn't run: it offers Resume beside it", async () => {
    page("parked");
    expect(await end().getText()).toBe("Delete");
    expect(await labPageRunning(browser)).toBe(false);
  });

  it("isn't running while an operation holds it, or once its own stop began", async () => {
    page("running", { busy: true });
    expect(await labPageRunning(browser)).toBe(false);
    cleanup();
    page("running", { operation: "stop" });
    expect(await end().isExisting()).toBe(false);
    expect(await labPageRunning(browser)).toBe(false);
  });

  it("is never an imported lab's quiet Delete beside its start", async () => {
    for (const start of ["Start lab", "Retry"]) {
      page(null, { before: [button("Delete"), button(start)] });
      expect(await end({ cleanUp: true }).isExisting()).toBe(false);
      expect(await labPageRunning(browser)).toBe(false);
      cleanup();
    }
    page("signIn", { before: [button("Delete")] });
    expect(await end().isExisting()).toBe(false);
  });

  it("is Stop & clean up where asked, for a run left half up, and that one isn't running", async () => {
    page("interrupted");
    expect(await end().isExisting()).toBe(false);
    expect(await end({ cleanUp: true }).getText()).toBe("Stop & clean up");
    expect(await labPageRunning(browser)).toBe(false);
  });
});
