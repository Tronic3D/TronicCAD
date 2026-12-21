// Draws a footprint's pads and drawing on a canvas: in the footprint editor
// and as small pictures. Lengths in nanometres, Y down, like the board.
import { DRAW_COLORS } from "../pcb/drawings";
import { padBounds, traceHole, tracePad } from "../pcb/padShape";
import type { PadDef } from "../designer/model";
import type { Point } from "../pcb/types";
import type { BodySpec, FootprintGraphic, FootprintLayer, FootprintShape, Opening } from "./types";

export const NM = 1_000_000;

export const LAYER_COLORS: Record<FootprintLayer, string> = {
  silk: "#f2f2ea",
  fab: "#8fa0b3",
  courtyard: "#ff5fd2",
};
const COPPER = "#d4b45a";
const COPPER_THT = "#c79a3a";
const DRILL = "#101216";
const SELECTED = "#ffd166";

/** From footprint space to the canvas: pixels per nanometre and the origin. */
export interface FootprintView {
  scale: number;
  ox: number;
  oy: number;
}

export const toScreen = (view: FootprintView, p: Point) => ({ x: view.ox + p.x * view.scale, y: view.oy + p.y * view.scale });
export const fromScreen = (view: FootprintView, x: number, y: number): Point => ({ x: (x - view.ox) / view.scale, y: (y - view.oy) / view.scale });

/** Points of an arc from start to end with growing angle, Y down. */
export function arcPoints(center: Point, radius: number, startDeg: number, endDeg: number, steps = 36): Point[] {
  let sweep = endDeg - startDeg;
  if (sweep <= 0) sweep += 360;
  const count = Math.max(2, Math.ceil((steps * sweep) / 360));
  return Array.from({ length: count + 1 }, (_, i) => {
    const angle = ((startDeg + (sweep * i) / count) * Math.PI) / 180;
    return { x: center.x + radius * Math.cos(angle), y: center.y + radius * Math.sin(angle) };
  });
}

/** Every point a shape reaches, for fitting and hit tests. */
export function shapePoints(shape: FootprintShape): Point[] {
  switch (shape.type) {
    case "line":
    case "polygon":
      return shape.points;
    case "rect":
      return [shape.a, shape.b, { x: shape.a.x, y: shape.b.y }, { x: shape.b.x, y: shape.a.y }];
    case "circle":
      return [
        { x: shape.center.x - shape.radius, y: shape.center.y - shape.radius },
        { x: shape.center.x + shape.radius, y: shape.center.y + shape.radius },
      ];
    case "arc":
      return arcPoints(shape.center, shape.radius, shape.start_deg, shape.end_deg);
    case "text":
      return [
        { x: shape.at.x - (shape.text.length * shape.height) / 2, y: shape.at.y - shape.height },
        { x: shape.at.x + (shape.text.length * shape.height) / 2, y: shape.at.y },
      ];
  }
}

export function drawShape(ctx: CanvasRenderingContext2D, view: FootprintView, graphic: FootprintGraphic, color: string) {
  const { shape } = graphic;
  ctx.strokeStyle = color;
  ctx.fillStyle = color;
  ctx.lineWidth = Math.max(1, graphic.width * view.scale);
  ctx.lineCap = "round";
  ctx.lineJoin = "round";
  const path = (points: Point[], close: boolean) => {
    ctx.beginPath();
    points.forEach((p, i) => {
      const s = toScreen(view, p);
      if (i === 0) ctx.moveTo(s.x, s.y);
      else ctx.lineTo(s.x, s.y);
    });
    if (close) ctx.closePath();
  };
  switch (shape.type) {
    case "line":
      path(shape.points, false);
      ctx.stroke();
      break;
    case "polygon":
      path(shape.points, true);
      if (shape.filled) ctx.fill();
      ctx.stroke();
      break;
    case "rect":
      path([shape.a, { x: shape.b.x, y: shape.a.y }, shape.b, { x: shape.a.x, y: shape.b.y }], true);
      if (shape.filled) ctx.fill();
      ctx.stroke();
      break;
    case "circle": {
      const c = toScreen(view, shape.center);
      ctx.beginPath();
      ctx.arc(c.x, c.y, shape.radius * view.scale, 0, Math.PI * 2);
      if (shape.filled) ctx.fill();
      ctx.stroke();
      break;
    }
    case "arc":
      path(arcPoints(shape.center, shape.radius, shape.start_deg, shape.end_deg), false);
      ctx.stroke();
      break;
    case "text": {
      const p = toScreen(view, shape.at);
      const px = Math.max(4, shape.height * view.scale);
      ctx.font = `${px}px "Segoe UI", sans-serif`;
      ctx.textAlign = "center";
      ctx.textBaseline = "bottom";
      ctx.fillText(shape.text, p.x, p.y);
      break;
    }
  }
}

export function drawPad(ctx: CanvasRenderingContext2D, view: FootprintView, pad: PadDef, selected: boolean, numbers: boolean) {
  const c = toScreen(view, pad.at);
  const w = pad.size.x * view.scale;
  const h = pad.size.y * view.scale;
  ctx.fillStyle = selected ? SELECTED : pad.drill ? COPPER_THT : COPPER;
  ctx.beginPath();
  tracePad(ctx, pad, c.x, c.y, view.scale);
  ctx.fill();
  if (pad.drill) {
    ctx.fillStyle = DRILL;
    ctx.beginPath();
    traceHole(ctx, pad, c.x, c.y, view.scale);
    ctx.fill();
  }
  if (numbers && Math.min(w, h) >= 9 && pad.number) {
    // Light over a hole, where dark text would vanish.
    ctx.fillStyle = pad.drill ? "#ffffff" : "#1a1405";
    ctx.font = `${Math.min(14, Math.min(w, h) * 0.6)}px "Segoe UI", sans-serif`;
    ctx.textAlign = "center";
    ctx.textBaseline = "middle";
    ctx.fillText(pad.number, c.x, c.y);
  }
}

/** An opening in mask or paste, dashed over the pads. */
export function drawOpening(ctx: CanvasRenderingContext2D, view: FootprintView, opening: Opening) {
  const c = toScreen(view, opening.at);
  ctx.strokeStyle = DRAW_COLORS[opening.layer === "mask" ? "mask_top" : "paste_top"];
  ctx.lineWidth = 1;
  ctx.setLineDash([3, 2]);
  ctx.beginPath();
  tracePad(ctx, opening, c.x, c.y, view.scale);
  ctx.stroke();
  ctx.setLineDash([]);
}

/** The box around pads and graphics, at least a millimetre. */
export function footprintBounds(pads: PadDef[], graphics: FootprintGraphic[]) {
  const points: Point[] = [];
  for (const pad of pads) {
    const box = padBounds(pad);
    points.push({ x: box.minX, y: box.minY }, { x: box.maxX, y: box.maxY });
  }
  for (const graphic of graphics) points.push(...shapePoints(graphic.shape));
  if (points.length === 0) return { minX: -NM, minY: -NM, maxX: NM, maxY: NM };
  const xs = points.map((p) => p.x);
  const ys = points.map((p) => p.y);
  return { minX: Math.min(...xs), minY: Math.min(...ys), maxX: Math.max(...xs), maxY: Math.max(...ys) };
}

/** The view that shows the whole footprint in a canvas of this size. */
export function fitView(pads: PadDef[], graphics: FootprintGraphic[], width: number, height: number, margin = 24): FootprintView {
  const b = footprintBounds(pads, graphics);
  const scale = Math.min((width - 2 * margin) / Math.max(b.maxX - b.minX, NM), (height - 2 * margin) / Math.max(b.maxY - b.minY, NM));
  return { scale, ox: width / 2 - ((b.minX + b.maxX) / 2) * scale, oy: height / 2 - ((b.minY + b.maxY) / 2) * scale };
}

/** A small top view: graphics under the pads, as on the board. */
export function drawFootprintPicture(ctx: CanvasRenderingContext2D, width: number, height: number, pads: PadDef[], graphics: FootprintGraphic[]) {
  ctx.fillStyle = "#16181d";
  ctx.fillRect(0, 0, width, height);
  const view = fitView(pads, graphics, width, height, 10);
  for (const graphic of graphics) if (graphic.layer !== "courtyard") drawShape(ctx, view, graphic, LAYER_COLORS[graphic.layer]);
  for (const pad of pads) drawPad(ctx, view, pad, false, true);
}

/** A small 3D picture: the body as a box over the pads, seen at an angle. */
export function drawBodyPicture(ctx: CanvasRenderingContext2D, width: number, height: number, pads: PadDef[], body: BodySpec) {
  ctx.fillStyle = "#16181d";
  ctx.fillRect(0, 0, width, height);
  const xs = pads.map((pad) => Math.abs(pad.at.x) + pad.size.x / 2);
  const ys = pads.map((pad) => Math.abs(pad.at.y) + pad.size.y / 2);
  const reach = Math.max(...xs, ...ys, body.width / 2, body.length / 2, body.height, NM);
  const scale = (Math.min(width, height) * 0.4) / reach;
  const p = (x: number, y: number, z: number) => [width / 2 + (x - y) * 0.87 * scale, height / 2 + 10 + (x + y) * 0.5 * scale - z * scale] as const;
  const face = (points: (readonly [number, number])[], color: string) => {
    ctx.fillStyle = color;
    ctx.beginPath();
    points.forEach(([x, y], i) => (i === 0 ? ctx.moveTo(x, y) : ctx.lineTo(x, y)));
    ctx.closePath();
    ctx.fill();
  };
  for (const pad of pads) {
    const [x0, x1, y0, y1] = [pad.at.x - pad.size.x / 2, pad.at.x + pad.size.x / 2, pad.at.y - pad.size.y / 2, pad.at.y + pad.size.y / 2];
    face([p(x0, y0, 0), p(x1, y0, 0), p(x1, y1, 0), p(x0, y1, 0)], COPPER);
  }
  const [r, g, b] = body.color;
  const shade = (k: number) => `rgb(${Math.round(Math.min(255, r * k + 18))}, ${Math.round(Math.min(255, g * k + 18))}, ${Math.round(Math.min(255, b * k + 18))})`;
  const [w, l, h] = [body.width / 2, body.length / 2, body.height];
  face([p(-w, l, 0), p(w, l, 0), p(w, l, h), p(-w, l, h)], shade(0.8));
  face([p(w, -l, 0), p(w, l, 0), p(w, l, h), p(w, -l, h)], shade(1.0));
  face([p(-w, -l, h), p(w, -l, h), p(w, l, h), p(-w, l, h)], shade(1.35));
}
