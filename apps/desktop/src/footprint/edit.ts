// Editing a footprint drawing: pads and graphics in nanometres, Y down.
// Pure functions; the backend checks the result again when it is saved.
import { mirrorForm, onPad, quarterTurn, slotLength, withSlot } from "../pcb/padShape";
import type { PadDef } from "../designer/model";
import type { Point } from "../pcb/types";
import { shapePoints } from "./draw";
import type { FootprintGraphic, FootprintShape, Opening } from "./types";

export interface FootprintDrawing {
  pads: PadDef[];
  graphics: FootprintGraphic[];
  /** Kept as they came; they move and mirror with the whole footprint. */
  openings?: Opening[];
}

export type FootprintItem = { kind: "pad"; index: number } | { kind: "graphic"; index: number };

export const MM = 1_000_000;
/** The grids to choose from, in millimetres. */
export const GRIDS_MM = [0.05, 0.1, 0.25, 0.5, 1.0, 1.27, 2.54];
export const DEFAULT_WIDTH: Record<FootprintGraphic["layer"], number> = { silk: 120_000, fab: 100_000, courtyard: 50_000 };

export const snap = (p: Point, grid: number): Point => ({ x: Math.round(p.x / grid) * grid, y: Math.round(p.y / grid) * grid });
const shift = (p: Point, d: Point): Point => ({ x: p.x + d.x, y: p.y + d.y });

function distanceToSegment(p: Point, a: Point, b: Point): number {
  const dx = b.x - a.x;
  const dy = b.y - a.y;
  const length = dx * dx + dy * dy;
  const t = length === 0 ? 0 : Math.max(0, Math.min(1, ((p.x - a.x) * dx + (p.y - a.y) * dy) / length));
  return Math.hypot(p.x - (a.x + dx * t), p.y - (a.y + dy * t));
}

function polylineDistance(p: Point, points: Point[], close: boolean): number {
  let best = Infinity;
  const n = points.length;
  for (let i = 0; i < (close ? n : n - 1); i++) best = Math.min(best, distanceToSegment(p, points[i] as Point, points[(i + 1) % n] as Point));
  return best;
}

function shapeDistance(shape: FootprintShape, p: Point): number {
  switch (shape.type) {
    case "line":
      return polylineDistance(p, shape.points, false);
    case "polygon":
      return polylineDistance(p, shape.points, true);
    case "rect":
      return polylineDistance(p, [shape.a, { x: shape.b.x, y: shape.a.y }, shape.b, { x: shape.a.x, y: shape.b.y }], true);
    case "circle":
      return shape.filled ? Math.max(0, Math.hypot(p.x - shape.center.x, p.y - shape.center.y) - shape.radius) : Math.abs(Math.hypot(p.x - shape.center.x, p.y - shape.center.y) - shape.radius);
    case "arc":
      return polylineDistance(p, shapePoints(shape), false);
    case "text": {
      const [a, b] = shapePoints(shape) as [Point, Point];
      const inside = p.x >= a.x && p.x <= b.x && p.y >= a.y && p.y <= b.y;
      return inside ? 0 : Math.hypot(p.x - shape.at.x, p.y - shape.at.y);
    }
  }
}

/** The item under the cursor: pads before graphics, the last drawn first. */
export function hitItem(drawing: FootprintDrawing, p: Point, tolerance: number, visible: (graphic: FootprintGraphic) => boolean = () => true): FootprintItem | null {
  for (let index = drawing.pads.length - 1; index >= 0; index--) {
    const pad = drawing.pads[index] as PadDef;
    if (onPad(pad, p, tolerance / 2)) return { kind: "pad", index };
  }
  for (let index = drawing.graphics.length - 1; index >= 0; index--) {
    const graphic = drawing.graphics[index] as FootprintGraphic;
    if (visible(graphic) && shapeDistance(graphic.shape, p) <= tolerance + graphic.width / 2) return { kind: "graphic", index };
  }
  return null;
}

export function moveShape(shape: FootprintShape, d: Point): FootprintShape {
  switch (shape.type) {
    case "line":
    case "polygon":
      return { ...shape, points: shape.points.map((p) => shift(p, d)) };
    case "rect":
      return { ...shape, a: shift(shape.a, d), b: shift(shape.b, d) };
    case "circle":
    case "arc":
      return { ...shape, center: shift(shape.center, d) };
    case "text":
      return { ...shape, at: shift(shape.at, d) };
  }
}

const replace = <T,>(list: T[], index: number, next: (item: T) => T): T[] => list.map((item, i) => (i === index ? next(item) : item));

export function moveItem(drawing: FootprintDrawing, item: FootprintItem, d: Point): FootprintDrawing {
  return item.kind === "pad"
    ? { ...drawing, pads: replace(drawing.pads, item.index, (pad) => ({ ...pad, at: shift(pad.at, d) })) }
    : { ...drawing, graphics: replace(drawing.graphics, item.index, (g) => ({ ...g, shape: moveShape(g.shape, d) })) };
}

export function removeItem(drawing: FootprintDrawing, item: FootprintItem): FootprintDrawing {
  return item.kind === "pad" ? { ...drawing, pads: drawing.pads.filter((_, i) => i !== item.index) } : { ...drawing, graphics: drawing.graphics.filter((_, i) => i !== item.index) };
}

const turn = (p: Point, about: Point): Point => ({ x: about.x - (p.y - about.y), y: about.y + (p.x - about.x) });

/** A quarter turn clockwise (Y down). */
export function rotateShape(shape: FootprintShape): FootprintShape {
  switch (shape.type) {
    case "line":
    case "polygon": {
      const about = shape.points[0] ?? { x: 0, y: 0 };
      return { ...shape, points: shape.points.map((p) => turn(p, about)) };
    }
    case "rect":
      return { ...shape, b: turn(shape.b, shape.a) };
    case "arc":
      return { ...shape, start_deg: shape.start_deg + 90, end_deg: shape.end_deg + 90 };
    case "circle":
    case "text":
      return shape;
  }
}

/** Turns an item a quarter: a pad about its centre (width and height swap), a graphic about its pivot. */
export function rotateItem(drawing: FootprintDrawing, item: FootprintItem): FootprintDrawing {
  return item.kind === "pad"
    ? { ...drawing, pads: replace(drawing.pads, item.index, quarterTurn) }
    : { ...drawing, graphics: replace(drawing.graphics, item.index, (g) => ({ ...g, shape: rotateShape(g.shape) })) };
}

const flip = (p: Point): Point => ({ x: -p.x, y: p.y });

export function mirrorShape(shape: FootprintShape): FootprintShape {
  switch (shape.type) {
    case "line":
    case "polygon":
      return { ...shape, points: shape.points.map(flip) };
    case "rect":
      return { ...shape, a: flip(shape.a), b: flip(shape.b) };
    case "circle":
      return { ...shape, center: flip(shape.center) };
    case "arc":
      return { ...shape, center: flip(shape.center), start_deg: 180 - shape.end_deg, end_deg: 180 - shape.start_deg };
    case "text":
      return { ...shape, at: flip(shape.at) };
  }
}

/** One item, or everything without a selection, mirrored about the vertical axis through the origin. */
export function mirrorItems(drawing: FootprintDrawing, item: FootprintItem | null): FootprintDrawing {
  const pad = (p: PadDef): PadDef => ({ ...mirrorForm(p), at: flip(p.at) });
  const graphic = (g: FootprintGraphic): FootprintGraphic => ({ ...g, shape: mirrorShape(g.shape) });
  if (!item) return { pads: drawing.pads.map(pad), graphics: drawing.graphics.map(graphic), openings: drawing.openings?.map((o) => ({ ...mirrorForm(o), at: flip(o.at) })) };
  return item.kind === "pad" ? { ...drawing, pads: replace(drawing.pads, item.index, pad) } : { ...drawing, graphics: replace(drawing.graphics, item.index, graphic) };
}

/** Makes a point the new origin. */
export function moveOrigin(drawing: FootprintDrawing, at: Point): FootprintDrawing {
  const d = { x: -at.x, y: -at.y };
  return {
    pads: drawing.pads.map((pad) => ({ ...pad, at: shift(pad.at, d) })),
    graphics: drawing.graphics.map((g) => ({ ...g, shape: moveShape(g.shape, d) })),
    openings: drawing.openings?.map((opening) => ({ ...opening, at: shift(opening.at, d) })),
  };
}

/** The next free pad number after the highest number used. */
export function nextPadNumber(pads: PadDef[]): string {
  const numbers = pads.map((pad) => Number(pad.number)).filter((n) => Number.isInteger(n));
  return String(numbers.length ? Math.max(...numbers) + 1 : 1);
}

/** A new pad of the chosen mount. */
export function newPad(pads: PadDef[], at: Point, mount: "smd" | "tht"): PadDef {
  return mount === "tht"
    ? { number: nextPadNumber(pads), at, size: { x: 1.7 * MM, y: 1.7 * MM }, shape: pads.length === 0 ? "rect" : "round", drill: Math.round(MM), plated: true }
    : { number: nextPadNumber(pads), at, size: { x: 1.0 * MM, y: 1.3 * MM }, shape: "rect", drill: null, plated: true };
}

/**
 * Pads converted to the other mount: surface pads get a hole of 60 % of their
 * smaller side (at least 0.3 mm); through-hole pads lose their hole.
 */
export function convertPads(pads: PadDef[], mount: "smd" | "tht"): PadDef[] {
  return pads.map((pad) => {
    if (mount === "smd") return withSlot({ ...pad, drill: null, plated: true }, 0);
    if (pad.drill) return pad;
    const drill = Math.max(300_000, Math.round((Math.min(pad.size.x, pad.size.y) * 0.6) / 10_000) * 10_000);
    return { ...pad, drill, plated: true };
  });
}

/** What the backend would refuse, found early. */
export function footprintProblem(drawing: FootprintDrawing): { code: "noPads" | "noNumber" | "badSize" | "drillTooLarge"; detail: string } | null {
  const numbered = drawing.pads.filter((pad) => pad.number.trim() !== "");
  if (drawing.pads.length === 0) return { code: "noPads", detail: "" };
  for (const pad of drawing.pads) {
    if (pad.size.x <= 0 || pad.size.y <= 0) return { code: "badSize", detail: pad.number };
    if (pad.drill !== null && (pad.drill >= Math.min(pad.size.x, pad.size.y) || slotLength(pad) >= Math.max(pad.size.x, pad.size.y)) && pad.plated) return { code: "drillTooLarge", detail: pad.number };
  }
  return numbered.length === 0 ? { code: "noNumber", detail: "" } : null;
}

/** Distance of two points in millimetres, with its two legs. */
export function measure(a: Point, b: Point): { distance: number; dx: number; dy: number } {
  return { distance: Math.hypot(b.x - a.x, b.y - a.y) / MM, dx: (b.x - a.x) / MM, dy: (b.y - a.y) / MM };
}
