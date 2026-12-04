import { describe, expect, it } from "vitest";
import type { Node } from "@xyflow/react";
import { grownBounds, roomToMove } from "@/features/labs/network-diagram/drag-room";
import { PAD } from "@/features/labs/network-diagram/zone-fit";

const bounds = { x: 0, y: 0, w: 400, h: 300, docked: true };
const card = (x: number, y: number): Node => ({ id: "web", type: "computer", position: { x, y }, data: {}, measured: { width: 100, height: 80 } });

describe("a machine's room to move", () => {
  it("is what the card shows beside the drawing, down to the drawing's own bottom", () => {
    // An 800px card showing a 400px drawing at zoom 1, centred: 200px spare on each side.
    const [[left, top], [right, bottom]] = roomToMove(bounds, { x: 200, y: 26, zoom: 1 }, 800, 326);
    expect([left, right]).toEqual([-200 + PAD, 600 - PAD]);
    expect([top, bottom]).toEqual([PAD, 300 - PAD]);
  });

  it("is the drawing alone once the picture is small", () => {
    const [[left], [right]] = roomToMove(bounds, { x: 200, y: 26, zoom: 0.4 }, 800, 326);
    expect([left, right]).toEqual([PAD, 400 - PAD]);
  });
});

describe("the drawing once machines were moved", () => {
  it("is the same while every machine stays inside it", () => {
    expect(grownBounds(bounds, [card(50, 50)])).toBe(bounds);
  });

  it("reaches a machine dropped to its left or right, and stays docked", () => {
    expect(grownBounds(bounds, [card(-120, 50)])).toEqual({ x: -120, y: 0, w: 520, h: 300, docked: true });
    expect(grownBounds(bounds, [card(380, 50)])).toEqual({ x: 0, y: 0, w: 480, h: 300, docked: true });
  });
});
