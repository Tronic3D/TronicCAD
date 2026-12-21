// Draws a board with Canvas 2D, in millimetres (docs/adr/0001-schematic-rendering.md).
import { CROSSHAIR_ARM } from "../components/grid";
import { MM, PcbCamera, footprintShown, padShown, screenToBoard, toMm } from "./geometry";
import { DRAW_COLORS, DrawLayer, fillGraphic, isBottom, renderDrawings } from "./drawings";
import { REFERENCE_HEIGHT, referenceAnchor } from "./texts";
import { BoardView, DrcViolation, PadView, Point, RouteResult } from "./types";
import { padBounds, traceHole, tracePad } from "./padShape";

export const FONT = '"Segoe UI", "Microsoft YaHei UI", "PingFang SC", "Noto Sans CJK SC", sans-serif';

const LAYER_COLORS = ["#d9534f", "#e6c229", "#4fc47f", "#c774e8", "#f08a3c", "#56c8d8", "#a0a0ff", "#4a90e2"];

/** Top red, bottom blue, inner layers in between, whatever the count. */
export function layerColor(layer: number, count: number): string {
  if (layer === 0) return LAYER_COLORS[0] as string;
  if (layer === count - 1) return LAYER_COLORS[7] as string;
  return LAYER_COLORS[layer] as string;
}

const color = {
  background: "#121418",
  board: "#1d2026",
  outline: "#ffd166",
  grid: "#3d4149",
  silkTop: "#e6eef0",
  silkBottom: "#9aa3ad",
  through: "#d4a94e",
  hole: "#121418",
  selected: "#ffffff",
  airwire: "#7fe3cf",
  error: "#ff5d52",
  warning: "#ffd166",
  preview: "#ffffff",
  crosshair: "#f7c21a",
  courtyard: "#5c636d",
  dimension: "#9fd3e6",
  // The realistic view: as a finished board looks from above.
  mask: "#17562f",
  maskCopper: "#2a7a45",
  gold: "#d9b45f",
  silkWhite: "#f4f4ee",
  labelBackground: "rgb(18 20 24 / 85%)",
};

export interface PcbOverlay {
  selection: ReadonlySet<number>;
  visible: ReadonlySet<number>;
  activeLayer: number;
  violations: DrcViolation[];
  moveDelta: Point | null;
  /** Track being routed, with its layer. */
  routing: { points: Point[]; layer: number; width: number } | null;
  /** Polygon being drawn. */
  polygon: Point[] | null;
  /** Texts beside the cursor, such as the length being drawn. */
  labels: { at: Point; text: string }[];
  /** Solder mask, gold pads, white silkscreen and part bodies from above. */
  realistic: boolean;
  /** Width and height of the board, drawn as dimension lines. */
  dimensions: { min: Point; max: Point; width: string; height: string } | null;
  box: { min: Point; max: Point } | null;
  cursor: Point | null;
  /** How the cursor is drawn: a small cross or lines across the view. */
  crosshair?: "pointer" | "small" | "full";
  /** Grid size in nanometres (setting `pcb_grid`). */
  grid?: number;
  /** Router result, not yet accepted. */
  proposal: RouteResult | null;
  /** Non-copper layers that are shown. */
  drawLayers: ReadonlySet<DrawLayer>;
  /** Reference being dragged, as its new offset from the part. */
  referenceDrag?: { id: number; offset: Point } | null;
  /** A graphic hanging at the cursor until it is placed. */
  placing?: { layer: DrawLayer; shapes: Point[][][] } | null;
}

function path(ctx: CanvasRenderingContext2D, points: Point[], close: boolean) {
  points.forEach((p, i) => {
    if (i === 0) ctx.moveTo(toMm(p.x), toMm(p.y));
    else ctx.lineTo(toMm(p.x), toMm(p.y));
  });
  if (close) ctx.closePath();
}

function padPath(ctx: CanvasRenderingContext2D, pad: PadView, at: Point) {
  ctx.beginPath();
  tracePad(ctx, pad, toMm(at.x), toMm(at.y), 1 / MM);
}

const shifted = (p: Point, delta: Point | null): Point =>
  delta ? { x: p.x + delta.x, y: p.y + delta.y } : p;

function drawGrid(ctx: CanvasRenderingContext2D, camera: PcbCamera, width: number, height: number, grid: number) {
  // Dots on the grid, at least 14 pixels apart.
  const base = grid / MM;
  const step = base * ([1, 2, 5, 10, 20, 50, 100, 200, 500].find((s) => s * base * camera.scale >= 14) ?? 1000);
  const size = 1.4 / camera.scale;
  const startX = Math.ceil(-camera.ox / camera.scale / step) * step;
  const startY = Math.ceil(-camera.oy / camera.scale / step) * step;
  ctx.fillStyle = color.grid;
  ctx.beginPath();
  for (let x = startX; x * camera.scale + camera.ox < width; x += step) {
    for (let y = startY; y * camera.scale + camera.oy < height; y += step) {
      ctx.rect(x - size / 2, y - size / 2, size, size);
    }
  }
  ctx.fill();
}

/** Draws one frame. Sizes are in CSS pixels. */
export function drawBoard(
  ctx: CanvasRenderingContext2D,
  width: number,
  height: number,
  ratio: number,
  camera: PcbCamera,
  board: BoardView,
  overlay: PcbOverlay,
) {
  const { selection, visible, moveDelta } = overlay;
  ctx.setTransform(1, 0, 0, 1, 0, 0);
  ctx.fillStyle = color.background;
  ctx.fillRect(0, 0, width * ratio, height * ratio);
  ctx.setTransform(ratio * camera.scale, 0, 0, ratio * camera.scale, ratio * camera.ox, ratio * camera.oy);
  drawGrid(ctx, camera, width, height, overlay.grid ?? 500_000);

  const pixel = 1 / camera.scale;
  const topLeft = screenToBoard(camera, 0, 0);
  const bottomRight = screenToBoard(camera, width, height);
  const onScreen = (a: Point, b: Point, margin: number) =>
    Math.max(a.x, b.x) + margin >= topLeft.x &&
    Math.min(a.x, b.x) - margin <= bottomRight.x &&
    Math.max(a.y, b.y) + margin >= topLeft.y &&
    Math.min(a.y, b.y) - margin <= bottomRight.y;
  const padOnScreen = (pad: PadView, at: Point) => {
    const box = padBounds({ ...pad, at });
    return onScreen({ x: box.minX, y: box.minY }, { x: box.maxX, y: box.maxY }, 0);
  };
  const delta = (id: number) => (moveDelta && selection.has(id) ? moveDelta : null);

  // Board area.
  if (board.outline.length >= 3) {
    ctx.beginPath();
    path(ctx, board.outline, true);
    ctx.fillStyle = overlay.realistic ? color.mask : color.board;
    ctx.fill();
    ctx.strokeStyle = color.outline;
    ctx.lineWidth = Math.max(0.1, 1.5 * pixel);
    ctx.stroke();
  }

  // Copper from the far layers to the active one on top.
  // Seen from above, only the top copper shows, under the solder mask.
  const order = [...Array(board.copper_layers).keys()]
    .filter((layer) => visible.has(layer) && (!overlay.realistic || layer === 0))
    .sort((a, b) => (a === overlay.activeLayer ? 1 : b === overlay.activeLayer ? -1 : b - a));

  const layerStyle = (layer: number) => (overlay.realistic ? color.maskCopper : layerColor(layer, board.copper_layers));
  const layerAlpha = (layer: number) => (overlay.realistic ? 1 : layer === overlay.activeLayer ? 0.9 : 0.55);

  // Copper areas first, of every layer: a filled area spans the board and
  // would hide the tracks of the layers below it. In the working view they
  // are clearly fainter than tracks, so that tracks stand out on them.
  for (const layer of order) {
    const style = layerStyle(layer);
    ctx.globalAlpha = overlay.realistic ? 1 : layer === overlay.activeLayer ? 0.3 : 0.18;
    ctx.fillStyle = style;
    for (const fill of board.fills) {
      if (fill.layer !== layer) continue;
      for (const shape of fill.shapes) {
        ctx.beginPath();
        for (const contour of shape) path(ctx, contour, true);
        ctx.fill("evenodd");
      }
    }
  }

  for (const layer of order) {
    const style = layerStyle(layer);
    const padStyle = overlay.realistic ? color.gold : style;
    ctx.globalAlpha = layerAlpha(layer);
    ctx.fillStyle = style;
    ctx.strokeStyle = style;

    for (const zone of board.zones) {
      if (zone.layer !== layer || overlay.realistic) continue;
      ctx.save();
      ctx.lineWidth = selection.has(zone.id) ? 3 * pixel : pixel;
      ctx.setLineDash([6 * pixel, 4 * pixel]);
      if (selection.has(zone.id)) ctx.strokeStyle = color.selected;
      const moved = delta(zone.id);
      ctx.beginPath();
      path(ctx, zone.outline.map((p) => shifted(p, moved)), true);
      ctx.stroke();
      ctx.restore();
    }

    ctx.lineCap = "round";
    for (const track of board.tracks) {
      if (track.layer !== layer) continue;
      const moved = delta(track.id);
      const a = shifted(track.a, moved);
      const b = shifted(track.b, moved);
      if (!onScreen(a, b, track.width)) continue;
      ctx.lineWidth = toMm(track.width);
      ctx.strokeStyle = selection.has(track.id) ? color.selected : style;
      ctx.beginPath();
      ctx.moveTo(toMm(a.x), toMm(a.y));
      ctx.lineTo(toMm(b.x), toMm(b.y));
      ctx.stroke();
    }

    for (const pad of board.pads) {
      if (pad.layer !== layer || !pad.plated) continue;
      const at = shifted(pad.at, delta(pad.instance));
      if (!padOnScreen(pad, at)) continue;
      padPath(ctx, pad, at);
      ctx.fillStyle = selection.has(pad.instance) ? color.selected : padStyle;
      ctx.fill();
    }
    ctx.fillStyle = style;
  }
  ctx.globalAlpha = 1;

  // Through-hole pads and vias reach all layers: they show while any copper layer does.
  for (const pad of visible.size > 0 ? board.pads : []) {
    if (pad.layer !== null) continue;
    const at = shifted(pad.at, delta(pad.instance));
    if (!padOnScreen(pad, at)) continue;
    if (pad.plated) {
      padPath(ctx, pad, at);
      ctx.fillStyle = selection.has(pad.instance) ? color.selected : overlay.realistic ? color.gold : color.through;
      ctx.fill();
    }
    ctx.beginPath();
    traceHole(ctx, pad, toMm(at.x), toMm(at.y), 1 / MM);
    ctx.fillStyle = color.hole;
    ctx.fill();
    if (!pad.plated) {
      ctx.strokeStyle = selection.has(pad.instance) ? color.selected : color.through;
      ctx.lineWidth = pixel;
      ctx.stroke();
    }
  }
  for (const via of visible.size > 0 ? board.vias : []) {
    const at = shifted(via.at, delta(via.id));
    if (!onScreen(at, at, via.diameter)) continue;
    ctx.beginPath();
    ctx.arc(toMm(at.x), toMm(at.y), toMm(via.diameter) / 2, 0, Math.PI * 2);
    // Vias are covered by the solder mask on a finished board.
    ctx.fillStyle = selection.has(via.id) ? color.selected : overlay.realistic ? color.maskCopper : color.through;
    ctx.fill();
    ctx.beginPath();
    ctx.arc(toMm(at.x), toMm(at.y), toMm(via.drill) / 2, 0, Math.PI * 2);
    ctx.fillStyle = color.hole;
    ctx.fill();
  }

  // Silkscreen, courtyards and references, with the silkscreen of the part's side.
  ctx.lineCap = "butt";
  for (const footprint of board.footprints) {
    if (!footprintShown(footprint, overlay.drawLayers)) continue;
    const moved = delta(footprint.id);
    const min = shifted(footprint.courtyard[0], moved);
    const max = shifted(footprint.courtyard[1], moved);
    if (!onScreen(min, max, 0)) continue;
    // Parts on the bottom cannot be seen from above.
    if (overlay.realistic && footprint.bottom) continue;
    const selected = selection.has(footprint.id);
    if (!overlay.realistic || selected) {
      ctx.strokeStyle = selected ? color.selected : color.courtyard;
      ctx.lineWidth = pixel;
      ctx.strokeRect(toMm(min.x), toMm(min.y), toMm(max.x - min.x), toMm(max.y - min.y));
    }
    ctx.strokeStyle = overlay.realistic ? color.silkWhite : footprint.bottom ? color.silkBottom : color.silkTop;
    ctx.lineWidth = 0.15;
    ctx.beginPath();
    for (const [a, b] of footprint.silk) {
      const p = shifted(a, moved);
      const q = shifted(b, moved);
      ctx.moveTo(toMm(p.x), toMm(p.y));
      ctx.lineTo(toMm(q.x), toMm(q.y));
    }
    ctx.stroke();
    if (camera.scale >= 3) {
      const dragged = overlay.referenceDrag?.id === footprint.id ? overlay.referenceDrag.offset : null;
      const anchor = referenceAnchor(moved ? { ...footprint, at: shifted(footprint.at, moved), courtyard: [min, max] } : footprint, dragged);
      // A reference moved away from its part is tied to it by a thin line while it is selected.
      if ((selected || dragged) && (dragged ?? footprint.reference_at)) {
        ctx.strokeStyle = color.selected;
        ctx.lineWidth = pixel;
        ctx.setLineDash([0.3, 0.3]);
        ctx.beginPath();
        ctx.moveTo(toMm(footprint.at.x), toMm(footprint.at.y));
        ctx.lineTo(toMm(anchor.x), toMm(anchor.y));
        ctx.stroke();
        ctx.setLineDash([]);
      }
      ctx.fillStyle = selected || dragged ? color.selected : footprint.bottom ? color.silkBottom : color.silkTop;
      ctx.font = `${toMm(REFERENCE_HEIGHT)}px ${FONT}`;
      ctx.textAlign = "center";
      ctx.textBaseline = "bottom";
      ctx.fillText(footprint.reference, toMm(anchor.x), toMm(anchor.y));
    }
  }

  // Drawings on silkscreen, mask, paste, mechanics, documentation, keepouts and copper.
  // Seen from above, only the top silkscreen and top copper show on a finished board.
  const shownDrawings = overlay.realistic
    ? new Set<DrawLayer>([...overlay.drawLayers].filter((layer) => layer === "silk_top" || layer === "copper_top"))
    : overlay.drawLayers;
  // Openings the parts bring along: thin outlines, as they lie on their pads.
  if (!overlay.realistic) {
    ctx.lineWidth = pixel;
    for (const opening of board.openings ?? []) {
      if (!overlay.drawLayers.has(opening.on)) continue;
      const at = shifted(opening.at, delta(opening.instance));
      if (!padOnScreen(opening, at)) continue;
      padPath(ctx, opening, at);
      ctx.strokeStyle = selection.has(opening.instance) ? color.selected : DRAW_COLORS[opening.on];
      ctx.stroke();
    }
  }
  renderDrawings(ctx, board.drawings, shownDrawings, { selection, delta, pixel, font: FONT, selected: color.selected });

  // The parts themselves, lowest bodies first.
  if (overlay.realistic) {
    for (const footprint of board.footprints) {
      if (footprint.bottom || !footprintShown(footprint, overlay.drawLayers)) continue;
      const moved = delta(footprint.id);
      for (const body of footprint.bodies) {
        const [r, g, b] = body.color;
        ctx.fillStyle = `rgb(${r} ${g} ${b})`;
        ctx.strokeStyle = `rgb(${Math.round(r * 0.6)} ${Math.round(g * 0.6)} ${Math.round(b * 0.6)})`;
        ctx.lineWidth = pixel;
        ctx.beginPath();
        if (body.radius !== null && body.corners[0]) {
          const c = shifted(body.corners[0], moved);
          ctx.arc(toMm(c.x), toMm(c.y), toMm(body.radius), 0, Math.PI * 2);
        } else {
          path(ctx, body.corners.map((p) => shifted(p, moved)), true);
          for (const hole of body.holes ?? []) path(ctx, hole.map((p) => shifted(p, moved)), true);
        }
        ctx.fill("evenodd");
        ctx.stroke();
      }
      if (selection.has(footprint.id)) {
        const min = shifted(footprint.courtyard[0], moved);
        const max = shifted(footprint.courtyard[1], moved);
        ctx.strokeStyle = color.selected;
        ctx.lineWidth = 2 * pixel;
        ctx.strokeRect(toMm(min.x), toMm(min.y), toMm(max.x - min.x), toMm(max.y - min.y));
      }
    }
  }

  // Pad numbers when zoomed in.
  if (camera.scale >= 18) {
    ctx.fillStyle = "#ffffff";
    ctx.textAlign = "center";
    ctx.textBaseline = "middle";
    ctx.font = `0.6px ${FONT}`;
    for (const pad of board.pads) {
      if (!padShown(pad, visible)) continue;
      const at = shifted(pad.at, delta(pad.instance));
      if (onScreen(at, at, 0)) ctx.fillText(pad.number, toMm(at.x), toMm(at.y));
    }
  }

  // Missing connections, replaced by the proposal's own report while one is shown.
  ctx.strokeStyle = color.airwire;
  ctx.lineWidth = pixel;
  ctx.beginPath();
  for (const wire of overlay.proposal ? [] : board.airwires) {
    ctx.moveTo(toMm(wire.a.x), toMm(wire.a.y));
    ctx.lineTo(toMm(wire.b.x), toMm(wire.b.y));
  }
  ctx.stroke();

  // Findings, drawn directly into the graphic.
  const radius = 9 * pixel;
  for (const violation of overlay.violations) {
    const style = violation.severity === "error" ? color.error : color.warning;
    const x = toMm(violation.at.x);
    const y = toMm(violation.at.y);
    ctx.beginPath();
    ctx.arc(x, y, radius, 0, Math.PI * 2);
    ctx.globalAlpha = 0.25;
    ctx.fillStyle = style;
    ctx.fill();
    ctx.globalAlpha = 1;
    ctx.strokeStyle = style;
    ctx.lineWidth = 2 * pixel;
    ctx.stroke();
  }

  // The router's proposal stands out from existing copper.
  if (overlay.proposal) {
    ctx.lineCap = "round";
    for (const track of overlay.proposal.tracks) {
      if (!visible.has(track.layer)) continue;
      ctx.strokeStyle = layerColor(track.layer, board.copper_layers);
      ctx.lineWidth = Math.max(toMm(track.width), 2 * pixel);
      ctx.beginPath();
      ctx.moveTo(toMm(track.a.x), toMm(track.a.y));
      ctx.lineTo(toMm(track.b.x), toMm(track.b.y));
      ctx.stroke();
    }
    for (const via of overlay.proposal.vias) {
      ctx.beginPath();
      ctx.arc(toMm(via.at.x), toMm(via.at.y), toMm(board.rules.via_diameter) / 2, 0, Math.PI * 2);
      ctx.fillStyle = color.through;
      ctx.fill();
      ctx.beginPath();
      ctx.arc(toMm(via.at.x), toMm(via.at.y), toMm(board.rules.via_drill) / 2, 0, Math.PI * 2);
      ctx.fillStyle = color.hole;
      ctx.fill();
    }
    ctx.strokeStyle = color.error;
    ctx.lineWidth = 1.5 * pixel;
    ctx.beginPath();
    for (const wire of overlay.proposal.remaining) {
      ctx.moveTo(toMm(wire.a.x), toMm(wire.a.y));
      ctx.lineTo(toMm(wire.b.x), toMm(wire.b.y));
    }
    ctx.stroke();
  }

  // Tool previews.
  if (overlay.routing && overlay.routing.points.length >= 2) {
    ctx.strokeStyle = layerColor(overlay.routing.layer, board.copper_layers);
    ctx.lineWidth = toMm(overlay.routing.width);
    ctx.lineCap = "round";
    ctx.lineJoin = "round";
    ctx.beginPath();
    path(ctx, overlay.routing.points, false);
    ctx.stroke();
  }
  if (overlay.placing && overlay.cursor) {
    const at = overlay.cursor;
    ctx.globalAlpha = 0.6;
    ctx.fillStyle = color.preview;
    fillGraphic(ctx, overlay.placing.shapes.map((piece) => piece.map((contour) => contour.map((p) => ({ x: p.x + at.x, y: p.y + at.y })))), isBottom(overlay.placing.layer));
    ctx.globalAlpha = 1;
  }
  if (overlay.polygon?.length) {
    ctx.strokeStyle = color.preview;
    ctx.lineWidth = 1.5 * pixel;
    ctx.setLineDash([6 * pixel, 4 * pixel]);
    ctx.beginPath();
    path(ctx, overlay.polygon, false);
    ctx.stroke();
    ctx.setLineDash([]);
  }
  if (overlay.dimensions) {
    const { min, max } = overlay.dimensions;
    const gap = 14 * pixel;
    const tick = 5 * pixel;
    const [x0, y0, x1, y1] = [toMm(min.x), toMm(min.y), toMm(max.x), toMm(max.y)];
    ctx.strokeStyle = color.dimension;
    ctx.fillStyle = color.dimension;
    ctx.lineWidth = pixel;
    ctx.beginPath();
    // Width below the board, height to its right, with end ticks.
    ctx.moveTo(x0, y1 + gap);
    ctx.lineTo(x1, y1 + gap);
    ctx.moveTo(x0, y1 + gap - tick);
    ctx.lineTo(x0, y1 + gap + tick);
    ctx.moveTo(x1, y1 + gap - tick);
    ctx.lineTo(x1, y1 + gap + tick);
    ctx.moveTo(x1 + gap, y0);
    ctx.lineTo(x1 + gap, y1);
    ctx.moveTo(x1 + gap - tick, y0);
    ctx.lineTo(x1 + gap + tick, y0);
    ctx.moveTo(x1 + gap - tick, y1);
    ctx.lineTo(x1 + gap + tick, y1);
    ctx.stroke();
    ctx.font = `${12 * pixel}px ${FONT}`;
    ctx.textAlign = "center";
    ctx.textBaseline = "top";
    ctx.fillText(overlay.dimensions.width, (x0 + x1) / 2, y1 + gap + tick);
    ctx.save();
    ctx.translate(x1 + gap + tick, (y0 + y1) / 2);
    ctx.rotate(-Math.PI / 2);
    ctx.textBaseline = "top";
    ctx.fillText(overlay.dimensions.height, 0, 0);
    ctx.restore();
  }
  if (overlay.labels.length) {
    ctx.font = `${12 * pixel}px ${FONT}`;
    ctx.textAlign = "left";
    ctx.textBaseline = "bottom";
    for (const label of overlay.labels) {
      const x = toMm(label.at.x) + 10 * pixel;
      const y = toMm(label.at.y) - 8 * pixel;
      const width = ctx.measureText(label.text).width;
      ctx.fillStyle = color.labelBackground;
      ctx.fillRect(x - 3 * pixel, y - 15 * pixel, width + 6 * pixel, 17 * pixel);
      ctx.fillStyle = color.preview;
      ctx.fillText(label.text, x, y);
    }
  }
  if (overlay.box) {
    const { min, max } = overlay.box;
    ctx.fillStyle = "rgb(76 141 240 / 12%)";
    ctx.strokeStyle = "#4c8df0";
    ctx.lineWidth = pixel;
    ctx.fillRect(toMm(min.x), toMm(min.y), toMm(max.x - min.x), toMm(max.y - min.y));
    ctx.strokeRect(toMm(min.x), toMm(min.y), toMm(max.x - min.x), toMm(max.y - min.y));
  }
  if (overlay.cursor) {
    const x = overlay.cursor.x / MM;
    const y = overlay.cursor.y / MM;
    ctx.strokeStyle = color.crosshair;
    ctx.lineWidth = pixel;
    ctx.beginPath();
    if (overlay.crosshair === "full") {
      // Across the whole view, like the crosshair of KiCad.
      const left = -camera.ox / camera.scale;
      const top = -camera.oy / camera.scale;
      ctx.moveTo(left, y);
      ctx.lineTo(left + width / camera.scale, y);
      ctx.moveTo(x, top);
      ctx.lineTo(x, top + height / camera.scale);
    } else {
      const size = CROSSHAIR_ARM[overlay.crosshair === "pointer" ? "pointer" : "small"] * pixel;
      ctx.moveTo(x - size, y);
      ctx.lineTo(x + size, y);
      ctx.moveTo(x, y - size);
      ctx.lineTo(x, y + size);
    }
    ctx.stroke();
  }
}
