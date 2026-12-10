// Small pictures of a part: its symbol while choosing it, its footprint in the properties.
import { useEffect, useRef } from "react";
import { FootprintPreview as FootprintShape } from "../api/backend";
import { clipBounds, GRID, symbolBounds } from "../schematic/geometry";
import { drawClipPreview, drawSymbol } from "../schematic/render";
import { Clip, SymbolDef } from "../schematic/types";

export interface Box {
  minX: number;
  minY: number;
  maxX: number;
  maxY: number;
}

/** Scale and offset that fit `box` into a picture of `width` × `height`, centred. */
export function fit(box: Box, width: number, height: number, margin: number) {
  const w = Math.max(box.maxX - box.minX, 1e-9);
  const h = Math.max(box.maxY - box.minY, 1e-9);
  const scale = Math.min((width - 2 * margin) / w, (height - 2 * margin) / h);
  return {
    scale,
    ox: width / 2 - ((box.minX + box.maxX) / 2) * scale,
    oy: height / 2 - ((box.minY + box.maxY) / 2) * scale,
  };
}

/** The area a footprint covers: its courtyard, its pads and its print. */
export function footprintBox(footprint: FootprintShape): Box {
  const xs = [footprint.courtyard[0].x, footprint.courtyard[1].x];
  const ys = [footprint.courtyard[0].y, footprint.courtyard[1].y];
  for (const pad of footprint.pads) {
    xs.push(pad.at.x - pad.size.x / 2, pad.at.x + pad.size.x / 2);
    ys.push(pad.at.y - pad.size.y / 2, pad.at.y + pad.size.y / 2);
  }
  for (const [a, b] of footprint.silk) {
    xs.push(a.x, b.x);
    ys.push(a.y, b.y);
  }
  return { minX: Math.min(...xs), minY: Math.min(...ys), maxX: Math.max(...xs), maxY: Math.max(...ys) };
}

const BACKGROUND = "#16181d";

/** A canvas sized for the screen, drawn by `draw` in CSS pixels. */
function Picture(props: { width: number; height: number; label: string; testId: string; draw: (ctx: CanvasRenderingContext2D) => void }) {
  const canvas = useRef<HTMLCanvasElement>(null);
  const { width, height, draw } = props;
  useEffect(() => {
    const element = canvas.current;
    const ctx = element?.getContext("2d");
    if (!element || !ctx) return;
    const ratio = window.devicePixelRatio || 1;
    element.width = Math.round(width * ratio);
    element.height = Math.round(height * ratio);
    ctx.setTransform(ratio, 0, 0, ratio, 0, 0);
    ctx.fillStyle = BACKGROUND;
    ctx.fillRect(0, 0, width, height);
    draw(ctx);
  }, [width, height, draw]);
  return (
    <canvas
      ref={canvas}
      className="part-preview"
      style={{ width, height }}
      role="img"
      aria-label={props.label}
      data-testid={props.testId}
    />
  );
}

export function SymbolPreview(props: { symbol: SymbolDef; label: string; width?: number; height?: number }) {
  const width = props.width ?? 200;
  const height = props.height ?? 130;
  const { symbol } = props;
  const draw = (ctx: CanvasRenderingContext2D) => {
    const bounds = symbolBounds(symbol);
    // Symbols are drawn in grid units.
    const box = { minX: bounds.minX / GRID, minY: bounds.minY / GRID, maxX: bounds.maxX / GRID, maxY: bounds.maxY / GRID };
    const { scale, ox, oy } = fit(box, width, height, 12);
    ctx.save();
    ctx.translate(ox, oy);
    ctx.scale(scale, scale);
    drawSymbol({ ctx, scale, visible: bounds }, symbol, { x: 0, y: 0 }, 0, false, "#e6eef0");
    ctx.restore();
  };
  return <Picture width={width} height={height} label={props.label} testId="symbol-preview" draw={draw} />;
}

/** A picture of a snippet: its parts, wires and labels as in the schematic. */
export function ClipPreview(props: { clip: Clip; symbols: Record<string, SymbolDef>; label: string; width?: number; height?: number }) {
  const width = props.width ?? 240;
  const height = props.height ?? 150;
  const { clip, symbols } = props;
  const draw = (ctx: CanvasRenderingContext2D) => {
    const bounds = clipBounds(clip, symbols);
    if (!bounds) return;
    // The schematic is drawn in grid units.
    const box = { minX: bounds.minX / GRID, minY: bounds.minY / GRID, maxX: bounds.maxX / GRID, maxY: bounds.maxY / GRID };
    drawClipPreview(ctx, clip, symbols, fit(box, width, height, 10));
  };
  return <Picture width={width} height={height} label={props.label} testId="snippet-preview" draw={draw} />;
}

const PAD = "#d4b45a";
const HOLE = "#15181a";
const SILK = "#f0f0e8";
const COURTYARD = "#e05a9a";

export function FootprintPreview(props: { footprint: FootprintShape; label: string; width?: number; height?: number }) {
  const width = props.width ?? 200;
  const height = props.height ?? 130;
  const { footprint } = props;
  const draw = (ctx: CanvasRenderingContext2D) => {
    const { scale, ox, oy } = fit(footprintBox(footprint), width, height, 10);
    const x = (value: number) => ox + value * scale;
    const y = (value: number) => oy + value * scale;
    // Courtyard, dashed.
    const [a, b] = footprint.courtyard;
    ctx.strokeStyle = COURTYARD;
    ctx.lineWidth = 1;
    ctx.setLineDash([3, 3]);
    ctx.strokeRect(x(a.x), y(a.y), (b.x - a.x) * scale, (b.y - a.y) * scale);
    ctx.setLineDash([]);
    for (const pad of footprint.pads) {
      const w = pad.size.x * scale;
      const h = pad.size.y * scale;
      const cx = x(pad.at.x);
      const cy = y(pad.at.y);
      ctx.fillStyle = PAD;
      ctx.beginPath();
      if (pad.shape === "rect") ctx.rect(cx - w / 2, cy - h / 2, w, h);
      else if (pad.shape === "round") ctx.arc(cx, cy, w / 2, 0, Math.PI * 2);
      else ctx.roundRect(cx - w / 2, cy - h / 2, w, h, Math.min(w, h) / 2);
      ctx.fill();
      if (pad.drill) {
        ctx.fillStyle = HOLE;
        ctx.beginPath();
        ctx.arc(cx, cy, (pad.drill * scale) / 2, 0, Math.PI * 2);
        ctx.fill();
      }
    }
    ctx.strokeStyle = SILK;
    ctx.lineWidth = 1.2;
    ctx.lineCap = "round";
    ctx.beginPath();
    for (const [from, to] of footprint.silk) {
      ctx.moveTo(x(from.x), y(from.y));
      ctx.lineTo(x(to.x), y(to.y));
    }
    ctx.stroke();
  };
  return <Picture width={width} height={height} label={props.label} testId="footprint-preview" draw={draw} />;
}
