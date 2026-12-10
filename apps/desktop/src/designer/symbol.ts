// The drawn symbol of the part designer: graphics and pins in symbol space,
// in nanometres, Y down, as the schematic stores them. Pure functions; the
// backend checks the result again before it is stored.
import { GRID, pinInnerEnd } from "../schematic/geometry";
import { Graphic, PinDef, PinDirection, PinKind, Point } from "../schematic/types";

export interface DrawnSymbol {
  graphics: Graphic[];
  pins: PinDef[];
}

export type Item = { kind: "graphic"; index: number } | { kind: "pin"; index: number };

/** Pins sit on the full grid so that wires meet them; graphics may use half of it. */
export const PIN_GRID = GRID;
export const DRAW_GRID = GRID / 2;
export const PIN_LENGTHS = [2 * GRID, 3 * GRID, 4 * GRID];
export const DIRECTIONS: PinDirection[] = ["right", "left", "up", "down"];

export const snapTo = (p: Point, grid: number): Point => ({ x: Math.round(p.x / grid) * grid, y: Math.round(p.y / grid) * grid });

/**
 * The box the backend draws from a pin list (`rectangular_part`): left pins
 * point right into the box, right pins point left, on every second grid line.
 */
export function boxSymbol(pins: { number: string; name: string; kind: PinKind; side: "left" | "right" }[]): DrawnSymbol {
  const left = pins.filter((pin) => pin.side === "left");
  const right = pins.filter((pin) => pin.side !== "left");
  const rows = Math.max(left.length, right.length, 1);
  const halfWidth = Math.min(Math.max(rows, 4), 6) * 2;
  const top = -rows + 1;
  const make = (list: typeof pins, x: number, direction: PinDirection): PinDef[] =>
    list.map((pin, row) => ({
      number: pin.number,
      name: pin.name,
      kind: pin.kind,
      at: { x: x * GRID, y: (top + 2 * row) * GRID },
      direction,
      length: 3 * GRID,
      hide_name: false,
      hide_number: false,
    }));
  const bottom = top + 2 * (rows - 1);
  return {
    graphics: [{ type: "rect", a: { x: -halfWidth * GRID, y: (top - 2) * GRID }, b: { x: halfWidth * GRID, y: (bottom + 2) * GRID } }],
    pins: [...make(left, -halfWidth - 3, "right"), ...make(right, halfWidth + 3, "left")],
  };
}

/**
 * The pins of a drawn symbol put around a box, each keeping its kind, graphic
 * style and what is shown. A pin pointing left goes on the right side; when
 * all point the same way, the first half goes left and the rest right.
 */
export function arrangeAsBox(pins: PinDef[]): DrawnSymbol {
  const leftSide = pins.map((pin) => pin.direction !== "left");
  const oneSided = pins.length > 1 && (leftSide.every(Boolean) || leftSide.every((left) => !left));
  const half = Math.ceil(pins.length / 2);
  const sides = pins.map((_, index) => (oneSided ? index < half : leftSide[index]) ? ("left" as const) : ("right" as const));
  const box = boxSymbol(pins.map((pin, index) => ({ number: pin.number, name: pin.name, kind: pin.kind, side: sides[index]! })));
  const original = new Map(pins.map((pin) => [pin.number, pin]));
  return {
    ...box,
    pins: box.pins.map((placed) => {
      const before = original.get(placed.number);
      return before ? { ...placed, style: before.style, hide_name: before.hide_name, hide_number: before.hide_number } : placed;
    }),
  };
}

function distanceToSegment(p: Point, a: Point, b: Point): number {
  const dx = b.x - a.x;
  const dy = b.y - a.y;
  const length = dx * dx + dy * dy;
  const t = length === 0 ? 0 : Math.max(0, Math.min(1, ((p.x - a.x) * dx + (p.y - a.y) * dy) / length));
  return Math.hypot(p.x - (a.x + dx * t), p.y - (a.y + dy * t));
}

function graphicDistance(graphic: Graphic, p: Point): number {
  const edges = (points: Point[], close: boolean) => {
    let best = Infinity;
    const n = points.length;
    for (let i = 0; i < (close ? n : n - 1); i++) {
      best = Math.min(best, distanceToSegment(p, points[i] as Point, points[(i + 1) % n] as Point));
    }
    return best;
  };
  switch (graphic.type) {
    case "line":
      return edges(graphic.points, false);
    case "polygon":
      return edges(graphic.points, true);
    case "rect": {
      const { a, b } = graphic;
      return edges([a, { x: b.x, y: a.y }, b, { x: a.x, y: b.y }], true);
    }
    case "circle":
    case "arc":
      return Math.abs(Math.hypot(p.x - graphic.center.x, p.y - graphic.center.y) - graphic.radius);
    case "text":
      return Math.hypot(p.x - graphic.at.x, p.y - graphic.at.y) - graphic.size;
  }
}

/** The item under the cursor; pins before graphics, as they are smaller. */
export function hitItem(symbol: DrawnSymbol, p: Point, tolerance: number): Item | null {
  for (let index = symbol.pins.length - 1; index >= 0; index--) {
    const pin = symbol.pins[index] as PinDef;
    if (distanceToSegment(p, pin.at, pinInnerEnd(pin)) <= tolerance) return { kind: "pin", index };
  }
  for (let index = symbol.graphics.length - 1; index >= 0; index--) {
    if (graphicDistance(symbol.graphics[index] as Graphic, p) <= tolerance) return { kind: "graphic", index };
  }
  return null;
}

const shift = (p: Point, d: Point): Point => ({ x: p.x + d.x, y: p.y + d.y });

export function moveGraphic(graphic: Graphic, d: Point): Graphic {
  switch (graphic.type) {
    case "line":
    case "polygon":
      return { ...graphic, points: graphic.points.map((p) => shift(p, d)) };
    case "rect":
      return { ...graphic, a: shift(graphic.a, d), b: shift(graphic.b, d) };
    case "circle":
    case "arc":
      return { ...graphic, center: shift(graphic.center, d) };
    case "text":
      return { ...graphic, at: shift(graphic.at, d) };
  }
}

/** Moves an item; a pin by whole grid steps only, so it stays on the grid. */
export function moveItem(symbol: DrawnSymbol, item: Item, d: Point): DrawnSymbol {
  if (item.kind === "pin") {
    const step = snapTo(d, PIN_GRID);
    return { ...symbol, pins: symbol.pins.map((pin, i) => (i === item.index ? { ...pin, at: shift(pin.at, step) } : pin)) };
  }
  return { ...symbol, graphics: symbol.graphics.map((g, i) => (i === item.index ? moveGraphic(g, d) : g)) };
}

export function removeItem(symbol: DrawnSymbol, item: Item): DrawnSymbol {
  return item.kind === "pin"
    ? { ...symbol, pins: symbol.pins.filter((_, i) => i !== item.index) }
    : { ...symbol, graphics: symbol.graphics.filter((_, i) => i !== item.index) };
}

const rotatePoint = (p: Point, about: Point): Point => ({ x: about.x - (p.y - about.y), y: about.y + (p.x - about.x) });

/** The point a graphic turns about: its centre, first point or anchor. */
function pivotOf(graphic: Graphic): Point {
  switch (graphic.type) {
    case "line":
    case "polygon":
      return graphic.points[0] ?? { x: 0, y: 0 };
    case "rect":
      return graphic.a;
    case "circle":
    case "arc":
      return graphic.center;
    case "text":
      return graphic.at;
  }
}

/** A quarter turn clockwise (Y down) of a graphic about its own pivot. */
export function rotateGraphic(graphic: Graphic): Graphic {
  const about = pivotOf(graphic);
  switch (graphic.type) {
    case "line":
    case "polygon":
      return { ...graphic, points: graphic.points.map((p) => rotatePoint(p, about)) };
    case "rect":
      return { ...graphic, b: rotatePoint(graphic.b, about) };
    case "arc":
      return { ...graphic, start_deg: graphic.start_deg + 90, end_deg: graphic.end_deg + 90 };
    case "circle":
    case "text":
      return graphic;
  }
}

const mirrorX = (p: Point): Point => ({ x: -p.x, y: p.y });

/** A graphic mirrored about the vertical axis through the origin. */
export function mirrorGraphic(graphic: Graphic): Graphic {
  switch (graphic.type) {
    case "line":
    case "polygon":
      return { ...graphic, points: graphic.points.map(mirrorX) };
    case "rect":
      return { ...graphic, a: mirrorX(graphic.a), b: mirrorX(graphic.b) };
    case "circle":
      return { ...graphic, center: mirrorX(graphic.center) };
    case "arc":
      // The sweep keeps its sense of growing angle: start and end swap.
      return { ...graphic, center: mirrorX(graphic.center), start_deg: 180 - graphic.end_deg, end_deg: 180 - graphic.start_deg };
    case "text":
      return { ...graphic, at: mirrorX(graphic.at) };
  }
}

/** A pin mirrored about the vertical axis through the origin. */
export function mirrorPin(pin: PinDef): PinDef {
  const flip: Record<PinDirection, PinDirection> = { right: "left", left: "right", up: "up", down: "down" };
  return { ...pin, at: mirrorX(pin.at), direction: flip[pin.direction] };
}

/** One item, or the whole symbol without a selection, mirrored about the origin's vertical axis. */
export function mirrorItems(symbol: DrawnSymbol, item: Item | null): DrawnSymbol {
  if (!item) return { graphics: symbol.graphics.map(mirrorGraphic), pins: symbol.pins.map(mirrorPin) };
  return item.kind === "pin"
    ? { ...symbol, pins: symbol.pins.map((pin, i) => (i === item.index ? mirrorPin(pin) : pin)) }
    : { ...symbol, graphics: symbol.graphics.map((g, i) => (i === item.index ? mirrorGraphic(g) : g)) };
}

/** Turns one item a quarter: a pin about its connection point, a graphic about its pivot. */
export function rotateItem(symbol: DrawnSymbol, item: Item): DrawnSymbol {
  return item.kind === "pin"
    ? { ...symbol, pins: symbol.pins.map((pin, i) => (i === item.index ? turnPin(pin) : pin)) }
    : { ...symbol, graphics: symbol.graphics.map((g, i) => (i === item.index ? rotateGraphic(g) : g)) };
}

/** Makes a point the new origin; it is first put on the pin grid so that pins stay on it. */
export function moveOrigin(symbol: DrawnSymbol, at: Point): DrawnSymbol {
  const origin = snapTo(at, PIN_GRID);
  const d = { x: -origin.x, y: -origin.y };
  return {
    graphics: symbol.graphics.map((g) => moveGraphic(g, d)),
    pins: symbol.pins.map((pin) => ({ ...pin, at: shift(pin.at, d) })),
  };
}

/** A quarter turn clockwise of a pin about its connection point. */
export function turnPin(pin: PinDef): PinDef {
  const next: Record<PinDirection, PinDirection> = { right: "down", down: "left", left: "up", up: "right" };
  return { ...pin, direction: next[pin.direction] };
}

/** The next free pin number after the highest number used. */
export function nextPinNumber(pins: PinDef[]): string {
  const numbers = pins.map((pin) => Number(pin.number)).filter((n) => Number.isInteger(n));
  return String(numbers.length ? Math.max(...numbers) + 1 : 1);
}

/** What the backend would refuse, found early: no pins, a number twice, a pin off the grid. */
export function symbolProblem(symbol: DrawnSymbol): { code: "noPins" | "duplicate" | "offGrid" | "noNumber"; detail: string } | null {
  if (symbol.pins.length === 0) return { code: "noPins", detail: "" };
  const seen = new Set<string>();
  for (const pin of symbol.pins) {
    if (pin.number.trim() === "") return { code: "noNumber", detail: pin.name };
    if (seen.has(pin.number)) return { code: "duplicate", detail: pin.number };
    seen.add(pin.number);
    if (pin.at.x % PIN_GRID !== 0 || pin.at.y % PIN_GRID !== 0) return { code: "offGrid", detail: pin.number };
  }
  return null;
}

/**
 * A part of the TronicCAD library as the start of an own part: its drawing and
 * pins are copied, the original stays unchanged. Pin list lines put pins that
 * point right (they sit left of the body) on the left.
 */
export function copyOfBuiltin(symbol: { name: string; reference_prefix: string; graphics: Graphic[]; pins: PinDef[] }): {
  prefix: string;
  pinsText: string;
  drawn: DrawnSymbol;
} {
  const pinsText = symbol.pins
    .map((pin) => `${pin.number} ${(pin.name || pin.number).replace(/\s+/g, "_")} ${pin.kind} ${pin.direction === "right" || (pin.direction !== "left" && pin.at.x < 0) ? "left" : "right"}`)
    .join("\n");
  return {
    prefix: symbol.reference_prefix || "U",
    pinsText,
    drawn: { graphics: structuredClone(symbol.graphics), pins: structuredClone(symbol.pins) },
  };
}
