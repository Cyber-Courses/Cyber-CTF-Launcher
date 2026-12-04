// @vitest-environment jsdom
import { act, renderHook } from "@testing-library/react";
import type { Node, NodeChangeset } from "@xyflow/react";
import { useState } from "react";
import { describe, expect, it, vi } from "vitest";
import { useDragRoom } from "@/features/labs/network-diagram/drag-room";
import type { Bounds } from "@/features/labs/network-diagram/model";
import type { Topology } from "@/features/labs/network-diagram/topology";
import { PAD, useZonesFit } from "@/features/labs/network-diagram/zone-fit";

// The diagram's two drag hooks, as flow.tsx wires them: the frames follow a move as it comes in
// from React Flow, and a drop past the drawing asks for a new fit.

const zone: Node = { id: "zone-lab", type: "zone", position: { x: 100, y: 50 }, style: { width: 400, height: 200 }, data: {} };
const web: Node = { id: "m-web", type: "computer", position: { x: 140, y: 100 }, measured: { width: 120, height: 80 }, data: {} };
const zones = [{ id: "zone-lab", members: ["bridge-lab", "m-web"], data: { label: "LAB" } }] as Topology["zones"];
const bounds: Bounds = { x: 100, y: 50, w: 400, h: 300, docked: true };
const view = { x: 0, y: 0, zoom: 1 };

/** What React Flow hands `onNodesChange`: `moved` put in place of the node of its id, said to
 *  be a move or not. */
const changes = (moved: Node, position: boolean) =>
  ({
    applyTo: (nodes: Node[]) => nodes.map((n) => (n.id === moved.id ? moved : n)),
    getByType: () => (position ? [{ id: moved.id }] : []),
  }) as unknown as NodeChangeset<Node>;

describe("the frames following a move", () => {
  const moving = (frames: Node[] | null) =>
    renderHook(() => {
      const [nodes, setNodes] = useState<Node[]>([zone, web]);
      return { nodes, onMoved: useZonesFit(zones, frames, setNodes) };
    });
  const right = { ...web, position: { x: 600, y: 100 } };

  it("grows a machine's network around it as it moves", () => {
    const hook = moving([zone]);
    act(() => {
      hook.result.current.onMoved(changes(right, true));
    });
    expect(hook.result.current.nodes[0].style).toMatchObject({ width: 600 - 100 + 120 + PAD });
  });

  it("leaves the frames alone for a change that isn't a move, and before the layout", () => {
    const measured = moving([zone]);
    act(() => {
      measured.result.current.onMoved(changes(right, false));
    });
    expect(measured.result.current.nodes).toEqual([zone, right]);
    const early = moving(null);
    act(() => {
      early.result.current.onMoved(changes(right, true));
    });
    expect(early.result.current.nodes).toEqual([zone, right]);
  });
});

describe("a machine's room, and a drop past the drawing", () => {
  const dragging = (at: { bounds: Bounds | null; view: typeof view | null }, card: Node = web) => {
    const onGrown = vi.fn<(b: Bounds) => void>();
    const hook = renderHook(() => {
      const [nodes, setNodes] = useState<Node[]>([zone, card]);
      return { nodes, onDropped: useDragRoom({ nodes, ...at, width: 800, height: 400, setNodes, onGrown }) };
    });
    return { hook, onGrown };
  };

  it("gives each machine the card's room, the frames none", () => {
    const { hook } = dragging({ bounds, view });
    const [frame, card] = hook.result.current.nodes;
    expect(frame.extent).toBeUndefined();
    expect(card.extent).toEqual([
      [PAD, 26 + PAD],
      [800 - PAD, 350 - PAD],
    ]);
  });

  it("asks for a new fit only when a machine was dropped past the drawing", () => {
    const inside = dragging({ bounds, view });
    inside.hook.result.current.onDropped();
    expect(inside.onGrown).not.toHaveBeenCalled();
    const outside = dragging({ bounds, view }, { ...web, position: { x: 20, y: 100 } });
    outside.hook.result.current.onDropped();
    expect(outside.onGrown).toHaveBeenCalledWith({ x: 20, y: 50, w: 480, h: 300, docked: true });
  });

  it("does nothing before the drawing is laid out", () => {
    const { hook, onGrown } = dragging({ bounds: null, view: null });
    hook.result.current.onDropped();
    expect(onGrown).not.toHaveBeenCalled();
    expect(hook.result.current.nodes[1].extent).toBeUndefined();
  });
});
