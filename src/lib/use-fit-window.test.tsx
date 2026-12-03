// @vitest-environment jsdom
import { render } from "@testing-library/react";
import { useRef } from "react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

const setSize = vi.fn((size: { width: number; height: number }) => Promise.resolve(size));
vi.mock("@tauri-apps/api/window", () => ({
  getCurrentWindow: () => ({ setSize }),
  LogicalSize: class {
    constructor(
      public width: number,
      public height: number,
    ) {}
  },
}));
let inApp = true;
vi.mock("@tauri-apps/api/core", () => ({ isTauri: () => inApp }));

const { useFitWindow } = await import("@/lib/use-fit-window");

// The observer the hook watches with, run by hand: jsdom lays nothing out.
let observed: () => void = () => {};
class Observer {
  constructor(cb: () => void) {
    observed = cb;
  }
  observe() {}
  disconnect() {}
}

function Fitted({ height, width }: { height: number; width?: number }) {
  const ref = useRef<HTMLElement>(null);
  useFitWindow(ref, { width });
  return (
    <div
      ref={(d) => {
        if (d) Object.defineProperty(d, "clientHeight", { value: 876, configurable: true });
      }}
    >
      <main
        ref={(m) => {
          ref.current = m;
          if (m) Object.defineProperty(m, "offsetHeight", { value: height, configurable: true });
        }}
      />
    </div>
  );
}

describe("useFitWindow", () => {
  beforeEach(() => {
    vi.stubGlobal("ResizeObserver", Observer);
    vi.stubGlobal("innerHeight", 920);
    vi.stubGlobal("innerWidth", 760);
    vi.stubGlobal("screen", { availHeight: 1080, availWidth: 1920 });
    inApp = true;
  });
  afterEach(() => {
    vi.unstubAllGlobals();
    setSize.mockClear();
  });

  it("makes the window as tall as its content and its bar, then gives the height back", () => {
    const { unmount } = render(<Fitted height={420} />);
    observed();
    // 420 of content, and the 44 of the window's bar (920 - 876).
    expect(setSize).toHaveBeenLastCalledWith(expect.objectContaining({ width: 760, height: 464 }));
    unmount();
    expect(setSize).toHaveBeenLastCalledWith(expect.objectContaining({ height: 920 }));
  });

  it("widens the window when asked, up to the screen, and gives the width back", () => {
    const { unmount } = render(<Fitted height={420} width={1040} />);
    observed();
    expect(setSize).toHaveBeenLastCalledWith(expect.objectContaining({ width: 1040, height: 464 }));
    unmount();
    expect(setSize).toHaveBeenLastCalledWith(expect.objectContaining({ width: 760, height: 920 }));
    vi.stubGlobal("screen", { availHeight: 1080, availWidth: 1000 });
    render(<Fitted height={420} width={1040} />);
    observed();
    expect(setSize).toHaveBeenLastCalledWith(expect.objectContaining({ width: 920 }));
  });

  it("leaves a window that already fits alone", () => {
    render(<Fitted height={876} />);
    observed();
    expect(setSize).not.toHaveBeenCalled();
  });

  it("does nothing outside the app", () => {
    inApp = false;
    const { unmount } = render(<Fitted height={420} />);
    observed();
    unmount();
    expect(setSize).not.toHaveBeenCalled();
  });
});
