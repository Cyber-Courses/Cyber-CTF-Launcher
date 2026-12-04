import { useCallback, useEffect } from "react";
import type { CoordinateExtent, Node } from "@xyflow/react";
import type { Bounds } from "@/features/labs/network-diagram/model";
import { PAD, boxOf } from "@/features/labs/network-diagram/zone-fit";

// Room to move a machine. The picture is fitted to the card, so a machine can be dragged as far
// as the card shows: over the spare room beside the drawing, not only inside it. Once dropped
// further out than the drawing reached, the drawing has grown: it is fitted again, which leaves
// room around it for the next move.

/** The room kept clear above the drawing, in screen px (the card's header sits there). */
export const VIEW_TOP = 26;

/** Below this zoom the drawing is small enough: a machine stays inside it. */
const SMALLEST = 0.5;

type View = { x: number; y: number; zoom: number };

const isCard = (n: Node) => n.type === "computer" || n.type === "attacker";

/**
 * Where a machine can be dragged: what the card shows of the canvas, and never less than the
 * drawing. The bottom stays the drawing's (the published ports' row is the card's edge). `PAD`
 * is kept all round for its network's frame, which follows it.
 */
export function roomToMove(bounds: Bounds, view: View, width: number, height: number): CoordinateExtent {
  const open = view.zoom >= SMALLEST && width > 0 && height > 0;
  const left = open ? Math.min(bounds.x, -view.x / view.zoom) : bounds.x;
  const right = open ? Math.max(bounds.x + bounds.w, (width - view.x) / view.zoom) : bounds.x + bounds.w;
  const top = open ? Math.min(bounds.y, (VIEW_TOP - view.y) / view.zoom) : bounds.y;
  return [
    [left + PAD, top + PAD],
    [right - PAD, bounds.y + bounds.h - PAD],
  ];
}

/** The drawing's bounds once machines were moved: `bounds` grown to hold every machine and
 *  network frame. The same object when nothing reaches past it. */
export function grownBounds(bounds: Bounds, nodes: Node[]): Bounds {
  const boxes = nodes.filter((n) => n.type === "zone" || isCard(n)).map(boxOf);
  const x0 = Math.min(bounds.x, ...boxes.map((b) => b.x));
  const y0 = Math.min(bounds.y, ...boxes.map((b) => b.y));
  const x1 = Math.max(bounds.x + bounds.w, ...boxes.map((b) => b.x + b.w));
  const y1 = Math.max(bounds.y + bounds.h, ...boxes.map((b) => b.y + b.h));
  const same = x0 === bounds.x && y0 === bounds.y && x1 === bounds.x + bounds.w && y1 === bounds.y + bounds.h;
  return same ? bounds : { ...bounds, x: x0, y: y0, w: x1 - x0, h: y1 - y0 };
}

type Room = {
  nodes: Node[];
  bounds: Bounds | null;
  view: View | null;
  width: number;
  height: number;
  setNodes: (update: (nodes: Node[]) => Node[]) => void;
  /** The drawing grew: its new bounds, to fit the view to. */
  onGrown: (bounds: Bounds) => void;
};

/** Gives each machine its room to move (see `roomToMove`), and returns what to do when a drag
 *  ends: tell `onGrown` if the drawing now reaches further than it did. */
export function useDragRoom({ nodes, bounds, view, width, height, setNodes, onGrown }: Room) {
  useEffect(() => {
    if (!bounds || !view) return;
    const extent = roomToMove(bounds, view, width, height);
    setNodes((prev) => prev.map((n) => (isCard(n) ? { ...n, extent } : n)));
  }, [bounds, view, width, height, setNodes]);
  return useCallback(() => {
    if (!bounds) return;
    const grown = grownBounds(bounds, nodes);
    if (grown !== bounds) onGrown(grown);
  }, [bounds, nodes, onGrown]);
}
