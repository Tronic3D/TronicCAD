// Track widths offered while routing, the current they carry, and the shape of
// the corner between two clicks. Lengths in nanometres.
import { MM } from "./geometry";
import { Point } from "./types";

/** Temperature rises of the current table, in kelvin. */
export const RISES = [10, 20, 30, 40, 50, 60] as const;
export type Rise = (typeof RISES)[number];

/**
 * Maximum current in ampere for a track on an outer layer of a two-layer board
 * with 35 µm copper, per temperature rise. An approximation of IPC-2221 as
 * published by Multi Circuit Boards ("Leiterbahn-Strombelastbarkeit"); good for
 * a first estimate, not for a safety rating.
 */
export const CURRENT_TABLE: { width: number; amps: Record<Rise, number> }[] = [
  [0.1, 0.4, 0.6, 0.8, 0.9, 1.0, 1.1],
  [0.2, 0.7, 1.0, 1.2, 1.4, 1.6, 1.7],
  [0.3, 0.9, 1.3, 1.6, 1.8, 2.0, 2.2],
  [0.4, 1.1, 1.5, 1.9, 2.2, 2.4, 2.7],
  [0.5, 1.3, 1.8, 2.2, 2.5, 2.8, 3.1],
  [0.6, 1.4, 2.0, 2.4, 2.8, 3.1, 3.4],
  [0.7, 1.6, 2.2, 2.7, 3.1, 3.5, 3.8],
  [0.8, 1.7, 2.4, 2.9, 3.4, 3.8, 4.1],
  [0.9, 1.8, 2.6, 3.2, 3.7, 4.1, 4.5],
  [1.0, 2.0, 2.8, 3.4, 3.9, 4.4, 4.8],
  [1.5, 2.5, 3.6, 4.4, 5.1, 5.7, 6.2],
  [2.0, 3.0, 4.3, 5.3, 6.1, 6.8, 7.5],
  [3.0, 3.9, 5.6, 6.8, 7.9, 8.8, 9.7],
  [4.0, 4.7, 6.7, 8.2, 9.5, 10.6, 11.6],
  [5.0, 5.5, 7.7, 9.5, 10.9, 12.2, 13.4],
  [6.0, 6.1, 8.7, 10.6, 12.3, 13.7, 15.1],
  [7.0, 6.8, 9.6, 11.7, 13.6, 15.2, 16.6],
  [8.0, 7.4, 10.4, 12.8, 14.8, 16.5, 18.1],
  [9.0, 8.0, 11.3, 13.8, 15.9, 17.8, 19.5],
  [10.0, 8.5, 12.1, 14.8, 17.0, 19.1, 20.9],
].map(([width, ...amps]) => ({
  width: Math.round((width as number) * MM),
  amps: Object.fromEntries(RISES.map((rise, index) => [rise, amps[index] as number])) as Record<Rise, number>,
}));

/**
 * The current a track of this width carries, from the table: exact for a width
 * of the table, between two rows by the width exponent of the table's formula
 * (I ~ b^0.64), and null outside the table.
 */
export function currentFor(width: number, rise: Rise): number | null {
  const first = CURRENT_TABLE[0];
  const last = CURRENT_TABLE[CURRENT_TABLE.length - 1];
  if (!first || !last || width < first.width || width > last.width) return null;
  const upper = CURRENT_TABLE.findIndex((row) => row.width >= width);
  const high = CURRENT_TABLE[upper];
  if (!high) return null;
  if (high.width === width || upper === 0) return high.amps[rise];
  const low = CURRENT_TABLE[upper - 1];
  if (!low) return null;
  return low.amps[rise] * Math.pow(width / low.width, 0.64);
}

/** How a track turns between two clicks. */
export type Corner = "45" | "90" | "arc";
export const CORNERS: Corner[] = ["45", "90", "arc"];

/** Segments of a quarter circle in a rounded corner. */
const ARC_STEPS = 8;

/**
 * The points after `from` on the way to `to`: straight first, then a 45 degree
 * diagonal; or straight in x, then in y at a right angle; or the same with the
 * corner rounded. The rounding radius is the shorter leg, at most `radius`.
 */
export function routeCorner(from: Point, to: Point, corner: Corner, radius: number): Point[] {
  const dx = to.x - from.x;
  const dy = to.y - from.y;
  if (dx === 0 && dy === 0) return [];
  if (dx === 0 || dy === 0) return [to];
  if (corner === "45") {
    const adx = Math.abs(dx);
    const ady = Math.abs(dy);
    if (adx === ady) return [to];
    if (adx > ady) return [{ x: from.x + Math.sign(dx) * (adx - ady), y: from.y }, to];
    return [{ x: from.x, y: from.y + Math.sign(dy) * (ady - adx) }, to];
  }
  const bend = { x: to.x, y: from.y };
  if (corner === "90") return [bend, to];
  const r = Math.min(Math.abs(dx), Math.abs(dy), radius);
  const sx = Math.sign(dx);
  const sy = Math.sign(dy);
  // Centre of the rounding circle, inside the corner.
  const centre = { x: bend.x - sx * r, y: bend.y + sy * r };
  const points: Point[] = [];
  const start = { x: bend.x - sx * r, y: bend.y };
  if (start.x !== from.x) points.push(start);
  for (let step = 1; step <= ARC_STEPS; step++) {
    const angle = (step / ARC_STEPS) * (Math.PI / 2);
    points.push({
      x: Math.round(centre.x + sx * r * Math.sin(angle)),
      y: Math.round(centre.y - sy * r * Math.cos(angle)),
    });
  }
  const end = points[points.length - 1] as Point;
  if (end.x !== to.x || end.y !== to.y) points.push(to);
  return points;
}

/** Radius of a rounded corner for a track of this width. */
export const arcRadius = (width: number) => Math.max(4 * width, 1 * MM);
