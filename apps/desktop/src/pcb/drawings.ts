// Drawings on silkscreen, mask, paste, mechanics, documentation and keepouts,
// and text and graphics in outer copper without a net. The backend stores and checks them; this file
// only draws them and finds them under the cursor. Lengths in nanometres.
import { distanceToSegment, pointInPolygon, toMm } from "./geometry";
import type { Point } from "./types";

export type DrawLayer =
  | "silk_top"
  | "silk_bottom"
  | "mask_top"
  | "mask_bottom"
  | "paste_top"
  | "paste_bottom"
  | "mechanical"
  | "documentation"
  | "keepout"
  /** Text and graphics in copper, without a net; checked by the DRC. */
  | "copper_top"
  | "copper_bottom";

export const DRAW_LAYERS: DrawLayer[] = [
  "silk_top",
  "silk_bottom",
  "mask_top",
  "mask_bottom",
  "paste_top",
  "paste_bottom",
  "mechanical",
  "documentation",
  "keepout",
  "copper_top",
  "copper_bottom",
];

/** Text and graphics in outer copper. */
export const isCopperDraw = (layer: DrawLayer) => layer === "copper_top" || layer === "copper_bottom";

/** The copper layer a copper drawing lies on: 0 on top, the last layer below. */
export const copperLayerOf = (layer: DrawLayer, copperLayers: number): number | null =>
  layer === "copper_top" ? 0 : layer === "copper_bottom" && copperLayers > 1 ? copperLayers - 1 : null;

export const isBottom = (layer: DrawLayer) => layer.endsWith("_bottom");

/** Mask and paste openings and keepouts are areas; lines and text make no sense there. */
export const needsArea = (layer: DrawLayer) => layer.startsWith("mask") || layer.startsWith("paste") || layer === "keepout";

export const DRAW_COLORS: Record<DrawLayer, string> = {
  silk_top: "#e6eef0",
  silk_bottom: "#7fa0aa",
  mask_top: "#3fbf7f",
  mask_bottom: "#2e8a5c",
  paste_top: "#b8b8c8",
  paste_bottom: "#8a8a9a",
  mechanical: "#f0a0d0",
  documentation: "#9fd3e6",
  keepout: "#ff7a59",
  copper_top: "#d9534f",
  copper_bottom: "#4a90e2",
};

export type DrawShape =
  | { kind: "line"; points: Point[] }
  | { kind: "polygon"; points: Point[] }
  | { kind: "rect"; a: Point; b: Point }
  | { kind: "circle"; center: Point; radius: number }
  | { kind: "text"; at: Point; text: string; height: number }
  /** A filled graphic from an SVG file: pieces of outer contour and holes. */
  | { kind: "graphic"; shapes: Point[][][] };

export type DrawKind = Exclude<DrawShape["kind"], "graphic">;
export const DRAW_KINDS: DrawKind[] = ["line", "rect", "circle", "polygon", "text"];

/** What can be drawn on a layer: areas only on mask, paste and keepouts; only text in copper. */
export function drawKindsFor(layer: DrawLayer): DrawKind[] {
  if (isCopperDraw(layer)) return ["text"];
  return DRAW_KINDS.filter((kind) => !needsArea(layer) || (kind !== "line" && kind !== "text"));
}

/** Box around the points of a graphic. */
export function graphicBox(shapes: Point[][][]): [Point, Point] {
  const points = shapes.flat(2);
  const xs = points.map((p) => p.x);
  const ys = points.map((p) => p.y);
  return [
    { x: Math.min(...xs), y: Math.min(...ys) },
    { x: Math.max(...xs), y: Math.max(...ys) },
  ];
}

/** Inside a graphic: inside an odd number of its contours. */
export function inGraphic(shapes: Point[][][], p: Point): boolean {
  let inside = false;
  for (const contour of shapes.flat()) if (pointInPolygon(p, contour)) inside = !inside;
  return inside;
}

/** Fills a graphic with its holes, mirrored about its middle for the bottom side. */
export function fillGraphic(ctx: CanvasRenderingContext2D, shapes: Point[][][], mirrored: boolean) {
  const [min, max] = graphicBox(shapes);
  const axis = (min.x + max.x) / 2;
  ctx.beginPath();
  for (const contour of shapes.flat()) {
    contour.forEach((p, i) => {
      const x = toMm(mirrored ? 2 * axis - p.x : p.x);
      if (i === 0) ctx.moveTo(x, toMm(p.y));
      else ctx.lineTo(x, toMm(p.y));
    });
    ctx.closePath();
  }
  ctx.fill("evenodd");
}

export interface Drawing {
  id: number;
  layer: DrawLayer;
  shape: DrawShape;
  width: number;
  filled: boolean;
  /** Copper drawings: the solder mask is open over them. */
  mask_open?: boolean;
}

const CIRCLE_STEPS = 36;

/** The area of a closed shape as a polygon, as the backend computes it; null for lines and text. */
export function drawingArea(shape: DrawShape): Point[] | null {
  switch (shape.kind) {
    case "polygon":
      return shape.points;
    case "rect":
      return [shape.a, { x: shape.b.x, y: shape.a.y }, shape.b, { x: shape.a.x, y: shape.b.y }];
    case "circle":
      return [...Array(CIRCLE_STEPS).keys()].map((step) => {
        const angle = (step / CIRCLE_STEPS) * Math.PI * 2;
        return {
          x: shape.center.x + Math.round(shape.radius * Math.cos(angle)),
          y: shape.center.y + Math.round(shape.radius * Math.sin(angle)),
        };
      });
    default:
      return null;
  }
}

/** Rough box of a line of text: letters are about 0.8 of the height wide. */
function textBox(shape: { at: Point; text: string; height: number }): [Point, Point] {
  const half = (shape.text.length * shape.height * 0.8) / 2;
  return [
    { x: shape.at.x - half, y: shape.at.y - shape.height },
    { x: shape.at.x + half, y: shape.at.y },
  ];
}

export function shiftShape(shape: DrawShape, delta: Point | null): DrawShape {
  if (!delta) return shape;
  const move = (p: Point) => ({ x: p.x + delta.x, y: p.y + delta.y });
  switch (shape.kind) {
    case "line":
    case "polygon":
      return { ...shape, points: shape.points.map(move) };
    case "rect":
      return { ...shape, a: move(shape.a), b: move(shape.b) };
    case "circle":
      return { ...shape, center: move(shape.center) };
    case "text":
      return { ...shape, at: move(shape.at) };
    case "graphic":
      return { ...shape, shapes: shape.shapes.map((piece) => piece.map((contour) => contour.map(move))) };
  }
}

/** The drawing under the cursor on a shown layer, the last drawn first. */
/** The drawing under a point. With `areas` false, only lines, outlines, texts and graphics count, not the inside of a filled area. */
export function hitDrawing(drawings: Drawing[], p: Point, tolerance: number, shown: ReadonlySet<DrawLayer>, areas = true): number | null {
  for (const drawing of [...drawings].reverse()) {
    if (!shown.has(drawing.layer)) continue;
    const reach = drawing.width / 2 + tolerance;
    const { shape } = drawing;
    if (shape.kind === "line") {
      for (let i = 1; i < shape.points.length; i++) {
        if (distanceToSegment(p, shape.points[i - 1] as Point, shape.points[i] as Point) <= reach) return drawing.id;
      }
      continue;
    }
    if (shape.kind === "text") {
      const [min, max] = textBox(shape);
      if (p.x >= min.x - tolerance && p.x <= max.x + tolerance && p.y >= min.y - tolerance && p.y <= max.y + tolerance) {
        return drawing.id;
      }
      continue;
    }
    if (shape.kind === "graphic") {
      const [min, max] = graphicBox(shape.shapes);
      if (p.x >= min.x - tolerance && p.x <= max.x + tolerance && p.y >= min.y - tolerance && p.y <= max.y + tolerance) {
        return drawing.id;
      }
      continue;
    }
    const area = drawingArea(shape);
    if (!area) continue;
    if (areas && (drawing.filled || drawing.layer === "keepout") && pointInPolygon(p, area)) return drawing.id;
    for (let i = 0; i < area.length; i++) {
      if (distanceToSegment(p, area[i] as Point, area[(i + 1) % area.length] as Point) <= reach) return drawing.id;
    }
  }
  return null;
}

/** Every point of a drawing, for boxes and fitting the view. */
export function drawingPoints(drawing: Drawing): Point[] {
  const { shape } = drawing;
  if (shape.kind === "text") return textBox(shape);
  if (shape.kind === "line") return shape.points;
  if (shape.kind === "graphic") return graphicBox(shape.shapes);
  return drawingArea(shape) ?? [];
}

function outline(ctx: CanvasRenderingContext2D, points: Point[], close: boolean) {
  ctx.beginPath();
  points.forEach((p, i) => (i === 0 ? ctx.moveTo(toMm(p.x), toMm(p.y)) : ctx.lineTo(toMm(p.x), toMm(p.y))));
  if (close) ctx.closePath();
}

/** Draws the drawings of the shown layers; keepouts hatched, as nothing may go there. */
/**
 * Paints one drawing opaque in one colour, in millimetres, as the 3D view
 * puts it on the board: lines and outlines stroked, areas, text and
 * graphics filled, bottom text and graphics mirrored like in the editor.
 */
export function paintDrawing(ctx: CanvasRenderingContext2D, drawing: Drawing, color: string, font: string) {
  const shape = drawing.shape;
  ctx.save();
  ctx.lineCap = "round";
  ctx.lineJoin = "round";
  ctx.strokeStyle = color;
  ctx.fillStyle = color;
  ctx.lineWidth = toMm(drawing.width);
  if (shape.kind === "line") {
    outline(ctx, shape.points, false);
    ctx.stroke();
  } else if (shape.kind === "text") {
    ctx.font = `${toMm(shape.height)}px ${font}`;
    ctx.textAlign = "center";
    ctx.textBaseline = "alphabetic";
    ctx.translate(toMm(shape.at.x), toMm(shape.at.y));
    if (isBottom(drawing.layer)) ctx.scale(-1, 1);
    ctx.fillText(shape.text, 0, 0);
  } else if (shape.kind === "graphic") {
    fillGraphic(ctx, shape.shapes, isBottom(drawing.layer));
  } else {
    const area = drawingArea(shape);
    if (area) {
      outline(ctx, area, true);
      if (drawing.filled) ctx.fill();
      else ctx.stroke();
    }
  }
  ctx.restore();
}

export function renderDrawings(
  ctx: CanvasRenderingContext2D,
  drawings: Drawing[],
  shown: ReadonlySet<DrawLayer>,
  options: { selection: ReadonlySet<number>; delta: (id: number) => Point | null; pixel: number; font: string; selected: string },
) {
  ctx.save();
  ctx.lineCap = "round";
  ctx.lineJoin = "round";
  for (const drawing of drawings) {
    if (!shown.has(drawing.layer)) continue;
    const selected = options.selection.has(drawing.id);
    const style = selected ? options.selected : DRAW_COLORS[drawing.layer];
    const shape = shiftShape(drawing.shape, options.delta(drawing.id));
    ctx.strokeStyle = style;
    ctx.fillStyle = style;
    ctx.lineWidth = Math.max(toMm(drawing.width), options.pixel);
    if (shape.kind === "line") {
      outline(ctx, shape.points, false);
      ctx.stroke();
      continue;
    }
    if (shape.kind === "text") {
      ctx.font = `${toMm(shape.height)}px ${options.font}`;
      ctx.textAlign = "center";
      ctx.textBaseline = "alphabetic";
      ctx.save();
      ctx.translate(toMm(shape.at.x), toMm(shape.at.y));
      // Text on the bottom side reads mirrored from above.
      if (isBottom(drawing.layer)) ctx.scale(-1, 1);
      ctx.fillText(shape.text, 0, 0);
      ctx.restore();
      continue;
    }
    if (shape.kind === "graphic") {
      ctx.globalAlpha = selected ? 1 : 0.85;
      // Like text, a graphic on the bottom side reads mirrored from above.
      fillGraphic(ctx, shape.shapes, isBottom(drawing.layer));
      ctx.globalAlpha = 1;
      continue;
    }
    const area = drawingArea(shape);
    if (!area) continue;
    outline(ctx, area, true);
    if (drawing.layer === "keepout") {
      ctx.globalAlpha = 0.18;
      ctx.fill();
      ctx.globalAlpha = 1;
      ctx.lineWidth = (selected ? 3 : 1.5) * options.pixel;
      ctx.setLineDash([5 * options.pixel, 3 * options.pixel]);
      ctx.stroke();
      ctx.setLineDash([]);
    } else if (drawing.filled) {
      ctx.globalAlpha = 0.6;
      ctx.fill();
      ctx.globalAlpha = 1;
      if (selected) {
        ctx.lineWidth = 2 * options.pixel;
        ctx.stroke();
      }
    } else {
      ctx.stroke();
    }
  }
  ctx.restore();
}
