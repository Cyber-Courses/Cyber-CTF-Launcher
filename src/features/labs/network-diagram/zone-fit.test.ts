import type { Node } from "@xyflow/react";
import { describe, expect, it } from "vitest";
import type { Topology } from "@/features/labs/network-diagram/topology";
import { fitZones, laidZones, overlaps, settle } from "@/features/labs/network-diagram/zone-fit";

// A network's frame grows to keep a dragged machine inside, and never gets smaller than laid out.

const zone: Node = {
  id: "zone-lab",
  type: "zone",
  position: { x: 100, y: 50 },
  style: { width: 400, height: 200 },
  data: { label: "LAB", portW: 80, portE: 120 },
};
const bridge: Node = { id: "bridge-lab", type: "bridge", position: { x: 260, y: 30 }, style: { width: 80, height: 40 }, data: {} };
const machine = (id: string, x: number, y: number): Node => ({ id, type: "computer", position: { x, y }, measured: { width: 120, height: 80 }, data: {} });
const zones = [{ id: "zone-lab", members: ["bridge-lab", "m-web", "m-db"], data: { label: "LAB" } }] as Topology["zones"];
const laid = laidZones([zone]);

const frame = (nodes: Node[]) => {
  const z = nodes.find((n) => n.id === "zone-lab");
  return { ...z?.position, w: z?.style?.width, h: z?.style?.height };
};

describe("a network's frame", () => {
  it("stays as laid out while its machines are inside, the nodes untouched", () => {
    const nodes = [zone, bridge, machine("m-web", 140, 100), machine("m-db", 320, 100)];
    expect(fitZones(nodes, zones, laid)).toBe(nodes);
  });

  it("grows to hold a machine dragged past its right and bottom edges, with room around", () => {
    // Regression: the frame stayed where the layout drew it, a dragged machine half outside it.
    const nodes = [zone, bridge, machine("m-web", 140, 100), machine("m-db", 480, 220)];
    expect(frame(fitZones(nodes, zones, laid))).toEqual({ x: 100, y: 50, w: 518, h: 268 });
  });

  it("grows up and left too, its side ports keeping their height on the drawing", () => {
    const nodes = [zone, bridge, machine("m-web", 40, 10), machine("m-db", 320, 100)];
    const fitted = fitZones(nodes, zones, laid);
    expect(frame(fitted)).toEqual({ x: 22, y: -8, w: 478, h: 258 });
    // The top edge went up 58: the ports sit 58 further down from it.
    expect(fitted[0].data).toMatchObject({ portW: 138, portE: 178 });
  });

  it("comes back to its laid-out size once the machine is back inside, never smaller", () => {
    const out = fitZones([zone, bridge, machine("m-web", 140, 100), machine("m-db", 480, 220)], zones, laid);
    const back = fitZones([out[0], bridge, machine("m-web", 200, 120), machine("m-db", 210, 130)], zones, laid);
    expect(frame(back)).toEqual({ x: 100, y: 50, w: 400, h: 200 });
    expect(back[0].data).toMatchObject({ portW: 80, portE: 120 });
  });

  it("doesn't follow its bridge, which sits on its top edge, nor another network's machine", () => {
    const nodes = [zone, { ...bridge, position: { x: 900, y: 900 } }, machine("m-web", 140, 100), machine("m-other", 900, 900)];
    expect(fitZones(nodes, zones, laid)).toBe(nodes);
  });
});

// Two networks side by side, a pivot between them: the frames keep apart from each other and
// from the machines that aren't on them.
describe("several networks", () => {
  const next: Node = { id: "zone-dmz", type: "zone", position: { x: 700, y: 50 }, style: { width: 300, height: 200 }, data: { label: "DMZ" } };
  const pivot = machine("m-pivot", 540, 100);
  const two = [...zones, { id: "zone-dmz", members: ["bridge-dmz", "m-app"], data: { label: "DMZ" } }] as Topology["zones"];
  const laidTwo = laidZones([zone, next]);
  const at = (x: number, y: number, web = machine("m-web", 140, 100)) => [zone, next, bridge, web, machine("m-db", x, y), pivot, machine("m-app", 760, 100)];
  const placed = (nodes: Node[], id: string) => nodes.find((n) => n.id === id)?.position;

  it("reads true as laid out, and no longer with a frame over the pivot", () => {
    expect(overlaps(at(320, 100), two).size).toBe(0);
    expect([...overlaps(fitZones(at(420, 100), two, laidTwo), two)]).toEqual(["zone-lab|m-pivot"]);
  });

  it("lets a machine move while its frame stays clear of the others", () => {
    const moved = settle(at(320, 100), at(330, 240), two, laidTwo);
    expect(placed(moved, "m-db")).toEqual({ x: 330, y: 240 });
    expect(frame(moved)).toEqual({ x: 100, y: 50, w: 400, h: 288 });
  });

  it("stops a machine where its frame would reach the pivot, sliding along the side that fits", () => {
    // Dragged right and down at once: right would put the frame over the pivot, down fits.
    const moved = settle(at(320, 100), at(420, 240), two, laidTwo);
    expect(placed(moved, "m-db")).toEqual({ x: 320, y: 240 });
    expect(overlaps(moved, two).size).toBe(0);
  });

  it("leaves the machine where it was when no side fits", () => {
    const moved = settle(at(320, 100), at(420, 100), two, laidTwo);
    expect(placed(moved, "m-db")).toEqual({ x: 320, y: 100 });
    expect(frame(moved)).toEqual({ x: 100, y: 50, w: 400, h: 200 });
  });

  it("keeps a pivot out of a network it is only linked to", () => {
    const from = at(320, 100);
    const into = from.map((n) => (n.id === "m-pivot" ? { ...n, position: { x: 400, y: 100 } } : n));
    expect(placed(settle(from, into, two, laidTwo), "m-pivot")).toEqual({ x: 540, y: 100 });
  });

  it("lets a machine move beside a pivot the layout already put against its frame", () => {
    const crowded = at(320, 100).map((n) => (n.id === "m-pivot" ? { ...n, position: { x: 400, y: 100 } } : n));
    const moved = settle(
      crowded,
      crowded.map((n) => (n.id === "m-db" ? { ...n, position: { x: 330, y: 110 } } : n)),
      two,
      laidTwo,
    );
    expect(placed(moved, "m-db")).toEqual({ x: 330, y: 110 });
  });
});
