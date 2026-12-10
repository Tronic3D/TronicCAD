import { describe, expect, it } from "vitest";
import { outlineAround, outlinePoints, presetOutline } from "./outlines";

const MM = 1_000_000;

describe("board outlines to start from", () => {
  it("are rectangles of the chosen size, in nanometres", () => {
    expect(outlinePoints(100, 80)).toEqual([
      { x: 0, y: 0 },
      { x: 100 * MM, y: 0 },
      { x: 100 * MM, y: 80 * MM },
      { x: 0, y: 80 * MM },
    ]);
    expect(presetOutline("euro", 0, 0)?.[2]).toEqual({ x: 160 * MM, y: 100 * MM });
    expect(presetOutline("none", 50, 50)).toBeNull();
    expect(presetOutline("rect", 0, 50)).toBeNull();
  });

  it("round the corners of a Raspberry Pi HAT and keep its size", () => {
    const hat = presetOutline("rpiHat", 0, 0) ?? [];
    expect(hat.length).toBe(28);
    expect(Math.min(...hat.map((p) => p.x))).toBe(0);
    expect(Math.max(...hat.map((p) => p.x))).toBe(65 * MM);
    expect(Math.max(...hat.map((p) => p.y))).toBe(56.5 * MM);
    // No corner point: the corner itself is cut off.
    expect(hat.some((p) => p.x === 0 && p.y === 0)).toBe(false);
  });

  it("go around parts with a margin, on whole millimetres", () => {
    const around = outlineAround([
      { x: 10.4 * MM, y: 5 * MM },
      { x: 30 * MM, y: 20.2 * MM },
    ]);
    expect(around).toEqual([
      { x: 7 * MM, y: 2 * MM },
      { x: 33 * MM, y: 2 * MM },
      { x: 33 * MM, y: 24 * MM },
      { x: 7 * MM, y: 24 * MM },
    ]);
    expect(outlineAround([])).toBeNull();
  });
});
