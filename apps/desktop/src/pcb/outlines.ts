// Board outlines to start from: a rectangle of any size, or a common format.
import { Point } from "./types";

const MM = 1_000_000;

export type BoardPreset = "none" | "rect" | "euro" | "halfEuro" | "rpiHat";

/** Width, height and corner radius in millimetres of the fixed formats. */
export const PRESETS: Record<Exclude<BoardPreset, "none" | "rect">, [number, number, number]> = {
  // Eurocard, DIN 41494: 160 × 100 mm; half of it 100 × 80 mm.
  euro: [160, 100, 0],
  halfEuro: [100, 80, 0],
  // Raspberry Pi HAT: 65 × 56.5 mm with 3 mm corners.
  rpiHat: [65, 56.5, 3],
};

/**
 * A rectangle from (0, 0) to (width, height), Y down, in nanometres. Rounded
 * corners are approached by short straight pieces, as the board outline is a
 * polygon.
 */
export function outlinePoints(width: number, height: number, radius = 0): Point[] {
  const w = Math.round(width * MM);
  const h = Math.round(height * MM);
  const r = Math.round(Math.min(radius, width / 2, height / 2) * MM);
  if (r <= 0) {
    return [
      { x: 0, y: 0 },
      { x: w, y: 0 },
      { x: w, y: h },
      { x: 0, y: h },
    ];
  }
  const steps = 6;
  // Corner centres, clockwise from the top left, and the angle each arc starts at.
  const corners: [number, number, number][] = [
    [r, r, Math.PI],
    [w - r, r, 1.5 * Math.PI],
    [w - r, h - r, 0],
    [r, h - r, 0.5 * Math.PI],
  ];
  const points: Point[] = [];
  for (const [cx, cy, start] of corners) {
    for (let i = 0; i <= steps; i++) {
      const angle = start + (i / steps) * (Math.PI / 2);
      points.push({ x: Math.round(cx + r * Math.cos(angle)), y: Math.round(cy + r * Math.sin(angle)) });
    }
  }
  return points;
}

/** The outline a preset stands for; null to draw it later. */
export function presetOutline(preset: BoardPreset, width: number, height: number): Point[] | null {
  if (preset === "none") return null;
  if (preset === "rect") return width > 0 && height > 0 ? outlinePoints(width, height) : null;
  const [w, h, r] = PRESETS[preset];
  return outlinePoints(w, h, r);
}

/** A rectangle around the given corners, `margin` millimetres beyond them, on whole millimetres. */
export function outlineAround(corners: Point[], margin = 3): Point[] | null {
  if (corners.length === 0) return null;
  const floor = (v: number) => Math.floor(v / MM) * MM;
  const ceil = (v: number) => Math.ceil(v / MM) * MM;
  const x0 = floor(Math.min(...corners.map((p) => p.x)) - margin * MM);
  const y0 = floor(Math.min(...corners.map((p) => p.y)) - margin * MM);
  const x1 = ceil(Math.max(...corners.map((p) => p.x)) + margin * MM);
  const y1 = ceil(Math.max(...corners.map((p) => p.y)) + margin * MM);
  return [
    { x: x0, y: y0 },
    { x: x1, y: y0 },
    { x: x1, y: y1 },
    { x: x0, y: y1 },
  ];
}
