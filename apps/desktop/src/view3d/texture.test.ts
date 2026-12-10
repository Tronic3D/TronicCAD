import { describe, expect, it } from "vitest";
import { Drawing, DrawLayer } from "../pcb/drawings";
import { faceDrawings } from "./texture";

const at = { x: 0, y: 0 };
const text = (id: number, layer: DrawLayer, mask_open?: boolean): Drawing => ({
  id,
  layer,
  shape: { kind: "text", at, text: "T", height: 1_000_000 },
  width: 150_000,
  filled: false,
  ...(mask_open === undefined ? {} : { mask_open }),
});

const drawings = [
  text(1, "silk_top"),
  text(2, "silk_bottom"),
  text(3, "copper_top"),
  text(4, "copper_top", true),
  text(5, "copper_bottom", true),
  text(6, "documentation"),
  text(7, "keepout"),
];

describe("drawings on the faces of the 3D board", () => {
  it("puts silkscreen and copper of the top on the top face", () => {
    const top = faceDrawings(drawings, false);
    expect(top.silk.map((item) => item.id)).toEqual([1]);
    expect(top.copper.map((item) => item.id)).toEqual([3]);
    expect(top.bare.map((item) => item.id)).toEqual([4]);
  });

  it("puts the bottom side on the bottom face", () => {
    const bottom = faceDrawings(drawings, true);
    expect(bottom.silk.map((item) => item.id)).toEqual([2]);
    expect(bottom.copper).toEqual([]);
    expect(bottom.bare.map((item) => item.id)).toEqual([5]);
  });

  it("leaves documentation and keepouts off the board", () => {
    const all = [faceDrawings(drawings, false), faceDrawings(drawings, true)].flatMap((face) => [...face.silk, ...face.copper, ...face.bare]);
    expect(all.some((item) => item.id === 6 || item.id === 7)).toBe(false);
  });
});
