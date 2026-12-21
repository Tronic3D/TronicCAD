import { describe, expect, it } from "vitest";
import { drawBoard, PcbOverlay } from "./render";
import type { BoardView } from "./types";

const MM = 1_000_000;

interface Call {
  op: string;
  args: unknown[];
  fillStyle: unknown;
  strokeStyle: unknown;
  globalAlpha: number;
  lineWidth: number;
}

/** A drawing context that only records what is drawn, and how. */
function recorder() {
  const calls: Call[] = [];
  const state: Record<string, unknown> = { globalAlpha: 1, lineWidth: 1, fillStyle: "#000", strokeStyle: "#000" };
  const ctx = new Proxy(state, {
    get(target, prop: string) {
      if (prop in target) return target[prop];
      if (prop === "measureText") return () => ({ width: 1 });
      return (...args: unknown[]) => {
        calls.push({
          op: prop,
          args,
          fillStyle: target.fillStyle,
          strokeStyle: target.strokeStyle,
          globalAlpha: target.globalAlpha as number,
          lineWidth: target.lineWidth as number,
        });
      };
    },
    set(target, prop: string, value) {
      target[prop] = value;
      return true;
    },
  });
  return { ctx: ctx as unknown as CanvasRenderingContext2D, calls };
}

const square = (size: number) => [
  { x: 0, y: 0 },
  { x: size, y: 0 },
  { x: size, y: size },
  { x: 0, y: size },
];

/** Two layers, each with a copper area over the whole board and one track. */
function board(): BoardView {
  return {
    copper_layers: 2,
    rules: {} as BoardView["rules"],
    outline: square(20 * MM),
    footprints: [],
    pads: [],
    tracks: [
      { id: 1, net: "A", layer: 0, a: { x: 2 * MM, y: 5 * MM }, b: { x: 18 * MM, y: 5 * MM }, width: 300_000 },
      { id: 2, net: "B", layer: 1, a: { x: 2 * MM, y: 15 * MM }, b: { x: 18 * MM, y: 15 * MM }, width: 400_000 },
    ],
    vias: [],
    zones: [],
    drawings: [],
    fills: [
      { zone: 10, net: "GND", layer: 0, shapes: [[square(20 * MM)]] },
      { zone: 11, net: "GND", layer: 1, shapes: [[square(20 * MM)]] },
    ],
    airwires: [],
    net_lengths: {},
    nets: [],
  };
}

function overlay(realistic = false): PcbOverlay {
  return {
    selection: new Set(),
    visible: new Set([0, 1]),
    activeLayer: 0,
    violations: [],
    moveDelta: null,
    routing: null,
    polygon: null,
    labels: [],
    realistic,
    dimensions: null,
    box: null,
    cursor: null,
    proposal: null,
    drawLayers: new Set(),
  };
}

function draw(realistic = false) {
  const { ctx, calls } = recorder();
  drawBoard(ctx, 800, 800, 1, { ox: 0, oy: 0, scale: 40 }, board(), overlay(realistic));
  const fills = calls.map((call, index) => ({ call, index })).filter(({ call }) => call.op === "fill" && call.args[0] === "evenodd");
  const track = (width: number) => calls.findIndex((call) => call.op === "stroke" && call.lineWidth === width / MM);
  return { calls, fills, top: track(300_000), bottom: track(400_000) };
}

describe("copper areas on the board", () => {
  it("never cover a track, of their own layer or another", () => {
    const { fills, top, bottom } = draw();
    expect(fills).toHaveLength(2);
    expect(top).toBeGreaterThan(-1);
    expect(bottom).toBeGreaterThan(-1);
    const lastFill = Math.max(...fills.map((fill) => fill.index));
    expect(top).toBeGreaterThan(lastFill);
    expect(bottom).toBeGreaterThan(lastFill);
  });

  it("are drawn clearly fainter than the tracks of the same layer", () => {
    const { calls, fills, top } = draw();
    const topFill = fills.find(({ call }) => call.fillStyle === calls[top]?.strokeStyle);
    expect(topFill).toBeDefined();
    expect(topFill!.call.globalAlpha).toBeLessThanOrEqual(0.35);
    expect(calls[top]!.globalAlpha).toBeGreaterThanOrEqual(0.85);
  });
});
