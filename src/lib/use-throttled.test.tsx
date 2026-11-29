// @vitest-environment jsdom
import { act, renderHook } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { useThrottled } from "@/lib/use-throttled";

describe("useThrottled", () => {
  beforeEach(() => {
    vi.useFakeTimers();
  });
  afterEach(() => {
    vi.useRealTimers();
  });

  it("shows the first value at once, then at most one change per interval, the latest last", () => {
    const { result, rerender } = renderHook(({ v }) => useThrottled(v, 1000), { initialProps: { v: "a" } });
    expect(result.current).toBe("a");
    // A download's progress, many times a second: none of it shows before the interval is up.
    rerender({ v: "b" });
    rerender({ v: "c" });
    act(() => {
      vi.advanceTimersByTime(500);
    });
    rerender({ v: "d" });
    expect(result.current).toBe("a");
    act(() => {
      vi.advanceTimersByTime(600);
    });
    expect(result.current).toBe("d");
  });

  it("shows a change at once after a quiet interval", () => {
    const { result, rerender } = renderHook(({ v }) => useThrottled(v, 1000), { initialProps: { v: 1 } });
    act(() => {
      vi.advanceTimersByTime(2000);
    });
    rerender({ v: 2 });
    act(() => {
      vi.advanceTimersByTime(0);
    });
    expect(result.current).toBe(2);
  });
});
