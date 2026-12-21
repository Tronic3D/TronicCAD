// Draws a schematic with Canvas 2D (docs/adr/0001-schematic-rendering.md).
// Independent of React: it turns a scene into pixels and keeps no state.
import { CROSSHAIR_ARM } from "../components/grid";
import {
  Camera,
  componentBounds,
  GRID,
  labelBounds,
  place,
  pinInnerEnd,
  Rect,
  rectsOverlap,
  screenToWorld,
  toGrid,
} from "./geometry";
import type { FrameDrawing } from "./frame";
import { isRecording } from "./printout";
import { MIN_TEXT_PX, TextField, textAnchor } from "./texts";
import { Clip, Component, Graphic, Label, PinDef, Point, Rotation, SchematicView, Segment, SymbolDef, Violation } from "./types";
import { shownReference, symbolOf } from "./units";

const FONT = '"Segoe UI", "Microsoft YaHei UI", "PingFang SC", "Noto Sans CJK SC", sans-serif';

const SCREEN = {
  frame: "#7d848e",
  background: "#16181d",
  grid: "#4a4f58",
  wire: "#35c6a8",
  bus: "#6aa8ff",
  symbol: "#e6eef0",
  pin: "#93a8af",
  pinText: "#93a8af",
  reference: "#f0a35e",
  value: "#c4d3d7",
  label: "#7fe3cf",
  global: "#f0a35e",
  block: "#b49cff",
  selected: "#ffd166",
  highlight: "#ffffff",
  error: "#f0776c",
  warning: "#ffd166",
  ghost: "#9aa3ad",
  box: "#4c8df0",
  noConnect: "#f0776c",
  crosshair: "#f7c21a",
};

/** Colours on white paper, for PDF and printing. */
const PAPER: typeof SCREEN = {
  frame: "#000000",
  background: "#ffffff",
  grid: "#ffffff",
  wire: "#00664f",
  bus: "#1f4fbf",
  symbol: "#000000",
  pin: "#333333",
  pinText: "#333333",
  reference: "#7a3f00",
  value: "#333333",
  label: "#00664f",
  global: "#7a3f00",
  block: "#5b3fa0",
  selected: "#000000",
  highlight: "#000000",
  error: "#b00020",
  warning: "#8a6d00",
  ghost: "#666666",
  box: "#00664f",
  noConnect: "#b00020",
  crosshair: "#000000",
};

let color = SCREEN;

/** A logo for the title block: the picture on screen, the file for a record. */
export interface FrameLogo {
  image: CanvasImageSource | null;
  width: number;
  height: number;
  mime: string;
  data: string;
}

export interface SceneOptions {
  /** White paper without grid, for PDF and printing. */
  paper?: boolean;
  /** Grid size in nanometres (setting `schematic_grid`); 50 mil if not given. */
  grid?: number;
  frame?: FrameDrawing | null;
  logo?: FrameLogo | null;
}

/** Capital height to font size: Noto and Segoe UI have capitals of about 0.714 em. */
const CAP = 0.714;

/** The drawing frame and title block, in sheet coordinates. */
function drawFrame(ctx: CanvasRenderingContext2D, frame: FrameDrawing, logo: FrameLogo | null | undefined) {
  ctx.strokeStyle = color.frame;
  ctx.fillStyle = color.frame;
  ctx.lineCap = "butt";
  for (const line of frame.lines) {
    ctx.lineWidth = toGrid(line.width);
    ctx.beginPath();
    ctx.moveTo(toGrid(line.a.x), toGrid(line.a.y));
    ctx.lineTo(toGrid(line.b.x), toGrid(line.b.y));
    ctx.stroke();
  }
  for (const text of frame.texts) {
    ctx.font = `${text.bold ? "bold " : ""}${toGrid(text.height) / CAP}px ${FONT}`;
    ctx.textAlign = text.align === "middle" ? "center" : text.align === "end" ? "right" : "left";
    ctx.textBaseline = text.centered ? "middle" : "alphabetic";
    ctx.fillText(text.text, toGrid(text.at.x), toGrid(text.at.y));
  }
  if (frame.logo && logo && logo.width > 0 && logo.height > 0) {
    const [a, b] = frame.logo;
    const box = { x: toGrid(a.x), y: toGrid(a.y), w: toGrid(b.x - a.x), h: toGrid(b.y - a.y) };
    const factor = Math.min(box.w / logo.width, box.h / logo.height);
    const w = logo.width * factor;
    const h = logo.height * factor;
    const x = box.x + (box.w - w) / 2;
    const y = box.y + (box.h - h) / 2;
    if (isRecording(ctx)) ctx.recordImage(logo.mime, logo.data, x, y, w, h);
    else if (logo.image) ctx.drawImage(logo.image, x, y, w, h);
  }
}

export interface Overlay {
  selection: ReadonlySet<number>;
  highlight: { elements: ReadonlySet<number>; pins: Point[] } | null;
  violations: Violation[];
  /** Preview of the selection being moved, as an offset. */
  moveDelta: Point | null;
  /** Wire or bus being drawn. */
  routing: { points: Point[]; bus: boolean } | null;
  ghost: { symbol: SymbolDef; at: Point; rotation: Rotation; mirror: boolean } | null;
  /** Parts of a snippet hanging at the pointer, shifted by `delta`. */
  clip?: { clip: Clip; symbols: Record<string, SymbolDef>; delta: Point } | null;
  box: Rect | null;
  cursor: Point | null;
  /** How the cursor is drawn: a small cross or lines across the view. */
  crosshair?: "pointer" | "small" | "full";
  /** Reference or value being dragged, as its new offset from the part. */
  textDrag?: { id: number; field: TextField; offset: Point } | null;
}

interface Frame {
  ctx: CanvasRenderingContext2D;
  scale: number;
  visible: Rect;
}

export { MIN_TEXT_PX };

/**
 * Sets the font of `size` grid units; with the zoom `scale` given, at least
 * MIN_TEXT_PX on screen. Returns the size used, in grid units.
 */
export function setFont(ctx: CanvasRenderingContext2D, size: number, scale?: number): number {
  const used = scale ? Math.max(size, MIN_TEXT_PX / scale) : size;
  ctx.font = `${used}px ${FONT}`;
  return used;
}

function polyline(ctx: CanvasRenderingContext2D, points: Point[]) {
  points.forEach((p, i) => {
    if (i === 0) ctx.moveTo(toGrid(p.x), toGrid(p.y));
    else ctx.lineTo(toGrid(p.x), toGrid(p.y));
  });
}

function drawGraphic(ctx: CanvasRenderingContext2D, graphic: Graphic) {
  ctx.beginPath();
  switch (graphic.type) {
    case "line":
      polyline(ctx, graphic.points);
      ctx.stroke();
      break;
    case "polygon":
      polyline(ctx, graphic.points);
      ctx.closePath();
      if (graphic.filled) ctx.fill();
      ctx.stroke();
      break;
    case "rect":
      ctx.rect(
        toGrid(graphic.a.x),
        toGrid(graphic.a.y),
        toGrid(graphic.b.x - graphic.a.x),
        toGrid(graphic.b.y - graphic.a.y),
      );
      ctx.stroke();
      break;
    case "circle":
      ctx.arc(toGrid(graphic.center.x), toGrid(graphic.center.y), toGrid(graphic.radius), 0, Math.PI * 2);
      if (graphic.filled) ctx.fill();
      ctx.stroke();
      break;
    case "arc":
      ctx.arc(
        toGrid(graphic.center.x),
        toGrid(graphic.center.y),
        toGrid(graphic.radius),
        (graphic.start_deg * Math.PI) / 180,
        (graphic.end_deg * Math.PI) / 180,
      );
      ctx.stroke();
      break;
    case "text":
      // Drawn upright afterwards.
      break;
  }
}

function drawPinText(
  frame: Frame,
  pin: PinDef,
  at: Point,
  rotation: Rotation,
  mirror: boolean,
) {
  const { ctx, scale } = frame;
  if (scale < 6) return;
  const inner = place(pinInnerEnd(pin), at, rotation, mirror);
  const outer = place(pin.at, at, rotation, mirror);
  const dx = Math.sign(inner.x - outer.x);
  const dy = Math.sign(inner.y - outer.y);
  ctx.fillStyle = color.pinText;
  setFont(ctx, 0.85);
  if (!pin.hide_number) {
    ctx.textAlign = "center";
    ctx.textBaseline = "bottom";
    const midX = toGrid(outer.x + inner.x) / 2;
    const midY = toGrid(outer.y + inner.y) / 2;
    if (dy === 0) ctx.fillText(pin.number, midX, midY - 0.1);
    else {
      ctx.textAlign = "right";
      ctx.textBaseline = "middle";
      ctx.fillText(pin.number, midX - 0.2, midY);
    }
  }
  if (!pin.hide_name) {
    ctx.textBaseline = "middle";
    const x = toGrid(inner.x) + dx * 0.4;
    const y = toGrid(inner.y) + dy * 0.8;
    ctx.textAlign = dx > 0 ? "left" : dx < 0 ? "right" : "center";
    ctx.fillText(pin.name, x, y);
  }
}

/**
 * The marks of a pin's graphic style, in symbol space around the end of the
 * pin at the body, in the usual drawing. Returns where the pin line ends:
 * before the circle of an inverted pin, else at the body.
 */
export function drawPinStyle(ctx: CanvasRenderingContext2D, pin: PinDef): Point {
  const inner = pinInnerEnd(pin);
  const style = pin.style ?? "line";
  if (style === "line") return inner;
  // Unit along the pin into the body, and across it.
  const len = Math.hypot(inner.x - pin.at.x, inner.y - pin.at.y) || 1;
  const d = { x: (inner.x - pin.at.x) / len, y: (inner.y - pin.at.y) / len };
  const n = { x: -d.y, y: d.x };
  const g = (p: Point) => [toGrid(p.x), toGrid(p.y)] as const;
  const unit = GRID;
  const at = (along: number, across: number): Point => ({
    x: inner.x + d.x * along * unit + n.x * across * unit,
    y: inner.y + d.y * along * unit + n.y * across * unit,
  });
  const poly = (points: Point[], close = false) => {
    ctx.beginPath();
    points.forEach((p, i) => (i === 0 ? ctx.moveTo(...g(p)) : ctx.lineTo(...g(p))));
    if (close) ctx.closePath();
    ctx.stroke();
  };
  let end = inner;
  if (style === "inverted" || style === "inverted_clock") {
    const radius = 0.3;
    const center = at(-radius, 0);
    ctx.beginPath();
    ctx.arc(...g(center), radius, 0, Math.PI * 2);
    ctx.stroke();
    end = at(-2 * radius, 0);
  }
  if (style === "clock" || style === "inverted_clock") poly([at(0, -0.3), at(0.5, 0), at(0, 0.3)]);
  if (style === "falling_edge") poly([at(0, -0.3), at(-0.5, 0), at(0, 0.3)]);
  if (style === "input_low") poly([at(-0.7, 0), at(-0.7, 0.35), at(0, 0)]);
  if (style === "output_low") poly([at(0, 0.35), at(-0.7, 0)]);
  if (style === "non_logic") {
    const c = at(-0.4, 0);
    const k = 0.25 * unit;
    poly([{ x: c.x - k, y: c.y - k }, { x: c.x + k, y: c.y + k }]);
    poly([{ x: c.x - k, y: c.y + k }, { x: c.x + k, y: c.y - k }]);
  }
  return end;
}

export function drawSymbol(
  frame: Frame,
  symbol: SymbolDef,
  at: Point,
  rotation: Rotation,
  mirror: boolean,
  stroke: string,
) {
  const { ctx, scale } = frame;
  ctx.save();
  ctx.translate(toGrid(at.x), toGrid(at.y));
  ctx.rotate((rotation * Math.PI) / 180);
  if (mirror) ctx.scale(-1, 1);
  ctx.strokeStyle = stroke;
  ctx.fillStyle = stroke;
  ctx.lineWidth = 0.15;
  for (const graphic of symbol.graphics) drawGraphic(ctx, graphic);
  ctx.strokeStyle = color.pin;
  for (const pin of symbol.pins) {
    const end = drawPinStyle(ctx, pin);
    ctx.beginPath();
    ctx.moveTo(toGrid(pin.at.x), toGrid(pin.at.y));
    ctx.lineTo(toGrid(end.x), toGrid(end.y));
    ctx.stroke();
  }
  ctx.restore();

  // Text stays upright however the symbol is turned.
  for (const graphic of symbol.graphics) {
    if (graphic.type === "text") {
      const p = place(graphic.at, at, rotation, mirror);
      ctx.fillStyle = stroke;
      ctx.textAlign = "center";
      ctx.textBaseline = "middle";
      setFont(ctx, toGrid(graphic.size) * 1.2);
      ctx.fillText(graphic.text, toGrid(p.x), toGrid(p.y));
    }
  }
  if (scale >= 6) {
    for (const pin of symbol.pins) drawPinText(frame, pin, at, rotation, mirror);
  }
}

function drawComponent(
  frame: Frame,
  component: Component,
  symbol: SymbolDef,
  selected: boolean,
  dragged: { field: TextField; offset: Point } | null = null,
) {
  const { ctx, scale } = frame;
  drawSymbol(
    frame,
    symbol,
    component.at,
    component.rotation,
    component.mirror,
    selected ? color.selected : color.symbol,
  );
  if (scale < 3) return;
  const bounds = componentBounds(symbol, component);
  ctx.textBaseline = "middle";
  // Reference and value keep a readable size and their distance grows with it.
  const font = setFont(ctx, 1.1, scale);
  const gap = (font / 1.1) * 0.8;
  if (symbol.kind === "supply_port") {
    const above = component.rotation === 0 && symbol.pins[0]?.direction === "up";
    ctx.textAlign = "center";
    ctx.fillStyle = selected ? color.selected : color.global;
    ctx.fillText(
      component.value,
      toGrid(component.at.x),
      above ? toGrid(bounds.minY) - gap - 0.1 : toGrid(bounds.maxY) + gap + 0.1,
    );
    return;
  }
  ctx.textAlign = "left";
  for (const field of ["reference", "value"] as const) {
    const moved = dragged?.field === field ? dragged.offset : null;
    const anchor = textAnchor(component, symbol, field, scale, moved);
    const custom = moved ?? (field === "reference" ? component.reference_at : component.value_at);
    // A text moved away from its part is tied to it by a thin line while it is selected.
    if (custom && (selected || moved)) {
      ctx.strokeStyle = color.selected;
      ctx.lineWidth = 0.08;
      ctx.setLineDash([0.3, 0.3]);
      ctx.beginPath();
      ctx.moveTo(toGrid(component.at.x), toGrid(component.at.y));
      ctx.lineTo(toGrid(anchor.x), toGrid(anchor.y));
      ctx.stroke();
      ctx.setLineDash([]);
    }
    ctx.fillStyle = selected || moved ? color.selected : field === "reference" ? color.reference : color.value;
    ctx.fillText(field === "reference" ? shownReference(component) : component.value, toGrid(anchor.x), toGrid(anchor.y));
  }
}

function drawLabel(
  frame: Frame,
  label: Label,
  crossReference: string[] | undefined,
  style: string,
) {
  const { ctx, scale } = frame;
  const x = toGrid(label.at.x);
  const y = toGrid(label.at.y);
  ctx.save();
  ctx.translate(x, y);
  // Same mapping as labelSpace: 90 and 270 stand upright, 180 and 90 grow backwards.
  if (label.rotation === 90 || label.rotation === 270) ctx.rotate(-Math.PI / 2);
  const s = label.rotation === 90 || label.rotation === 180 ? -1 : 1;
  ctx.strokeStyle = style;
  ctx.fillStyle = style;
  ctx.lineWidth = 0.12;
  // The flag grows with the name when the name keeps a readable size.
  const grow = setFont(ctx, 1.1, scale) / 1.1;
  ctx.textBaseline = "bottom";
  ctx.textAlign = s < 0 ? "right" : "left";
  const textWidth = ctx.measureText(label.name).width;
  if (label.kind === "local") {
    ctx.fillText(label.name, 0.2 * s, -0.2);
  } else {
    const flagged = label.kind === "global";
    ctx.beginPath();
    ctx.moveTo(0, 0);
    const h = 0.8 * grow;
    ctx.lineTo(s * h, -h);
    ctx.lineTo(s * (1.4 * grow + textWidth), -h);
    ctx.lineTo(s * (flagged ? 2 * grow + textWidth : 1.4 * grow + textWidth), flagged ? 0 : h);
    if (flagged) ctx.lineTo(s * (1.4 * grow + textWidth), h);
    ctx.lineTo(s * h, h);
    ctx.closePath();
    ctx.stroke();
    ctx.textBaseline = "middle";
    ctx.fillText(label.name, s * 1.1 * grow, 0.05);
    if (crossReference?.length) {
      ctx.globalAlpha = 0.8;
      setFont(ctx, 0.85, scale);
      ctx.fillText(`[${crossReference.join(", ")}]`, s * (2.6 * grow + textWidth), 0.05);
      ctx.globalAlpha = 1;
    }
  }
  ctx.restore();
}

function segmentBounds(segment: Segment, margin: number): Rect {
  return {
    minX: Math.min(segment.a.x, segment.b.x) - margin,
    minY: Math.min(segment.a.y, segment.b.y) - margin,
    maxX: Math.max(segment.a.x, segment.b.x) + margin,
    maxY: Math.max(segment.a.y, segment.b.y) + margin,
  };
}

function drawGrid(frame: Frame, width: number, height: number, camera: Camera, grid: number) {
  const { ctx } = frame;
  // Dots on the grid, at least 12 pixels apart, so that their count stays bounded.
  const base = grid / GRID;
  const step = base * ([1, 2, 5, 10, 20, 50, 100].find((s) => s * base * camera.scale >= 12) ?? 200);
  const startX = Math.ceil(-camera.ox / camera.scale / step) * step;
  const startY = Math.ceil(-camera.oy / camera.scale / step) * step;
  const size = Math.max(1.4 / camera.scale, 0.05);
  ctx.fillStyle = color.grid;
  ctx.beginPath();
  for (let x = startX; x * camera.scale + camera.ox < width; x += step) {
    for (let y = startY; y * camera.scale + camera.oy < height; y += step) {
      ctx.rect(x - size / 2, y - size / 2, size, size);
    }
  }
  ctx.fill();
}

const offsetPoint = (p: Point, delta: Point | null): Point =>
  delta ? { x: p.x + delta.x, y: p.y + delta.y } : p;

/** Draws one frame. Sizes are in CSS pixels. */
export function drawScene(
  ctx: CanvasRenderingContext2D,
  width: number,
  height: number,
  pixelRatio: number,
  camera: Camera,
  view: SchematicView,
  overlay: Overlay,
  options: SceneOptions = {},
) {
  color = options.paper ? PAPER : SCREEN;
  try {
    drawSceneWith(ctx, width, height, pixelRatio, camera, view, overlay, options);
  } finally {
    color = SCREEN;
  }
}

function drawSceneWith(
  ctx: CanvasRenderingContext2D,
  width: number,
  height: number,
  pixelRatio: number,
  camera: Camera,
  view: SchematicView,
  overlay: Overlay,
  options: SceneOptions,
) {
  ctx.setTransform(1, 0, 0, 1, 0, 0);
  if (!options.paper) {
    ctx.fillStyle = color.background;
    ctx.fillRect(0, 0, width * pixelRatio, height * pixelRatio);
  }
  ctx.setTransform(
    pixelRatio * camera.scale,
    0,
    0,
    pixelRatio * camera.scale,
    pixelRatio * camera.ox,
    pixelRatio * camera.oy,
  );
  const topLeft = screenToWorld(camera, 0, 0);
  const bottomRight = screenToWorld(camera, width, height);
  // A wide margin keeps symbols and text whose position lies just outside.
  const margin = 4 * GRID;
  const visible: Rect = {
    minX: topLeft.x - margin,
    minY: topLeft.y - margin,
    maxX: bottomRight.x + margin,
    maxY: bottomRight.y + margin,
  };
  // On paper texts keep their real size: no minimum size on screen.
  const frame: Frame = { ctx, scale: options.paper ? 1e6 : camera.scale, visible };
  if (!options.paper) drawGrid(frame, width, height, camera, options.grid ?? GRID);
  if (options.frame) drawFrame(ctx, options.frame, options.logo);

  const { sheet, symbols } = view;
  const { selection, highlight, moveDelta } = overlay;
  const isMoved = (id: number) => moveDelta !== null && selection.has(id);
  const delta = (id: number) => (isMoved(id) ? moveDelta : null);

  // Blocks.
  for (const block of sheet.instances) {
    const at = offsetPoint(block.at, delta(block.id));
    const selected = selection.has(block.id);
    const blockSheet = view.sheets.find((entry) => entry.id === block.sheet);
    ctx.strokeStyle = selected ? color.selected : color.block;
    ctx.fillStyle = selected ? color.selected : color.block;
    ctx.lineWidth = 0.2;
    ctx.strokeRect(toGrid(at.x), toGrid(at.y), toGrid(block.size.x), toGrid(block.size.y));
    setFont(ctx, 1.2);
    ctx.textAlign = "left";
    ctx.textBaseline = "bottom";
    ctx.fillText(blockSheet?.name ?? "", toGrid(at.x), toGrid(at.y) - 0.3);
    setFont(ctx, 1);
    ctx.textBaseline = "middle";
    for (const port of block.ports) {
      const p = offsetPoint(at, port.at);
      ctx.fillRect(toGrid(p.x) - 0.25, toGrid(p.y) - 0.25, 0.5, 0.5);
      ctx.fillText(port.name, toGrid(p.x) + 0.6, toGrid(p.y));
    }
  }

  // Wires and buses.
  const drawSegments = (segments: Segment[], base: string, lineWidth: number) => {
    const groups = new Map<string, Segment[]>();
    for (const segment of segments) {
      const moved = delta(segment.id);
      const shown = moved
        ? { ...segment, a: offsetPoint(segment.a, moved), b: offsetPoint(segment.b, moved) }
        : segment;
      if (!rectsOverlap(segmentBounds(shown, 0), visible)) continue;
      const style = selection.has(segment.id)
        ? color.selected
        : highlight?.elements.has(segment.id)
          ? color.highlight
          : base;
      let group = groups.get(style);
      if (!group) groups.set(style, (group = []));
      group.push(shown);
    }
    ctx.lineWidth = lineWidth;
    ctx.lineCap = "round";
    for (const [style, group] of groups) {
      ctx.strokeStyle = style;
      ctx.beginPath();
      for (const segment of group) polyline(ctx, [segment.a, segment.b]);
      ctx.stroke();
    }
  };
  drawSegments(sheet.wires, color.wire, 0.2);
  drawSegments(sheet.buses, color.bus, 0.5);

  // Junction dots.
  ctx.fillStyle = color.wire;
  ctx.beginPath();
  for (const p of view.junctions) {
    ctx.moveTo(toGrid(p.x) + 0.35, toGrid(p.y));
    ctx.arc(toGrid(p.x), toGrid(p.y), 0.35, 0, Math.PI * 2);
  }
  ctx.fill();

  // Components.
  for (const component of sheet.components) {
    const symbol = symbolOf(symbols, component);
    if (!symbol) continue;
    const moved = delta(component.id);
    const shown = moved ? { ...component, at: offsetPoint(component.at, moved) } : component;
    if (!rectsOverlap(componentBounds(symbol, shown), visible)) continue;
    const dragged = overlay.textDrag?.id === component.id ? overlay.textDrag : null;
    drawComponent(frame, shown, symbol, selection.has(component.id), dragged);
  }

  // Labels.
  const crossReferences = new Map(view.cross_references.map((entry) => [entry.label, entry.sheets]));
  for (const label of sheet.labels) {
    const moved = delta(label.id);
    const shown = moved ? { ...label, at: offsetPoint(label.at, moved) } : label;
    if (!rectsOverlap(labelBounds(shown), visible)) continue;
    const style = selection.has(label.id)
      ? color.selected
      : highlight?.elements.has(label.id)
        ? color.highlight
        : label.kind === "global"
          ? color.global
          : label.kind === "hierarchical"
            ? color.block
            : color.label;
    drawLabel(frame, shown, crossReferences.get(label.id), style);
  }

  // No-connect markers.
  ctx.lineWidth = 0.2;
  for (const marker of sheet.no_connects) {
    const p = offsetPoint(marker.at, delta(marker.id));
    const x = toGrid(p.x);
    const y = toGrid(p.y);
    ctx.strokeStyle = selection.has(marker.id) ? color.selected : color.noConnect;
    ctx.beginPath();
    ctx.moveTo(x - 0.5, y - 0.5);
    ctx.lineTo(x + 0.5, y + 0.5);
    ctx.moveTo(x + 0.5, y - 0.5);
    ctx.lineTo(x - 0.5, y + 0.5);
    ctx.stroke();
  }
  for (const marker of sheet.junctions) {
    if (selection.has(marker.id)) {
      ctx.strokeStyle = color.selected;
      ctx.beginPath();
      ctx.arc(toGrid(marker.at.x), toGrid(marker.at.y), 0.7, 0, Math.PI * 2);
      ctx.stroke();
    }
  }

  // Highlighted pins.
  if (highlight) {
    ctx.fillStyle = color.highlight;
    for (const p of highlight.pins) {
      ctx.beginPath();
      ctx.arc(toGrid(p.x), toGrid(p.y), 0.4, 0, Math.PI * 2);
      ctx.fill();
    }
  }

  // Rule check findings, drawn directly into the graphic. Their size stays
  // readable at any zoom.
  const markerRadius = Math.max(0.8, 9 / camera.scale);
  for (const violation of overlay.violations) {
    if (violation.sheet !== sheet.id) continue;
    const x = toGrid(violation.at.x);
    const y = toGrid(violation.at.y);
    const style = violation.severity === "error" ? color.error : violation.severity === "note" ? color.reference : color.warning;
    ctx.strokeStyle = style;
    ctx.lineWidth = Math.max(0.15, 2 / camera.scale);
    ctx.beginPath();
    ctx.arc(x, y, markerRadius, 0, Math.PI * 2);
    ctx.stroke();
    ctx.globalAlpha = 0.25;
    ctx.fillStyle = style;
    ctx.fill();
    ctx.globalAlpha = 1;
  }

  // Tool previews.
  if (overlay.routing) {
    ctx.strokeStyle = overlay.routing.bus ? color.bus : color.wire;
    ctx.lineWidth = overlay.routing.bus ? 0.5 : 0.2;
    ctx.setLineDash([0.6, 0.4]);
    ctx.beginPath();
    polyline(ctx, overlay.routing.points);
    ctx.stroke();
    ctx.setLineDash([]);
  }
  if (overlay.ghost) {
    const { symbol, at, rotation, mirror } = overlay.ghost;
    ctx.globalAlpha = 0.7;
    drawSymbol(frame, symbol, at, rotation, mirror, color.ghost);
    ctx.globalAlpha = 1;
  }
  if (overlay.clip) {
    ctx.globalAlpha = 0.7;
    drawClipIn(frame, overlay.clip.clip, overlay.clip.symbols, overlay.clip.delta);
    ctx.globalAlpha = 1;
  }
  if (overlay.box) {
    const { minX, minY, maxX, maxY } = overlay.box;
    ctx.strokeStyle = color.box;
    ctx.lineWidth = 1 / camera.scale;
    ctx.fillStyle = "rgb(76 141 240 / 12%)";
    ctx.fillRect(toGrid(minX), toGrid(minY), toGrid(maxX - minX), toGrid(maxY - minY));
    ctx.strokeRect(toGrid(minX), toGrid(minY), toGrid(maxX - minX), toGrid(maxY - minY));
  }
  if (overlay.cursor) {
    const x = toGrid(overlay.cursor.x);
    const y = toGrid(overlay.cursor.y);
    ctx.strokeStyle = color.crosshair;
    ctx.lineWidth = 1 / camera.scale;
    ctx.beginPath();
    if (overlay.crosshair === "full") {
      // Across the whole view, like the crosshair of KiCad.
      const { minX, minY, maxX, maxY } = visible;
      ctx.moveTo(toGrid(minX), y);
      ctx.lineTo(toGrid(maxX), y);
      ctx.moveTo(x, toGrid(minY));
      ctx.lineTo(x, toGrid(maxY));
    } else {
      const size = CROSSHAIR_ARM[overlay.crosshair === "pointer" ? "pointer" : "small"] / camera.scale;
      ctx.moveTo(x - size, y);
      ctx.lineTo(x + size, y);
      ctx.moveTo(x, y - size);
      ctx.lineTo(x, y + size);
    }
    ctx.stroke();
  }
}

/**
 * Draws the content of a clip (a snippet) shifted by `delta`, in sheet
 * coordinates: for the parts at the pointer and for preview pictures.
 */
function drawClipIn(frame: Frame, clip: Clip, symbols: Record<string, SymbolDef>, delta: Point) {
  const { ctx } = frame;
  ctx.lineCap = "round";
  for (const [segments, style, width] of [
    [clip.wires, color.wire, 0.2],
    [clip.buses, color.bus, 0.5],
  ] as const) {
    ctx.strokeStyle = style;
    ctx.lineWidth = width;
    ctx.beginPath();
    for (const segment of segments) polyline(ctx, [offsetPoint(segment.a, delta), offsetPoint(segment.b, delta)]);
    ctx.stroke();
  }
  for (const component of clip.components) {
    const symbol = symbolOf(symbols, component);
    if (symbol) drawComponent(frame, { ...component, at: offsetPoint(component.at, delta) }, symbol, false);
  }
  for (const label of clip.labels) {
    const style = label.kind === "global" ? color.global : label.kind === "hierarchical" ? color.block : color.label;
    drawLabel(frame, { ...label, at: offsetPoint(label.at, delta) }, undefined, style);
  }
  ctx.strokeStyle = color.noConnect;
  ctx.lineWidth = 0.2;
  ctx.beginPath();
  for (const marker of clip.no_connects) {
    const p = offsetPoint(marker.at, delta);
    const x = toGrid(p.x);
    const y = toGrid(p.y);
    ctx.moveTo(x - 0.5, y - 0.5);
    ctx.lineTo(x + 0.5, y + 0.5);
    ctx.moveTo(x + 0.5, y - 0.5);
    ctx.lineTo(x - 0.5, y + 0.5);
  }
  ctx.stroke();
  ctx.fillStyle = color.wire;
  ctx.beginPath();
  for (const marker of clip.junctions) {
    const p = offsetPoint(marker.at, delta);
    ctx.moveTo(toGrid(p.x) + 0.35, toGrid(p.y));
    ctx.arc(toGrid(p.x), toGrid(p.y), 0.35, 0, Math.PI * 2);
  }
  ctx.fill();
}

/**
 * A preview picture of a clip: fitted into `width` × `height` CSS pixels on
 * the screen colours, `ctx` already scaled to the device pixel ratio.
 */
export function drawClipPreview(
  ctx: CanvasRenderingContext2D,
  clip: Clip,
  symbols: Record<string, SymbolDef>,
  view: { scale: number; ox: number; oy: number },
) {
  color = SCREEN;
  ctx.save();
  ctx.translate(view.ox, view.oy);
  ctx.scale(view.scale, view.scale);
  const frame: Frame = {
    ctx,
    scale: view.scale,
    visible: { minX: -Infinity, minY: -Infinity, maxX: Infinity, maxY: Infinity },
  };
  drawClipIn(frame, clip, symbols, { x: 0, y: 0 });
  ctx.restore();
}
