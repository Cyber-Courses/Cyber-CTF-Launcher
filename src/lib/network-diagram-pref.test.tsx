// @vitest-environment jsdom
import { act, renderHook } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { useShowNetworkDiagram } from "@/lib/network-diagram-pref";

const KEY = "cyberctf.networkDiagram";

afterEach(() => {
  vi.restoreAllMocks();
  localStorage.clear();
});

describe("the network diagram preference", () => {
  it("shows the diagram until the player turns it off, and keeps the choice", () => {
    const { result } = renderHook(() => useShowNetworkDiagram());
    expect(result.current[0]).toBe(true);
    act(() => {
      result.current[1](false);
    });
    expect(result.current[0]).toBe(false);
    expect(localStorage.getItem(KEY)).toBe("hidden");
    act(() => {
      result.current[1](true);
    });
    expect(result.current[0]).toBe(true);
    expect(localStorage.getItem(KEY)).toBeNull();
  });

  it("follows a change made in another window", () => {
    const { result } = renderHook(() => useShowNetworkDiagram());
    act(() => {
      localStorage.setItem(KEY, "hidden");
      window.dispatchEvent(new StorageEvent("storage", { key: KEY, newValue: "hidden" }));
    });
    expect(result.current[0]).toBe(false);
  });

  it("keeps the choice for the session where storage refuses to save it", () => {
    vi.spyOn(Storage.prototype, "setItem").mockImplementation(() => {
      throw new Error("QuotaExceededError");
    });
    const { result } = renderHook(() => useShowNetworkDiagram());
    act(() => {
      result.current[1](false);
    });
    expect(result.current[0]).toBe(false);
    expect(localStorage.getItem(KEY)).toBeNull();
    // Another window's save replaces it.
    act(() => {
      window.dispatchEvent(new StorageEvent("storage", { key: KEY, newValue: null }));
    });
    expect(result.current[0]).toBe(true);
  });
});
