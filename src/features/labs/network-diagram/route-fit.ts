import type { Pt } from "@/features/labs/network-diagram/model";

// A link keeps the route the layout gave it, its two ends on their handles: as laid out (ELK ends
// on the card's border, the handle dot straddles it a few px along the link), and once a machine
// was dragged. The bend next to a moved end comes along, so the link's first and last segments
// stay straight and its run in between stays where it was: the line the machines of a network
// hang from stays on one level, wherever one of them is put.

/** How far an end may be from its handle and still be the laid-out one. */
const DRIFT = 10;

const moved = (a: Pt, b: Pt) => Math.abs(a.x - b.x) >= DRIFT || Math.abs(a.y - b.y) >= DRIFT;

/** Which way a segment leaves `a`: -1, 0 or 1 along each axis. */
const way = (a: Pt, b: Pt) => `${String(Math.sign(b.x - a.x))} ${String(Math.sign(b.y - a.y))}`;

/**
 * `route` with its ends on `from` and `to`. Null when it can't be kept: a straight link whose end
 * moved (it has no bend to give), or an end dragged past its bend (the link would enter the card
 * through its back): those are drawn anew.
 */
export function fitRoute(route: Pt[], from: Pt, to: Pt): Pt[] | null {
  const last = route.length - 1;
  if (last < 1) return null;
  if (last === 1 && (moved(route[0], from) || moved(route[1], to))) return null;
  const pts = route.map((p) => ({ ...p }));
  const snap = (end: number, next: number, at: Pt) => {
    const vertical = Math.abs(pts[end].x - pts[next].x) < 0.5;
    if (last > 1) {
      if (vertical) pts[next].x = at.x;
      else pts[next].y = at.y;
    }
    pts[end] = { ...at };
  };
  snap(0, 1, from);
  snap(last, last - 1, to);
  const kept = way(pts[0], pts[1]) === way(route[0], route[1]) && way(pts[last - 1], pts[last]) === way(route[last - 1], route[last]);
  return kept ? pts : null;
}
