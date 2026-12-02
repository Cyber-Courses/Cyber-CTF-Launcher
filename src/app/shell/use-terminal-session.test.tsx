// @vitest-environment jsdom
import { renderHook } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";
import type { TermEvent } from "@/lib/tauri";
import { installTauri, stream } from "@/test/tauri";
import { flush } from "@/test/ui";
import { deferred } from "@/test/deferred";

// xterm draws on a canvas jsdom lacks: a stand-in that, like the real one, can't be written to
// once disposed.
const terms = vi.hoisted(() => [] as { writes: string[]; disposed: boolean; size: { cols: number; rows: number } }[]);
vi.mock("@xterm/xterm", () => ({
  Terminal: class {
    state = { writes: [] as string[], disposed: false, size: { cols: 80, rows: 24 } };
    get cols() {
      return this.state.size.cols;
    }
    get rows() {
      return this.state.size.rows;
    }
    constructor() {
      terms.push(this.state);
    }
    loadAddon() {}
    open() {}
    focus() {}
    onData = () => ({ dispose() {} });
    onResize = () => ({ dispose() {} });
    write(data: string) {
      if (this.state.disposed) throw new Error("write on a disposed terminal");
      this.state.writes.push(data);
    }
    dispose() {
      this.state.disposed = true;
    }
  },
}));
vi.mock("@xterm/addon-fit", () => ({
  FitAddon: class {
    fit() {}
  },
}));

const { useTerminalSession } = await import("@/app/shell/use-terminal-session");

describe("useTerminalSession", () => {
  it("drops the shell's output once its terminal is disposed (Reconnect, or the window closing)", async () => {
    let send: (e: TermEvent) => void = () => {};
    installTauri({
      terminal_open: (args) => {
        send = (e) => {
          stream(args, e);
        };
        return 7;
      },
      terminal_close: () => null,
    });
    const host = { current: document.createElement("div") };
    const setState = vi.fn();
    const { unmount } = renderHook(() => {
      useTerminalSession(host, { id: "lab", runtime: "DOCKER", attempt: 0 }, setState);
    });
    await flush();
    send({ kind: "data", data: "$ " });
    expect(terms[0].writes).toEqual(["$ "]);
    unmount();
    expect(() => {
      send({ kind: "data", data: "late output" });
    }).not.toThrow();
    send({ kind: "exit", code: 0 });
    expect(terms[0].writes).toEqual(["$ "]);
    expect(setState).not.toHaveBeenCalledWith({ kind: "ended", code: 0 });
  });
  // Regression: a resize while the session connected had no session to go to and was dropped, so
  // the shell kept the size it opened at.
  it("sends the terminal's size once the session opens when it changed while connecting", async () => {
    const opened = deferred<number>();
    const calls = installTauri({ terminal_open: () => opened.promise, terminal_resize: () => null, terminal_close: () => null });
    const host = { current: document.createElement("div") };
    renderHook(() => {
      useTerminalSession(host, { id: "lab", runtime: "DOCKER", attempt: 0 }, vi.fn());
    });
    await flush();
    const term = terms.at(-1);
    if (term) term.size = { cols: 132, rows: 40 };
    opened.resolve(7);
    await flush();
    expect(calls.find((c) => c.cmd === "terminal_open")?.args).toMatchObject({ cols: 80, rows: 24 });
    expect(calls.find((c) => c.cmd === "terminal_resize")?.args).toEqual({ session: 7, cols: 132, rows: 40 });
  });
});
