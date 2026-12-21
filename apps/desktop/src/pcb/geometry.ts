import { DrawLayer, drawingPoints } from "./drawings";
// Pure geometry of the board editor. Lengths in nanometres, the camera in
// pixels per millimetre.
import { BoardView, PadView, Point } from "./types";
import { onPad } from "./padShape";

export const MM = 1_000_000;

export interface PcbCamera {
  ox: number;
  oy: number;
  scale: number;
}

export const toMm = (nm: number) => nm / MM;

export const fromMm = (mm: number) => Math.round(mm * MM);

export function screenToBoard(camera: PcbCamera, sx: number, sy: number): Point {
  return {
    x: ((sx - camera.ox) / camera.scale) * MM,
    y: ((sy - camera.oy) / camera.scale) * MM,
  };
}

export function boardToScreen(camera: PcbCamera, p: Point): { x: number; y: number } {
  return {
    x: (p.x / MM) * camera.scale + camera.ox,
    y: (p.y / MM) * camera.scale + camera.oy,
  };
}

export function zoomCamera(camera: PcbCamera, sx: number, sy: number, factor: number): PcbCamera {
  const scale = Math.min(400, Math.max(1, camera.scale * factor));
  const applied = scale / camera.scale;
  return { scale, ox: sx - (sx - camera.ox) * applied, oy: sy - (sy - camera.oy) * applied };
}

export function snapTo(p: Point, grid: number): Point {
  return { x: Math.round(p.x / grid) * grid, y: Math.round(p.y / grid) * grid };
}

export function distanceToSegment(p: Point, a: Point, b: Point): number {
  const abx = b.x - a.x;
  const aby = b.y - a.y;
  const length = abx * abx + aby * aby;
  const t = length === 0 ? 0 : Math.max(0, Math.min(1, ((p.x - a.x) * abx + (p.y - a.y) * aby) / length));
  return Math.hypot(p.x - (a.x + abx * t), p.y - (a.y + aby * t));
}

export function pointInPolygon(p: Point, polygon: Point[]): boolean {
  let inside = false;
  for (let i = 0, j = polygon.length - 1; i < polygon.length; j = i++) {
    const a = polygon[i] as Point;
    const b = polygon[j] as Point;
    if (a.y > p.y !== b.y > p.y && p.x < ((b.x - a.x) * (p.y - a.y)) / (b.y - a.y) + a.x) {
      inside = !inside;
    }
  }
  return inside;
}

export function padContains(pad: PadView, p: Point, tolerance = 0): boolean {
  return onPad(pad, p, tolerance);
}

/** Copper under a point that could start or end a track, with its net. */
export function copperAt(
  board: BoardView,
  p: Point,
  layer: number,
  tolerance: number,
): { net: string; at: Point } | null {
  for (const pad of board.pads) {
    if (pad.net && (pad.layer === null || pad.layer === layer) && padContains(pad, p, tolerance)) {
      return { net: pad.net, at: pad.at };
    }
  }
  for (const via of board.vias) {
    if (Math.hypot(via.at.x - p.x, via.at.y - p.y) <= via.diameter / 2 + tolerance) {
      return { net: via.net, at: via.at };
    }
  }
  for (const track of board.tracks) {
    if (track.layer === layer && distanceToSegment(p, track.a, track.b) <= track.width / 2 + tolerance) {
      for (const end of [track.a, track.b]) {
        if (Math.hypot(end.x - p.x, end.y - p.y) <= track.width / 2 + tolerance) {
          return { net: track.net, at: end };
        }
      }
      return { net: track.net, at: p };
    }
  }
  return null;
}

/** What is switched on in the layer list. Absent drawing layers mean all of them. */
export interface LayersShown {
  copper: ReadonlySet<number>;
  draw?: ReadonlySet<DrawLayer>;
}

/** A part shows, and can be picked, while the silkscreen of its side is on. */
export function footprintShown(footprint: { bottom: boolean }, draw?: ReadonlySet<DrawLayer>): boolean {
  return !draw || draw.has(footprint.bottom ? "silk_bottom" : "silk_top");
}

/** A pad follows its copper layer; a through-hole pad shows while any copper layer is on. */
export function padShown(pad: { layer: number | null }, copper: ReadonlySet<number>): boolean {
  return pad.layer === null ? copper.size > 0 : copper.has(pad.layer);
}

/**
 * The via, track or part under a point. Small things win over large ones.
 * Hidden layers are not picked. Copper zones are taken only at their edge, see
 * `zoneEdgeAt`.
 */
export function hitElement(
  board: BoardView,
  p: Point,
  tolerance: number,
  visibleLayers: ReadonlySet<number>,
  drawShown?: ReadonlySet<DrawLayer>,
): number | null {
  if (visibleLayers.size > 0) {
    for (const via of board.vias) {
      if (Math.hypot(via.at.x - p.x, via.at.y - p.y) <= via.diameter / 2 + tolerance) return via.id;
    }
  }
  for (const track of board.tracks) {
    if (visibleLayers.has(track.layer) && distanceToSegment(p, track.a, track.b) <= track.width / 2 + tolerance) {
      return track.id;
    }
  }
  for (const footprint of board.footprints) {
    if (!footprintShown(footprint, drawShown)) continue;
    const [min, max] = footprint.courtyard;
    if (p.x >= min.x && p.x <= max.x && p.y >= min.y && p.y <= max.y) return footprint.id;
  }
  return null;
}

/** Area of a polygon, without sign. */
export function polygonArea(points: Point[]): number {
  let sum = 0;
  for (let i = 0; i < points.length; i++) {
    const a = points[i] as Point;
    const b = points[(i + 1) % points.length] as Point;
    sum += a.x * b.y - b.x * a.y;
  }
  return Math.abs(sum) / 2;
}

/** Whether a point lies on the edge of a closed polygon, within the tolerance. */
export function onPolygonEdge(p: Point, points: Point[], tolerance: number): boolean {
  return points.some((a, i) => distanceToSegment(p, a, points[(i + 1) % points.length] as Point) <= tolerance);
}

/**
 * The copper zone whose edge lies under a point. A click inside a zone takes
 * nothing, so it starts a selection box there (decided 14.12.2026). Zones may
 * lie over each other, on one layer or on several: the one on the active layer
 * comes first, then the smallest, then the newest, so that every zone can be
 * reached.
 */
export function zoneEdgeAt(
  board: BoardView,
  p: Point,
  tolerance: number,
  visibleLayers: ReadonlySet<number>,
  activeLayer?: number,
): number | null {
  const hits = board.zones.filter((zone) => visibleLayers.has(zone.layer) && onPolygonEdge(p, zone.outline, tolerance));
  hits.sort(
    (a, b) =>
      Number(b.layer === activeLayer) - Number(a.layer === activeLayer) ||
      polygonArea(a.outline) - polygonArea(b.outline) ||
      b.id - a.id,
  );
  return hits[0]?.id ?? null;
}

/** The kinds of element a selection box can take, in the order the panel lists them. */
export type ElementKind = "footprints" | "tracks" | "vias" | "zones" | "drawings";
export const ELEMENT_KINDS: readonly ElementKind[] = ["footprints", "tracks", "vias", "zones", "drawings"];
/** A selection box leaves copper zones out until they are ticked (decided 14.12.2026). */
export const BOX_KINDS: ReadonlySet<ElementKind> = new Set(["footprints", "tracks", "vias", "drawings"]);

/** What kind of element an id names, or null if it is none of the board's. */
export function kindOf(board: BoardView, id: number): ElementKind | null {
  return ELEMENT_KINDS.find((kind) => board[kind].some((element) => element.id === id)) ?? null;
}

/** Everything of the given kinds lying completely in the box, leaving out what is hidden. */
export function elementsInBox(
  board: BoardView,
  min: Point,
  max: Point,
  shown?: LayersShown,
  kinds: ReadonlySet<ElementKind> = BOX_KINDS,
): number[] {
  const inside = (p: Point) => p.x >= min.x && p.x <= max.x && p.y >= min.y && p.y <= max.y;
  const copper = (layer: number) => !shown || shown.copper.has(layer);
  const of = <T,>(kind: ElementKind, items: T[]) => (kinds.has(kind) ? items : []);
  return [
    ...of("footprints", board.footprints).filter((f) => footprintShown(f, shown?.draw) && f.courtyard.every(inside)),
    ...of("tracks", board.tracks).filter((t) => copper(t.layer) && inside(t.a) && inside(t.b)),
    ...of("vias", board.vias).filter((v) => (!shown || shown.copper.size > 0) && inside(v.at)),
    ...of("zones", board.zones).filter((z) => copper(z.layer) && z.outline.every(inside)),
    ...of("drawings", board.drawings).filter((d) => (!shown?.draw || shown.draw.has(d.layer)) && drawingPoints(d).every(inside)),
  ].map((element) => element.id);
}

/** Elements on layers that are switched off, to drop them from the selection. */
export function hiddenIds(board: BoardView, shown: LayersShown): Set<number> {
  const copper = (layer: number) => shown.copper.has(layer);
  return new Set([
    ...board.footprints.filter((f) => !footprintShown(f, shown.draw)).map((f) => f.id),
    ...board.tracks.filter((t) => !copper(t.layer)).map((t) => t.id),
    ...(shown.copper.size > 0 ? [] : board.vias.map((v) => v.id)),
    ...board.zones.filter((z) => !copper(z.layer)).map((z) => z.id),
    ...board.drawings.filter((d) => shown.draw && !shown.draw.has(d.layer)).map((d) => d.id),
  ]);
}

export function boardBounds(board: BoardView): { min: Point; max: Point } | null {
  const points: Point[] = [
    ...board.outline,
    ...board.footprints.flatMap((f) => f.courtyard),
    ...board.tracks.flatMap((t) => [t.a, t.b]),
    ...board.vias.map((v) => v.at),
  ];
  if (!points.length) return null;
  return {
    min: { x: Math.min(...points.map((p) => p.x)), y: Math.min(...points.map((p) => p.y)) },
    max: { x: Math.max(...points.map((p) => p.x)), y: Math.max(...points.map((p) => p.y)) },
  };
}

export function fitBoard(board: BoardView, width: number, height: number): PcbCamera {
  const bounds = boardBounds(board);
  if (!bounds) return { scale: 10, ox: width / 2, oy: height / 2 };
  const w = toMm(bounds.max.x - bounds.min.x) + 10;
  const h = toMm(bounds.max.y - bounds.min.y) + 10;
  const scale = Math.max(1, Math.min(60, Math.min(width / w, height / h)));
  return {
    scale,
    ox: width / 2 - (toMm(bounds.min.x + bounds.max.x) / 2) * scale,
    oy: height / 2 - (toMm(bounds.min.y + bounds.max.y) / 2) * scale,
  };
}

/** Parses a length in millimetres, with comma or dot. Returns null if unusable. */
export function parseMm(text: string): number | null {
  const value = Number(text.trim().replace(",", "."));
  if (!Number.isFinite(value) || value < 0 || text.trim() === "") return null;
  return fromMm(value);
}

/** The corners of an axis-aligned rectangle, or null if it has no area. */
export function rectangle(a: Point, b: Point): Point[] | null {
  if (a.x === b.x || a.y === b.y) return null;
  const x0 = Math.min(a.x, b.x);
  const x1 = Math.max(a.x, b.x);
  const y0 = Math.min(a.y, b.y);
  const y1 = Math.max(a.y, b.y);
  return [
    { x: x0, y: y0 },
    { x: x1, y: y0 },
    { x: x1, y: y1 },
    { x: x0, y: y1 },
  ];
}
