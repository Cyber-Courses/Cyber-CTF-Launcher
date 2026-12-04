import { useCallback, useMemo } from "react";
import type { Node, NodeChangeset } from "@xyflow/react";
import type { Topology } from "@/features/labs/network-diagram/topology";

// A network's frame follows its machines. The layout frames each network around its members
// once (frame.ts); a machine can then be dragged, and its network's frame grows to keep it
// inside: the frame says "these machines are on this network", wherever they are put. With
// several networks, a frame never grows over another one or over a machine that isn't on it.

/** Room kept between a dragged machine and the edge of its network's frame. */
export const PAD = 18;

type Box = { x: number; y: number; w: number; h: number };

/** A network's frame as the layout drew it, with where its side ports sit down from its top. */
export type LaidZone = Box & { portW?: number; portE?: number };

const px = (v: unknown, fallback: number) => (typeof v === "number" ? v : fallback);

/** A node's box: where it is, and its size as set (a frame's, which React Flow measures a step
 *  late) else as measured (a card's). */
export const boxOf = (n: Node): Box => ({
  x: n.position.x,
  y: n.position.y,
  w: px(n.style?.width, n.measured?.width ?? 0),
  h: px(n.style?.height, n.measured?.height ?? 0),
});

/** The frames of `zones` (zone nodes, as frame.ts made them), by id. */
export function laidZones(zones: Node[]): Map<string, LaidZone> {
  const ports = (n: Node) => n.data as { portW?: number; portE?: number };
  return new Map(zones.map((z) => [z.id, { ...boxOf(z), portW: ports(z).portW, portE: ports(z).portE }]));
}

/** The frame of a network whose machines are at `members`: the laid-out one, grown to hold each
 *  of them with room around. Never smaller than laid out, so its label and bridge keep theirs. */
function grown(laid: LaidZone, members: Box[]): Box {
  const x0 = Math.min(laid.x, ...members.map((m) => m.x - PAD));
  const y0 = Math.min(laid.y, ...members.map((m) => m.y - PAD));
  const x1 = Math.max(laid.x + laid.w, ...members.map((m) => m.x + m.w + PAD));
  const y1 = Math.max(laid.y + laid.h, ...members.map((m) => m.y + m.h + PAD));
  return { x: x0, y: y0, w: x1 - x0, h: y1 - y0 };
}

/**
 * `nodes` with each network's frame fitted to where its machines are now. The bridge stays on
 * the laid-out top edge and doesn't count; the side ports keep their height on the drawing as
 * the top edge moves. The same array when no frame changes.
 */
export function fitZones(nodes: Node[], zones: Topology["zones"], laid: Map<string, LaidZone>): Node[] {
  const byId = new Map(nodes.map((n) => [n.id, n]));
  const fitted = nodes.map((n) => {
    const zone = zones.find((z) => z.id === n.id);
    const was = laid.get(n.id);
    if (!zone || !was) return n;
    const machines = zone.members.slice(1).flatMap((id) => byId.get(id) ?? []);
    const now = grown(was, machines.map(boxOf));
    const same = n.position.x === now.x && n.position.y === now.y && n.style?.width === now.w && n.style.height === now.h;
    if (same) return n;
    const shift = was.y - now.y;
    const port = (at: number | undefined) => (at === undefined ? undefined : at + shift);
    return {
      ...n,
      position: { x: now.x, y: now.y },
      style: { ...n.style, width: now.w, height: now.h },
      data: { ...n.data, portW: port(was.portW), portE: port(was.portE) },
    };
  });
  return fitted.some((n, i) => n !== nodes[i]) ? fitted : nodes;
}

/** Room kept between two networks' frames, and between a frame and a machine that isn't on it. */
const GAP = 8;

const apart = (a: Box, b: Box) => a.x + a.w + GAP <= b.x || b.x + b.w + GAP <= a.x || a.y + a.h + GAP <= b.y || b.y + b.h + GAP <= a.y;

/**
 * What the drawing gets wrong: each network's frame that reaches another's, or a machine that
 * isn't on it (a pivot between two networks, a machine of the next one), as "frame|other". A
 * frame over them would say they are on that network. The layout itself may leave a few: a
 * pivot sits against the frames it joins.
 */
export function overlaps(nodes: Node[], zones: Topology["zones"]): Set<string> {
  const frames = zones.flatMap((z) => nodes.filter((n) => n.id === z.id).map((n) => ({ id: z.id, members: new Set(z.members), box: boxOf(n) })));
  const cards = nodes.filter((n) => n.type === "computer" || n.type === "attacker");
  const found = frames.flatMap((f, i) => [
    ...frames.slice(i + 1).flatMap((g) => (apart(f.box, g.box) ? [] : [`${f.id}|${g.id}`])),
    ...cards.flatMap((c) => (f.members.has(c.id) || apart(f.box, boxOf(c)) ? [] : [`${f.id}|${c.id}`])),
  ]);
  return new Set(found);
}

/**
 * `next` (the nodes once a drag moved some of `prev`) with the networks' frames fitted, as long
 * as that gets nothing new wrong (see `overlaps`). A move that would push a frame over another
 * network or a machine off it stops there: it goes on along the axis that still fits, else the
 * node stays where it was.
 */
export function settle(prev: Node[], next: Node[], zones: Topology["zones"], laid: Map<string, LaidZone>): Node[] {
  const before = overlaps(prev, zones);
  const fits = (nodes: Node[]) => [...overlaps(nodes, zones)].every((pair) => before.has(pair));
  const fitted = fitZones(next, zones, laid);
  if (fits(fitted)) return fitted;
  const was = new Map(prev.map((n) => [n.id, n.position]));
  const along = (axis: "x" | "y" | null) =>
    fitZones(
      next.map((n) => {
        const from = was.get(n.id);
        if (!from || n.type === "zone" || (from.x === n.position.x && from.y === n.position.y)) return n;
        return { ...n, position: axis === "x" ? { x: n.position.x, y: from.y } : axis === "y" ? { x: from.x, y: n.position.y } : from };
      }),
      zones,
      laid,
    );
  return [along("x"), along("y")].find(fits) ?? along(null);
}

type SetNodes = (update: (nodes: Node[]) => Node[]) => void;

/** What React Flow's `onNodesChange` takes: the changes applied, and whenever a node moved, the
 *  networks' frames refitted and the move kept as far as no frame newly covers what isn't on its network. */
export function useZonesFit(zones: Topology["zones"], frames: Node[] | null, setNodes: SetNodes) {
  const laid = useMemo(() => (frames ? laidZones(frames) : null), [frames]);
  return useCallback(
    (changes: NodeChangeset<Node>) => {
      setNodes((prev) => {
        const next = changes.applyTo(prev);
        return laid && changes.getByType("position").length > 0 ? settle(prev, next, zones, laid) : next;
      });
    },
    [laid, zones, setNodes],
  );
}
