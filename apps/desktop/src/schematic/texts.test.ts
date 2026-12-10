import { describe, expect, it } from "vitest";
import { GRID } from "./geometry";
import { partTextSize, textAnchor, textAt } from "./texts";
import { Component, SymbolDef } from "./types";

const symbol = {
  id: "t:r",
  name: "R",
  kind: "part",
  graphics: [{ type: "rect", a: { x: -GRID, y: -2 * GRID }, b: { x: GRID, y: 2 * GRID } }],
  pins: [],
} as unknown as SymbolDef;

const part = (patch: Partial<Component> = {}): Component => ({
  id: 7,
  symbol: "t:r",
  reference: "R1",
  value: "10k",
  at: { x: 10 * GRID, y: 10 * GRID },
  rotation: 0,
  mirror: false,
  ...patch,
});

describe("reference and value of a part", () => {
  it("sit right of the symbol, the reference above the value", () => {
    const reference = textAnchor(part(), symbol, "reference", 20);
    const value = textAnchor(part(), symbol, "value", 20);
    expect(reference.x).toBeGreaterThan(11 * GRID);
    expect(reference.x).toBe(value.x);
    expect(reference.y).toBeLessThan(value.y);
  });

  it("sit where the user moved them, also while being dragged", () => {
    const moved = part({ value_at: { x: 0, y: 5 * GRID } });
    expect(textAnchor(moved, symbol, "value", 20)).toEqual({ x: 10 * GRID, y: 15 * GRID });
    expect(textAnchor(moved, symbol, "value", 20, { x: GRID, y: 0 })).toEqual({ x: 11 * GRID, y: 10 * GRID });
  });

  it("are found under the pointer, the moved value at its new place", () => {
    const moved = part({ value_at: { x: 0, y: 5 * GRID } });
    const symbols = { "t:r": symbol };
    const reference = textAnchor(moved, symbol, "reference", 20);
    expect(textAt([moved], symbols, { x: reference.x + GRID / 2, y: reference.y }, 20)).toMatchObject({ id: 7, field: "reference" });
    expect(textAt([moved], symbols, { x: 10.5 * GRID, y: 15 * GRID }, 20)).toMatchObject({ id: 7, field: "value" });
    expect(textAt([moved], symbols, { x: 0, y: 0 }, 20)).toBeNull();
  });

  it("are never smaller than eight pixels on screen", () => {
    expect(partTextSize(100)).toBe(1.1);
    expect(partTextSize(4) * 4).toBe(8);
  });
});
