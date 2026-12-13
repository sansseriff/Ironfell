// Live-room presence geometry (mission M1): a 2D view's camera is its centre
// in composition units and its zoom in CSS px per unit (`view_camera`), so a
// composition point lands at `(p − centre)·zoom + size/2` CSS px from the
// view's top-left, on any display density. Pure, so it is tested alone.

export type Point = { x: number; y: number };
export type Camera = { composition: string; x: number; y: number; zoom: number };
export type Size = { width: number; height: number };

export const guestName = (client: number) => `Guest ${client}`;
/** A hue per client, spread by the golden angle so neighbours differ. */
export const guestHue = (client: number) => Math.round((client * 137.508) % 360);

export const toView = (p: Point, cam: Camera, size: Size): Point => ({
  x: (p.x - cam.x) * cam.zoom + size.width / 2,
  y: (p.y - cam.y) * cam.zoom + size.height / 2,
});

export const toComposition = (local: Point, cam: Camera, size: Size): Point => ({
  x: cam.x + (local.x - size.width / 2) / cam.zoom,
  y: cam.y + (local.y - size.height / 2) / cam.zoom,
});

/** Composition bounds `[x0, y0, x1, y1]` as a box in view CSS px. */
export function boxInView(b: [number, number, number, number], cam: Camera, size: Size) {
  const a = toView({ x: b[0], y: b[1] }, cam, size);
  return { left: a.x, top: a.y, width: (b[2] - b[0]) * cam.zoom, height: (b[3] - b[1]) * cam.zoom };
}

/** Two cameras that differ by less than half a CSS px and 0.1% zoom are the
 *  same view: a follower neither re-applies nor re-publishes it, so two
 *  clients following each other settle instead of echoing. */
export function sameView(a: Camera | null, b: Camera | null): boolean {
  if (!a || !b) return a === b;
  if (a.composition !== b.composition) return false;
  const z = Math.max(a.zoom, b.zoom);
  return Math.abs(a.zoom - b.zoom) <= z * 1e-3 && Math.abs(a.x - b.x) * z < 0.5 && Math.abs(a.y - b.y) * z < 0.5;
}

/** Whether a client point is inside a rect. */
export const inside = (r: DOMRect | { left: number; top: number; right: number; bottom: number }, x: number, y: number) =>
  x >= r.left && x <= r.right && y >= r.top && y <= r.bottom;
