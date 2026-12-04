// @vitest-environment jsdom
import { act, render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, describe, expect, it, vi } from "vitest";
import { Toaster } from "@/components/ui/toaster";
import { TutorialOffer } from "@/features/tutorial/tutorial-offer";
import { bubblePlace } from "@/features/tutorial/tour-parts";
import { TUTORIAL_LAB, beginTutorial, setTutorial, useTutorial } from "@/features/tutorial/tutorial-store";
import { TutorialTour } from "@/features/tutorial/tutorial-tour";
import { deferred, type Deferred } from "@/test/deferred";
import { installTauri, rejects } from "@/test/tauri";
import { button, flush } from "@/test/ui";

// The tutorial: the offer of a first lab, its start, and the tour that follows the player through
// it (the attack box, the flag, how a lab ends).

// The first lab's start, as the core plays it: its log, then its end, when the test says.
const start = vi.hoisted(() => ({ run: null as null | ((onLog: (line: string) => void) => Promise<void>) }));
vi.mock("@/lib/tauri", async (original) => ({
  ...(await original<typeof import("@/lib/tauri")>()),
  tutorialStart: (onLog: (line: string) => void) => (start.run ? start.run(onLog) : Promise.resolve()),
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
  el.getBoundingClientRect = () => new DOMRect(left, top, 120, 32);
  document.body.append(el);
  return el;
}

/** What the tour's 200 ms look at the page finds, drawn. */
const looked = () => flush(260);

function Stage() {
  return <output>{useTutorial().stage}</output>;
}

afterEach(() => {
  start.run = null;
  document.querySelectorAll("[data-tour]").forEach((el) => {
    el.remove();
  });
});

describe("the tutorial's offer on Home", () => {
  it("offers the first lab until it is turned down", async () => {
    installTauri();
    render(<TutorialOffer dockerReady onOpenLab={() => {}} />);
    expect(screen.getByText("Do your first lab")).toBeTruthy();
    await userEvent.click(button(/Not now/));
    expect(screen.queryByText("Do your first lab")).toBeNull();
    expect(localStorage.getItem(KEY)).toBe("dismissed");
  });

  it("waits for Docker: the lab runs in containers", () => {
    installTauri();
    const { rerender } = render(<TutorialOffer dockerReady={false} onOpenLab={() => {}} />);
    expect(screen.getByText(/Set up Docker first/)).toBeTruthy();
    expect(button(/Start the tutorial/).hasAttribute("disabled")).toBe(true);
    // While the machine is still checked, it isn't offered as startable either.
    rerender(<TutorialOffer dockerReady={null} onOpenLab={() => {}} />);
    expect(button(/Start the tutorial/).hasAttribute("disabled")).toBe(true);
  });

  it("starts the first lab, shows its progress, then opens its page for the tour", async () => {
    installTauri({ imported_labs: () => [] });
    const held = heldStart();
    const open = vi.fn();
    render(
      <>
        <TutorialOffer dockerReady onOpenLab={open} />
        <TutorialTour onOpenLab={open} />
      </>,
    );
    await userEvent.click(button(/Start the tutorial/));
    // The offer gives way to the tour's first bubble.
    expect(screen.queryByText("Do your first lab")).toBeNull();
    expect(screen.getByRole("dialog", { name: "Starting your first lab" }).textContent).toContain("Getting ready…");
    held.log(" Container first-lab-web-1 Started");
    expect(screen.getByRole("dialog").textContent).toContain("Container first-lab-web-1 Started");
    // A second start while one runs starts nothing.
    await act(() => beginTutorial(open));
    expect(open).not.toHaveBeenCalled();
    await act(async () => {
      held.done.resolve();
      await Promise.resolve();
    });
    await flush();
    expect(open).toHaveBeenCalledTimes(1);
    expect(localStorage.getItem(KEY)).toBe("lab");
    expect(TUTORIAL_LAB).toBe("local-first-lab");
  });

  it("says a start that failed, and offers the tutorial again", async () => {
    installTauri();
    start.run = () => Promise.reject(new Error("docker isn't running"));
    const open = vi.fn();
    render(
      <>
        <TutorialOffer dockerReady onOpenLab={open} />
        <Toaster />
      </>,
    );
    await userEvent.click(button(/Start the tutorial/));
    await flush();
    const said = screen
      .getAllByRole("alert")
      .map((a) => a.textContent)
      .join("\n");
    expect(said).toContain("The first lab couldn’t start");
    expect(said).toContain("docker isn't running");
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

describe("the tour", () => {
  it("shows nothing before the tutorial starts or after it ends", () => {
    const { container, rerender } = render(<TutorialTour onOpenLab={() => {}} />);
    expect(container.textContent).toBe("");
    act(() => {
      setTutorial("done");
    });
    rerender(<TutorialTour onOpenLab={() => {}} />);
    expect(screen.queryByRole("dialog")).toBeNull();
  });

  it("sends the player to the lab's page while the attack box isn't on screen", async () => {
    setTutorial("lab");
    const open = vi.fn();
    render(<TutorialTour onOpenLab={open} />);
    expect(screen.getByRole("dialog", { name: "Your first lab is up" })).toBeTruthy();
    expect(screen.queryByTestId("tour-spotlight")).toBeNull();
    await userEvent.click(button(/Open the lab/));
    expect(open).toHaveBeenCalledTimes(1);
  });

  it("lights Start attack box while the box doesn't run, then its shell, and moves on when it opens", async () => {
    setTutorial("lab");
    render(<TutorialTour onOpenLab={() => {}} />);
    const startBox = mark("attack-start");
    await looked();
    expect(screen.getByRole("dialog", { name: "Start the attack box" })).toBeTruthy();
    const light = screen.getByTestId("tour-spotlight");
    expect(light.style.left).toBe("594px");
    expect(light.style.width).toBe("132px");
    // Clicking it is the page's own business: the tour stays where it is.
    await userEvent.click(startBox);
    expect(localStorage.getItem(KEY)).toBe("lab");
    // The box runs: its shell is preferred over a Start button still on the page.
    const shell = mark("attack-shell", { top: 200 });
    await looked();
    expect(screen.getByRole("dialog", { name: "Open the attack box" })).toBeTruthy();
    await userEvent.click(shell);
    expect(localStorage.getItem(KEY)).toBe("flag");
    expect(screen.getByRole("dialog", { name: "Read the flag" })).toBeTruthy();
  });

  it("gives the command, refuses a wrong flag and accepts the lab's", async () => {
    const calls = installTauri({ tutorial_check: (args) => args?.answer === "CTF{my-first-lab}" });
    setTutorial("flag");
    render(<TutorialTour onOpenLab={() => {}} />);
    expect(screen.getByRole("dialog").textContent).toContain("curl http://web");
    expect(button(/Check/).hasAttribute("disabled")).toBe(true);
    const field = screen.getByRole("textbox", { name: "Flag" });
    await userEvent.type(field, "CTF{{nope}{enter}");
    await flush();
    expect(screen.getByRole("alert").textContent).toContain("Not that one");
    // Typing again takes the refusal away.
    await userEvent.type(field, "x");
    expect(screen.queryByRole("alert")).toBeNull();
    await userEvent.clear(field);
    await userEvent.type(field, "CTF{{my-first-lab}");
    await userEvent.click(button(/Check/));
    await flush();
    expect(calls.filter((c) => c.cmd === "tutorial_check")).toHaveLength(2);
    expect(localStorage.getItem(KEY)).toBe("end");
    expect(screen.getByRole("dialog", { name: "Well done" })).toBeTruthy();
  });

  it("says a flag that couldn't be checked", async () => {
    installTauri({ tutorial_check: rejects({ code: "other", message: "the core is gone" }) });
    setTutorial("flag");
    render(
      <>
        <TutorialTour onOpenLab={() => {}} />
        <Toaster />
      </>,
    );
    await userEvent.type(screen.getByRole("textbox", { name: "Flag" }), "CTF{{x}{enter}");
    await flush();
    expect(
      screen
        .getAllByRole("alert")
        .map((a) => a.textContent)
        .join("\n"),
    ).toContain("The flag couldn’t be checked");
    expect(localStorage.getItem(KEY)).toBe("flag");
  });

  it("ends on how a lab ends, Pause and Delete lit together when the page shows them", async () => {
    setTutorial("end");
    render(<TutorialTour onOpenLab={() => {}} />);
    expect(screen.getByRole("dialog", { name: "Well done" }).textContent).toContain("Pause keeps it for later");
    expect(screen.queryByTestId("tour-spotlight")).toBeNull();
    mark("lab-end", { left: 200, top: 150 });
    mark("lab-end", { left: 340, top: 150 });
    // An element that isn't drawn (a hidden panel's) is no target.
    const hidden = document.createElement("button");
    hidden.dataset.tour = "lab-end";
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
    render(<TutorialTour onOpenLab={() => {}} />);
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
  it("stays inside the window", () => {
    expect(bubblePlace({ top: 100, left: 0, width: 40, height: 30 }, win).left).toBe(12);
    expect(bubblePlace({ top: 100, left: 960, width: 40, height: 30 }, win).left).toBe(668);
  });
});
