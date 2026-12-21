// Drawing of manufacturing files in the Gerber view: which layers, in which
// order and colour, and how one object is painted. Coordinates in nanometres,
// Y pointing down as on the board.
import { TFunction } from "i18next";
import type { Point } from "../schematic/types";
import type { MacroPart, Aperture, GerberObject, Layer, Side } from "./types";

export const NM_PER_MM = 1_000_000;

/** Looking at the board from above or from below (mirrored). */
export type ViewSide = "top" | "bottom";

export interface Camera {
  /** Pixels per millimetre. */
  scale: number;
  ox: number;
  oy: number;
}

/** A board point on the screen. From below, the board is mirrored left to right. */
export function toScreen(camera: Camera, side: ViewSide, p: Point): [number, number] {
  const x = (p.x / NM_PER_MM) * camera.scale;
  return [side === "bottom" ? camera.ox - x : camera.ox + x, camera.oy + (p.y / NM_PER_MM) * camera.scale];
}

/** A screen point on the board. */
export function toBoard(camera: Camera, side: ViewSide, x: number, y: number): Point {
  const bx = side === "bottom" ? camera.ox - x : x - camera.ox;
  return { x: Math.round((bx / camera.scale) * NM_PER_MM), y: Math.round(((y - camera.oy) / camera.scale) * NM_PER_MM) };
}

function sideOf(layer: Layer): Side | null {
  return "side" in layer ? layer.side : null;
}

/** Shown when the view opens: copper, silkscreen of the side looked at, outline and drills. */
export function visibleAtStart(layer: Layer, side: ViewSide): boolean {
  switch (layer.kind) {
    case "copper":
    case "outline":
    case "drill":
      return true;
    case "silk":
      return layer.side === side;
    default:
      return false;
  }
}

/** Distinct colours that stay readable on the dark drawing area. */
export function layerColor(layer: Layer): string {
  switch (layer.kind) {
    case "copper": {
      if (layer.side === "top") return "#e05a47";
      if (layer.side === "bottom") return "#4f86e8";
      const inner = ["#d9a43a", "#9c6ade", "#3fb7a0", "#c96fa6", "#8fae3e", "#d97c3a"];
      return inner[(layer.number - 2) % inner.length] ?? "#d9a43a";
    }
    case "mask":
      return "#35b06a";
    case "silk":
      return "#f2f2f2";
    case "paste":
      return "#a8a8a8";
    case "outline":
      return "#f2d930";
    case "drill":
      return layer.plated ? "#ffffff" : "#ff9f40";
    default:
      return "#bbbbbb";
  }
}

/** The order of painting, far side first; drills and the outline on top. */
export function paintOrder(layers: Layer[], side: ViewSide): Layer[] {
  const far: Side = side === "top" ? "bottom" : "top";
  const rank = (layer: Layer): number => {
    const own = sideOf(layer);
    const kindRank = { paste: 0, copper: 1, mask: 2, silk: 3 } as Record<string, number>;
    if (layer.kind === "outline") return 100;
    if (layer.kind === "drill") return 101;
    if (layer.kind === "other") return 99;
    if (own === "inner") return 20 + (layer.kind === "copper" ? layer.number : 0);
    const base = own === far ? 0 : 50;
    // On the far side the order inside is reversed: its silkscreen is furthest away.
    const inner = kindRank[layer.kind] ?? 0;
    return base + (own === far ? 3 - inner : inner);
  };
  return [...layers].sort((a, b) => rank(a) - rank(b));
}

/** The name of a layer in the user's language. */
export function layerTitle(t: TFunction, layer: Layer): string {
  switch (layer.kind) {
    case "copper":
      return t("gerberView.kind.copper", { number: layer.number, side: t(`gerberView.side.${layer.side}`) });
    case "mask":
    case "silk":
    case "paste":
      return t(`gerberView.kind.${layer.kind}`, { side: t(`gerberView.side.${layer.side}`) });
    case "drill":
      return t(layer.plated ? "gerberView.kind.drillPlated" : "gerberView.kind.drillNonPlated");
    case "outline":
      return t("gerberView.kind.outline");
    default:
      return t("gerberView.kind.other");
  }
}

/** The smallest rectangle around everything that was read, or null. */
export function extent(layers: Layer[]): { min: Point; max: Point } | null {
  let min = { x: Infinity, y: Infinity };
  let max = { x: -Infinity, y: -Infinity };
  const add = (p: Point, r = 0) => {
    min = { x: Math.min(min.x, p.x - r), y: Math.min(min.y, p.y - r) };
    max = { x: Math.max(max.x, p.x + r), y: Math.max(max.y, p.y + r) };
  };
  for (const layer of layers) {
    const content = layer.content;
    if (content.format === "gerber") {
      for (const object of content.objects) {
        if (object.kind === "line") {
          add(object.a);
          add(object.b);
        } else if (object.kind === "flash") add(object.at);
        else object.points.forEach((p) => add(p));
      }
    } else if (content.format === "drill") {
      content.holes.forEach((hole) => {
        add(hole.at, hole.diameter / 2);
        if (hole.to) add(hole.to, hole.diameter / 2);
      });
    }
  }
  return Number.isFinite(min.x) ? { min, max } : null;
}

function apertureSize(aperture: Aperture | undefined): [number, number] {
  if (!aperture) return [0, 0];
  if (aperture.shape === "circle" || aperture.shape === "polygon") return [aperture.diameter, aperture.diameter];
  if (aperture.shape === "macro") {
    const reach = aperture.parts.flatMap((part) => {
      if (part.part === "outline") return part.points.map((p) => Math.max(Math.abs(p.x), Math.abs(p.y)));
      const [ends, r] = part.part === "disc" ? [[part.at], part.diameter / 2] : [[part.a, part.b], part.width / 2];
      return ends.map((p) => Math.max(Math.abs(p.x), Math.abs(p.y)) + r);
    });
    const size = 2 * Math.max(0, ...reach);
    return [size, size];
  }
  return [aperture.width, aperture.height];
}

/** Fills the parts of a macro one by one: together in one path, overlapping parts could cancel out. */
function fillMacro(ctx: CanvasRenderingContext2D, parts: MacroPart[], scale: number, mirror: boolean) {
  const s = scale / NM_PER_MM;
  const at = (p: Point): [number, number] => [(mirror ? -p.x : p.x) * s, p.y * s];
  for (const part of parts) {
    ctx.beginPath();
    if (part.part === "disc") {
      const [x, y] = at(part.at);
      ctx.arc(x, y, (part.diameter / 2) * s, 0, Math.PI * 2);
    } else {
      let points = part.part === "outline" ? part.points : [];
      if (part.part === "stroke") {
        const length = Math.hypot(part.b.x - part.a.x, part.b.y - part.a.y) || 1;
        const nx = (-(part.b.y - part.a.y) / length) * (part.width / 2);
        const ny = ((part.b.x - part.a.x) / length) * (part.width / 2);
        points = [
          { x: part.a.x + nx, y: part.a.y + ny },
          { x: part.b.x + nx, y: part.b.y + ny },
          { x: part.b.x - nx, y: part.b.y - ny },
          { x: part.a.x - nx, y: part.a.y - ny },
        ];
      }
      points.forEach((p, i) => (i === 0 ? ctx.moveTo(...at(p)) : ctx.lineTo(...at(p))));
      ctx.closePath();
    }
    ctx.fill();
  }
}

/** The outline of a flashed aperture around (0, 0), in nanometres. */
function flashPath(ctx: CanvasRenderingContext2D, aperture: Aperture, scale: number, mirror: boolean) {
  const s = scale / NM_PER_MM;
  switch (aperture.shape) {
    case "circle":
      ctx.arc(0, 0, (aperture.diameter / 2) * s, 0, Math.PI * 2);
      break;
    case "rect":
      ctx.rect((-aperture.width / 2) * s, (-aperture.height / 2) * s, aperture.width * s, aperture.height * s);
      break;
    case "obround": {
      const w = aperture.width * s;
      const h = aperture.height * s;
      const r = Math.min(w, h) / 2;
      ctx.roundRect(-w / 2, -h / 2, w, h, r);
      break;
    }
    case "polygon": {
      const r = (aperture.diameter / 2) * s;
      // Angles in the file turn counter-clockwise with Y up. On screen Y points
      // down, which negates them; seen from below, x is mirrored as well.
      for (let i = 0; i < aperture.vertices; i++) {
        const a = ((aperture.rotation + (i * 360) / aperture.vertices) * Math.PI) / 180;
        const angle = mirror ? Math.PI + a : -a;
        const x = r * Math.cos(angle);
        const y = r * Math.sin(angle);
        if (i === 0) ctx.moveTo(x, y);
        else ctx.lineTo(x, y);
      }
      ctx.closePath();
      break;
    }
  }
}

/** Paints one object in the current colour; clear objects remove what is under them. */
export function paintObject(
  ctx: CanvasRenderingContext2D,
  camera: Camera,
  side: ViewSide,
  apertures: Aperture[],
  object: GerberObject,
) {
  ctx.globalCompositeOperation = object.dark ? "source-over" : "destination-out";
  ctx.beginPath();
  if (object.kind === "region") {
    object.points.forEach((p, i) => {
      const [x, y] = toScreen(camera, side, p);
      if (i === 0) ctx.moveTo(x, y);
      else ctx.lineTo(x, y);
    });
    ctx.closePath();
    ctx.fill();
    return;
  }
  const aperture = apertures[object.aperture];
  if (!aperture) return;
  if (object.kind === "flash") {
    const [x, y] = toScreen(camera, side, object.at);
    ctx.save();
    ctx.translate(x, y);
    if (aperture.shape === "macro") {
      fillMacro(ctx, aperture.parts, camera.scale, side === "bottom");
      ctx.restore();
      return;
    }
    flashPath(ctx, aperture, camera.scale, side === "bottom");
    ctx.restore();
    ctx.fill();
    return;
  }
  const [ax, ay] = toScreen(camera, side, object.a);
  const [bx, by] = toScreen(camera, side, object.b);
  if (aperture.shape === "circle") {
    ctx.lineCap = "round";
    ctx.lineWidth = Math.max((aperture.diameter / NM_PER_MM) * camera.scale, 0.5);
    ctx.moveTo(ax, ay);
    ctx.lineTo(bx, by);
    ctx.stroke();
    return;
  }
  // Any other aperture drawn along a line sweeps its bounding rectangle.
  const [w, h] = apertureSize(aperture);
  const hw = ((w / NM_PER_MM) * camera.scale) / 2;
  const hh = ((h / NM_PER_MM) * camera.scale) / 2;
  const corners: [number, number][] = [];
  for (const [cx, cy] of [
    [ax, ay],
    [bx, by],
  ] as const) {
    corners.push([cx - hw, cy - hh], [cx + hw, cy - hh], [cx + hw, cy + hh], [cx - hw, cy + hh]);
  }
  convexHull(corners).forEach(([x, y], i) => (i === 0 ? ctx.moveTo(x, y) : ctx.lineTo(x, y)));
  ctx.closePath();
  ctx.fill();
}

/** Monotone chain convex hull. */
export function convexHull(points: [number, number][]): [number, number][] {
  const sorted = [...points].sort((a, b) => a[0] - b[0] || a[1] - b[1]);
  if (sorted.length < 3) return sorted;
  const cross = (o: [number, number], a: [number, number], b: [number, number]) =>
    (a[0] - o[0]) * (b[1] - o[1]) - (a[1] - o[1]) * (b[0] - o[0]);
  const lower: [number, number][] = [];
  for (const p of sorted) {
    while (lower.length >= 2 && cross(lower[lower.length - 2]!, lower[lower.length - 1]!, p) <= 0) lower.pop();
    lower.push(p);
  }
  const upper: [number, number][] = [];
  for (const p of [...sorted].reverse()) {
    while (upper.length >= 2 && cross(upper[upper.length - 2]!, upper[upper.length - 1]!, p) <= 0) upper.pop();
    upper.push(p);
  }
  return [...lower.slice(0, -1), ...upper.slice(0, -1)];
}

/** Distance between two board points in millimetres. */
export function distanceMm(a: Point, b: Point): { dx: number; dy: number; d: number } {
  const dx = (b.x - a.x) / NM_PER_MM;
  const dy = (b.y - a.y) / NM_PER_MM;
  return { dx, dy, d: Math.hypot(dx, dy) };
}
