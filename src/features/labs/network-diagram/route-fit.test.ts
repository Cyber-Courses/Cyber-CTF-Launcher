import { describe, expect, it } from "vitest";
import { fitRoute } from "@/features/labs/network-diagram/route-fit";

// A link's route once its ends are on their handles: laid out, and after a machine was dragged.

/** Down from the bridge, along the network's line at y=50, down into a machine. */
const ROUTE = [
  { x: 0, y: 0 },
  { x: 0, y: 50 },
  { x: 200, y: 50 },
  { x: 200, y: 100 },
];

describe("fitRoute", () => {
  it("keeps the network's line on its level when the machine is dragged down and aside", () => {
    // Regression: a dragged machine's link was drawn anew, its horizontal run halfway down to the
    // machine, off the level the other machines' links run on.
    expect(fitRoute(ROUTE, { x: 0, y: 0 }, { x: 320, y: 180 })).toEqual([
      { x: 0, y: 0 },
      { x: 0, y: 50 },
      { x: 320, y: 50 },
      { x: 320, y: 180 },
    ]);
  });

  it("moves the bend next to a sideways end up or down with it", () => {
    const sideways = [
      { x: 0, y: 10 },
      { x: 40, y: 10 },
      { x: 40, y: 90 },
      { x: 80, y: 90 },
    ];
    expect(fitRoute(sideways, { x: 0, y: 30 }, { x: 80, y: 90 })?.slice(0, 2)).toEqual([
      { x: 0, y: 30 },
      { x: 40, y: 30 },
    ]);
  });

  it("gives up once the machine is dragged above the line it hangs from", () => {
    expect(fitRoute(ROUTE, { x: 0, y: 0 }, { x: 200, y: 20 })).toBeNull();
  });

  it("keeps a straight link only where it was laid out", () => {
    const straight = [
      { x: 1, y: 1 },
      { x: 1, y: 99 },
    ];
    expect(fitRoute(straight, { x: 0, y: 0 }, { x: 0, y: 100 })).toEqual([
      { x: 0, y: 0 },
      { x: 0, y: 100 },
    ]);
    expect(fitRoute(straight, { x: 0, y: 0 }, { x: 60, y: 100 })).toBeNull();
    expect(fitRoute(straight, { x: 60, y: 0 }, { x: 0, y: 100 })).toBeNull();
  });

  it("has nothing to keep of a route without two points", () => {
    expect(fitRoute([{ x: 0, y: 0 }], { x: 0, y: 0 }, { x: 1, y: 1 })).toBeNull();
  });
});
