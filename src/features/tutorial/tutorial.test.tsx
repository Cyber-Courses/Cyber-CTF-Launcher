// @vitest-environment jsdom
import { act, render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeAll, describe, expect, it, vi } from "vitest";
import { Toaster } from "@/components/ui/toaster";
import { TutorialOffer } from "@/features/labs/first-lab/tutorial-offer";
import { bubblePlace } from "@/features/tutorial/tour-parts";
import { TutorialObjectives, TutorialStart } from "@/features/labs/first-lab/first-lab-parts";
import { TUTORIAL_LAB, setTutorial, startTutorialLab, useTutorial } from "@/features/labs/first-lab/tutorial-store";
import { TutorialTour } from "@/features/tutorial/tutorial-tour";
import { deferred, type Deferred } from "@/test/deferred";
import { installTauri, rejects } from "@/test/tauri";
import { button, flush } from "@/test/ui";

// The tutorial: the offer of a first lab, and the tour that follows the player through it (its
// row in Labs, its Start, its page's parts, the attack box, the flag, how a lab ends).

// The first lab's start, as the core plays it: its log, then its end, when the test says.
const start = vi.hoisted(() => ({ run: null as null | ((onLog: (line: string) => void) => Promise<void>), asked: 0 }));
vi.mock("@/lib/tauri", async (original) => ({
  ...(await original<typeof import("@/lib/tauri")>()),
  tutorialStart: (onLog: (line: string) => void) => {
    start.asked += 1;
    return start.run ? start.run(onLog) : Promise.resolve();
  },
}));

const KEY = "cyberctf.tutorial";

/** A start the test ends: `log` says a line, `done` ends it. */
function heldStart() {
  const done: Deferred<void> = deferred();
  let say: (line: string) => void = () => {};
  start.run = (onLog) => {
    say = onLog;
    return done.promise;
  };
  const log = (line: string) => {
    act(() => {
      say(line);
    });
  };
  return { done, log };
}

/** Draws the elements marked `name` as a box at (`left`, `top`), as a laid-out page has them. */
function mark(name: string, { left = 600, top = 100 } = {}) {
  const el = document.createElement("button");
  el.dataset.tour = name;
  el.dataset.marked = "";
  el.getBoundingClientRect = () => new DOMRect(left, top, 120, 32);
  document.body.append(el);
  return el;
}

/** What the tour's 200 ms look at the page finds, drawn. */
const looked = () => flush(260);

function Stage() {
  return <output>{useTutorial().stage}</output>;
}

/** A tour with nowhere to go. */
const tour = (ways: Partial<{ onOpenLab: () => void; onOpenLabs: () => void }> = {}) => (
  <TutorialTour onOpenLab={ways.onOpenLab ?? (() => {})} onOpenLabs={ways.onOpenLabs ?? (() => {})} />
);

const ROW = `row-${TUTORIAL_LAB}`;
const CHALLENGES = [{ key: "flag", title: "Read the flag", prompt: "Ask web for its page.", optional: false, points: null, hintCount: 1, steps: [] }];
const alerts = () =>
  screen
    .getAllByRole("alert")
    .map((a) => a.textContent)
    .join("\n");

beforeAll(() => {
  // jsdom lays nothing out: bringing a target into view is the browser's.
  Element.prototype.scrollIntoView = () => {};
});

afterEach(() => {
  start.run = null;
  start.asked = 0;
  document.querySelectorAll("[data-marked]").forEach((el) => {
    el.remove();
  });
});

describe("the tutorial's offer, on Home and above the Labs list", () => {
  it("offers the first lab until it is turned down", async () => {
    installTauri();
    render(<TutorialOffer dockerReady onOpenLabs={() => {}} />);
    expect(screen.getByText("Do your first lab")).toBeTruthy();
    await userEvent.click(button(/Not now/));
    expect(screen.queryByText("Do your first lab")).toBeNull();
    expect(localStorage.getItem(KEY)).toBe("dismissed");
  });

  it("waits for Docker: the lab runs in containers", () => {
    installTauri();
    const { rerender } = render(<TutorialOffer dockerReady={false} onOpenLabs={() => {}} />);
    expect(screen.getByText(/Set up Docker first/)).toBeTruthy();
    expect(button(/Start the tutorial/).hasAttribute("disabled")).toBe(true);
    // While the machine is still checked, it isn't offered as startable either.
    rerender(<TutorialOffer dockerReady={null} onOpenLabs={() => {}} />);
    expect(button(/Start the tutorial/).hasAttribute("disabled")).toBe(true);
  });

  it("puts the first lab in the Labs list, not started, and opens that list for the tour", async () => {
    const calls = installTauri({ tutorial_prepare: () => null, imported_labs: () => [] });
    const open = vi.fn();
    render(<TutorialOffer dockerReady onOpenLabs={open} />);
    await userEvent.click(button(/Start the tutorial/));
    await flush();
    const asked = calls.map((c) => c.cmd);
    expect(asked.indexOf("tutorial_prepare")).toBeGreaterThanOrEqual(0);
    // The list is read again once the lab is in it.
    expect(asked.lastIndexOf("imported_labs")).toBeGreaterThan(asked.indexOf("tutorial_prepare"));
    expect(start.asked).toBe(0);
    expect(open).toHaveBeenCalledTimes(1);
    expect(localStorage.getItem(KEY)).toBe("labs");
    expect(screen.queryByText("Do your first lab")).toBeNull();
    expect(TUTORIAL_LAB).toBe("local-first-lab");
  });

  it("says a lab that couldn't be put there, and offers the tutorial again", async () => {
    installTauri({ tutorial_prepare: rejects({ code: "other", message: "the disk is full" }) });
    const open = vi.fn();
    render(
      <>
        <TutorialOffer dockerReady onOpenLabs={open} />
        <Toaster />
      </>,
    );
    await userEvent.click(button(/Start the tutorial/));
    await flush();
    expect(alerts()).toContain("The tutorial couldn’t be set up");
    expect(alerts()).toContain("the disk is full");
    expect(open).not.toHaveBeenCalled();
    expect(button(/Start the tutorial/)).toBeTruthy();
  });
});

describe("where the tutorial is", () => {
  it("is kept on this computer, and follows another window's change", () => {
    render(<Stage />);
    expect(screen.getByRole("status").textContent).toBe("idle");
    act(() => {
      setTutorial("flag");
    });
    expect(screen.getByRole("status").textContent).toBe("flag");
    act(() => {
      localStorage.setItem(KEY, "done");
      window.dispatchEvent(new StorageEvent("storage", { key: KEY }));
      // Another key's change is none of its business.
      window.dispatchEvent(new StorageEvent("storage", { key: "cyberctf.other" }));
    });
    expect(screen.getByRole("status").textContent).toBe("done");
  });

  it("reads a value it doesn't know as never started, and no storage as not offered", () => {
    localStorage.setItem(KEY, "step-from-a-later-version");
    const { unmount } = render(<Stage />);
    expect(screen.getByRole("status").textContent).toBe("idle");
    unmount();
    const read = vi.spyOn(Storage.prototype, "getItem").mockImplementation(() => {
      throw new Error("blocked");
    });
    render(<Stage />);
    expect(screen.getByRole("status").textContent).toBe("dismissed");
    read.mockRestore();
  });
});

describe("the tour's way to the lab", () => {
  it("shows nothing before the tutorial starts or after it ends", () => {
    const { container, rerender } = render(tour());
    expect(container.textContent).toBe("");
    act(() => {
      setTutorial("done");
    });
    rerender(tour());
    expect(screen.queryByRole("dialog")).toBeNull();
  });

  it("begins on the Labs list: the first lab's row lit, and a click on it opens the next step", async () => {
    setTutorial("labs");
    const onOpenLabs = vi.fn();
    render(tour({ onOpenLabs }));
    // Elsewhere than on the list: the way to it.
    expect(screen.getByRole("dialog", { name: "Your labs are here" })).toBeTruthy();
    expect(screen.queryByTestId("tour-spotlight")).toBeNull();
    await userEvent.click(button(/Go to Labs/));
    expect(onOpenLabs).toHaveBeenCalledTimes(1);
    const row = mark(ROW, { left: 200, top: 150 });
    await looked();
    expect(screen.getByTestId("tour-spotlight").style.left).toBe("194px");
    expect(screen.queryByRole("button", { name: /Go to Labs/ })).toBeNull();
    await userEvent.click(row);
    expect(localStorage.getItem(KEY)).toBe("start");
    expect(screen.getByRole("dialog", { name: "Start the lab" })).toBeTruthy();
  });

  it("lights the lab's Start, with the way to its page from anywhere else", async () => {
    setTutorial("start");
    const onOpenLab = vi.fn();
    render(tour({ onOpenLab }));
    await userEvent.click(button(/Open the lab/));
    expect(onOpenLab).toHaveBeenCalledTimes(1);
    mark("tutorial-start");
    await looked();
    expect(screen.getByTestId("tour-spotlight")).toBeTruthy();
    expect(localStorage.getItem(KEY)).toBe("start");
  });

  it("moves on when the lab is found already up on its page", async () => {
    setTutorial("start");
    render(tour());
    // Another lab's page has Pause and Delete too: not the first lab's.
    mark("lab-end");
    await looked();
    expect(localStorage.getItem(KEY)).toBe("start");
    mark("tutorial-objectives", { top: 300 });
    await looked();
    expect(localStorage.getItem(KEY)).toBe("diagram");
  });
});

describe("the first lab's Start", () => {
  it("starts the lab, the tour beside its steps with the deploy's last line, then tours its page", async () => {
    installTauri({ imported_labs: () => [] });
    setTutorial("start");
    const held = heldStart();
    render(
      <>
        <TutorialStart />
        {tour()}
      </>,
    );
    await userEvent.click(button(/Start lab/));
    expect(button(/Start lab/).hasAttribute("disabled")).toBe(true);
    expect(screen.getByRole("dialog", { name: "Starting your first lab" }).textContent).toContain("Getting ready…");
    held.log(" Container first-lab-web-1 Started");
    expect(screen.getByRole("dialog").textContent).toContain("Container first-lab-web-1 Started");
    mark("deploy");
    await looked();
    expect(screen.getByTestId("tour-spotlight")).toBeTruthy();
    // A second start while one runs starts nothing.
    await act(() => startTutorialLab());
    expect(start.asked).toBe(1);
    await act(async () => {
      held.done.resolve();
      await Promise.resolve();
    });
    await flush();
    expect(localStorage.getItem(KEY)).toBe("diagram");
    expect(screen.getByRole("dialog", { name: "The lab’s network" })).toBeTruthy();
    expect(button(/Start lab/).hasAttribute("disabled")).toBe(false);
  });

  it("says a start that failed, the tour still at the Start", async () => {
    installTauri();
    setTutorial("start");
    start.run = () => Promise.reject(new Error("docker isn't running"));
    render(
      <>
        <TutorialStart />
        {tour()}
        <Toaster />
      </>,
    );
    await userEvent.click(button(/Start lab/));
    await flush();
    expect(alerts()).toContain("The first lab couldn’t start");
    expect(alerts()).toContain("docker isn't running");
    expect(localStorage.getItem(KEY)).toBe("start");
    expect(button(/Start lab/).hasAttribute("disabled")).toBe(false);
  });

  it("starts the lab again later without bringing the tour back", async () => {
    installTauri({ imported_labs: () => [] });
    setTutorial("dismissed");
    const held = heldStart();
    render(
      <>
        <TutorialStart />
        {tour()}
      </>,
    );
    await userEvent.click(button(/Start lab/));
    expect(screen.queryByRole("dialog")).toBeNull();
    await act(async () => {
      held.done.resolve();
      await Promise.resolve();
    });
    await flush();
    expect(localStorage.getItem(KEY)).toBe("dismissed");
    expect(screen.queryByRole("dialog")).toBeNull();
  });
});

describe("the tour of the lab's page", () => {
  it("shows the network, then the attack box, each lit with its Next", async () => {
    setTutorial("diagram");
    const onOpenLab = vi.fn();
    render(tour({ onOpenLab }));
    expect(screen.getByRole("dialog", { name: "The lab’s network" }).textContent).toContain("no internet");
    // Not on the lab's page: the way back to it, and Next all the same.
    await userEvent.click(button(/Open the lab/));
    expect(onOpenLab).toHaveBeenCalledTimes(1);
    mark("lab-network");
    await looked();
    expect(screen.getByTestId("tour-spotlight")).toBeTruthy();
    expect(screen.queryByRole("button", { name: /Open the lab/ })).toBeNull();
    await userEvent.click(button(/Next/));
    expect(localStorage.getItem(KEY)).toBe("box");
    expect(screen.getByRole("dialog", { name: "The attack box" })).toBeTruthy();
    await userEvent.click(button(/Next/));
    expect(localStorage.getItem(KEY)).toBe("shell");
  });

  it("lights Start attack box while the box doesn't run, then its shell, and moves on when it opens", async () => {
    setTutorial("shell");
    render(tour());
    expect(screen.getByRole("dialog", { name: "Open the attack box" })).toBeTruthy();
    const startBox = mark("attack-start");
    await looked();
    expect(screen.getByRole("dialog", { name: "Start the attack box" })).toBeTruthy();
    const light = screen.getByTestId("tour-spotlight");
    expect(light.style.left).toBe("594px");
    expect(light.style.width).toBe("132px");
    // Clicking it is the page's own business: the tour stays where it is.
    await userEvent.click(startBox);
    expect(localStorage.getItem(KEY)).toBe("shell");
    // The box runs: its shell is preferred over a Start button still on the page.
    const shell = mark("attack-shell", { top: 200 });
    await looked();
    expect(screen.getByRole("dialog", { name: "Open the attack box" })).toBeTruthy();
    await userEvent.click(shell);
    expect(localStorage.getItem(KEY)).toBe("flag");
    expect(screen.getByRole("dialog", { name: "Read the flag" })).toBeTruthy();
  });

  it("gives the command, and the lab's objective takes the flag: a wrong one refused, the right one moves on", async () => {
    const calls = installTauri({ tutorial_check: (args) => args?.answer === "CTF{my-first-lab}" });
    setTutorial("flag");
    render(
      <>
        <TutorialObjectives challenges={CHALLENGES} />
        {tour()}
      </>,
    );
    expect(screen.getByRole("dialog", { name: "Read the flag" }).textContent).toContain("curl http://web");
    expect(screen.getByText("Ask web for its page.")).toBeTruthy();
    const field = screen.getByRole("textbox", { name: "Answer for Read the flag" });
    await userEvent.type(field, "CTF{{nope}{enter}");
    await flush();
    expect(screen.getByRole("status").textContent).toContain("Not quite");
    expect(localStorage.getItem(KEY)).toBe("flag");
    await userEvent.clear(field);
    await userEvent.type(field, "CTF{{my-first-lab}{enter}");
    await flush();
    expect(calls.filter((c) => c.cmd === "tutorial_check")).toHaveLength(2);
    expect(localStorage.getItem(KEY)).toBe("deployment");
    expect(screen.getByRole("status").textContent).toContain("Correct. That completes the lab.");
    expect(screen.queryByRole("textbox")).toBeNull();
    expect(screen.getByRole("dialog", { name: "How it was deployed" })).toBeTruthy();
    await userEvent.click(button(/Next/));
    expect(localStorage.getItem(KEY)).toBe("end");
  });

  it("takes a flag found before the tour asks for it, and doesn't ask again", async () => {
    installTauri({ tutorial_check: () => true });
    setTutorial("box");
    render(<TutorialObjectives challenges={CHALLENGES} />);
    await userEvent.type(screen.getByRole("textbox"), "CTF{{my-first-lab}{enter}");
    await flush();
    expect(localStorage.getItem(KEY)).toBe("deployment");
  });

  it("checks the flag outside the tour too, which stays ended", async () => {
    installTauri({ tutorial_check: () => true });
    setTutorial("dismissed");
    const { unmount } = render(<TutorialObjectives challenges={CHALLENGES} />);
    await userEvent.type(screen.getByRole("textbox"), "CTF{{my-first-lab}{enter}");
    await flush();
    expect(localStorage.getItem(KEY)).toBe("dismissed");
    expect(screen.queryByRole("textbox")).toBeNull();
    unmount();
    // Once the tutorial is done, the objective reads as solved.
    setTutorial("done");
    render(<TutorialObjectives challenges={[{ ...CHALLENGES[0], prompt: null }]} />);
    expect(screen.getByText("Solved")).toBeTruthy();
  });

  it("says a flag that couldn't be checked", async () => {
    installTauri({ tutorial_check: rejects({ code: "other", message: "the core is gone" }) });
    setTutorial("flag");
    render(<TutorialObjectives challenges={CHALLENGES} />);
    await userEvent.type(screen.getByRole("textbox"), "CTF{{x}{enter}");
    await flush();
    expect(screen.getByRole("status").textContent).toContain("Couldn't check the answer");
    expect(localStorage.getItem(KEY)).toBe("flag");
  });

  it("ends on how a lab ends, Pause and Delete lit together when the page shows them", async () => {
    setTutorial("end");
    render(tour());
    expect(screen.getByRole("dialog", { name: "Well done" }).textContent).toContain("Pause keeps it for later");
    expect(screen.queryByTestId("tour-spotlight")).toBeNull();
    mark("lab-end", { left: 200, top: 150 });
    mark("lab-end", { left: 340, top: 150 });
    // An element that isn't drawn (a hidden panel's) is no target.
    const hidden = document.createElement("button");
    hidden.dataset.tour = "lab-end";
    hidden.dataset.marked = "";
    document.body.append(hidden);
    await looked();
    const light = screen.getByTestId("tour-spotlight");
    expect(light.style.left).toBe("194px");
    expect(light.style.width).toBe("272px");
    await userEvent.click(button(/Finish/));
    expect(localStorage.getItem(KEY)).toBe("done");
    expect(screen.queryByRole("dialog")).toBeNull();
  });

  it("can be skipped at any step", async () => {
    setTutorial("end");
    render(tour());
    await userEvent.click(button(/Skip tutorial/));
    expect(localStorage.getItem(KEY)).toBe("dismissed");
    expect(screen.queryByRole("dialog")).toBeNull();
  });
});

describe("where the tour's bubble goes", () => {
  const win = { width: 1000, height: 700 };
  it("goes under its target when there is room, above it otherwise", () => {
    expect(bubblePlace({ top: 100, left: 400, width: 100, height: 30 }, win)).toEqual({ left: 290, top: 148 });
    expect(bubblePlace({ top: 600, left: 400, width: 100, height: 30 }, win)).toEqual({ left: 290, bottom: 118 });
  });
  it("docks when its target leaves room on neither side (a panel as tall as the window)", () => {
    expect(bubblePlace({ top: 80, left: 300, width: 600, height: 560 }, win)).toBeUndefined();
  });
  it("stays inside the window", () => {
    expect(bubblePlace({ top: 100, left: 0, width: 40, height: 30 }, win)?.left).toBe(12);
    expect(bubblePlace({ top: 100, left: 960, width: 40, height: 30 }, win)?.left).toBe(668);
  });
});
