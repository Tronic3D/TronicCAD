import { describe, expect, it } from "vitest";
import { DrawLayer, Drawing } from "./drawings";
import { MM } from "./geometry";
import { pickElement } from "./pick";
import { BoardView } from "./types";

const p = (x: number, y: number) => ({ x: x * MM, y: y * MM });
const square = (x0: number, y0: number, size: number) => [p(x0, y0), p(x0 + size, y0), p(x0 + size, y0 + size), p(x0, y0 + size)];

const text: Drawing = { id: 10, layer: "silk_top", shape: { kind: "text", at: p(5, 5), text: "TronicCAD", height: MM }, width: 0.15 * MM, filled: false };
const keepout: Drawing = { id: 11, layer: "keepout", shape: { kind: "polygon", points: square(60, 0, 20) }, width: 0.1 * MM, filled: true };

const board: BoardView = {
  copper_layers: 2,
  rules: {
    min_clearance: 1,
    min_track_width: 1,
    track_width: 1,
    via_drill: 1,
    via_diameter: 2,
    min_drill: 1,
    max_drill: 1,
    min_annular_ring: 1,
    min_hole_spacing: 1,
    edge_clearance: 1,
    mask_margin: 1,
  },
  outline: [],
  footprints: [],
  pads: [],
  tracks: [],
  vias: [],
  zones: [
    // A ground plane over the whole board on both sides, and a smaller zone
    // drawn later on top of it.
    { id: 1, net: "GND", layer: 0, outline: square(0, 0, 50) },
    { id: 2, net: "GND", layer: 1, outline: square(0, 0, 50) },
    { id: 3, net: "VCC", layer: 0, outline: square(20, 20, 10) },
  ],
  drawings: [text, keepout],
  fills: [],
  airwires: [],
  net_lengths: {},
  nets: [],
};

const copper = new Set([0, 1]);
const shown = new Set<DrawLayer>(["silk_top", "keepout"]);
const pick = (x: number, y: number, activeLayer = 0, drawFirst = false) =>
  pickElement(board, p(x, y), 0, copper, shown, { drawFirst, activeLayer });

describe("picking with the select tool", () => {
  it("takes a text lying on a zone, without the text tool chosen before", () => {
    expect(pick(6, 4.5)).toBe(10);
  });

  it("takes nothing inside a zone, so the click starts a selection box", () => {
    expect(pick(25, 25)).toBeNull();
    expect(pick(10, 40)).toBeNull();
  });

  it("reaches a second zone lying on a larger one at its edge", () => {
    expect(pick(20, 25)).toBe(3);
    expect(pick(25, 30)).toBe(3);
  });

  it("takes the zone of the active layer where edges lie on top of each other", () => {
    expect(pick(0, 40, 0)).toBe(1);
    expect(pick(0, 40, 1)).toBe(2);
  });

  it("takes the inside of a keepout only where nothing else lies", () => {
    expect(pick(70, 10)).toBe(11);
  });

  it("puts all drawings first while a drawing layer is worked on", () => {
    expect(pick(6, 4.5, 0, true)).toBe(10);
    expect(pick(20, 25, 0, true)).toBe(3);
  });

  it("finds nothing next to the board", () => {
    expect(pick(200, 200)).toBeNull();
  });
});
