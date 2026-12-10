import { describe, expect, it } from "vitest";
import { copperLayerOf, Drawing, drawingArea, drawingPoints, drawKindsFor, hitDrawing, isBottom, isCopperDraw, needsArea, shiftShape } from "./drawings";
import { MM } from "./geometry";

const p = (x: number, y: number) => ({ x: x * MM, y: y * MM });
const all = new Set(["silk_top", "keepout", "documentation"] as const);

const line: Drawing = { id: 1, layer: "silk_top", shape: { kind: "line", points: [p(0, 0), p(10, 0)] }, width: 0.2 * MM, filled: false };
const frame: Drawing = { id: 2, layer: "documentation", shape: { kind: "rect", a: p(20, 0), b: p(30, 10) }, width: 0.2 * MM, filled: false };
const keepout: Drawing = { id: 3, layer: "keepout", shape: { kind: "circle", center: p(50, 0), radius: 5 * MM }, width: 0, filled: true };
const label: Drawing = { id: 4, layer: "silk_top", shape: { kind: "text", at: p(0, 20), text: "REV", height: MM }, width: 0.15 * MM, filled: false };

describe("board drawings", () => {
  it("knows which layers need an area", () => {
    expect(needsArea("keepout")).toBe(true);
    expect(needsArea("mask_bottom")).toBe(true);
    expect(needsArea("paste_top")).toBe(true);
    expect(needsArea("silk_top")).toBe(false);
    expect(needsArea("mechanical")).toBe(false);
  });

  it("turns rectangles and circles into the same polygons as the backend", () => {
    expect(drawingArea(frame.shape)).toEqual([p(20, 0), p(30, 0), p(30, 10), p(20, 10)]);
    const circle = drawingArea(keepout.shape) ?? [];
    expect(circle).toHaveLength(36);
    expect(circle[0]).toEqual(p(55, 0));
    expect(drawingArea(line.shape)).toBeNull();
  });

  it("finds a line near its stroke, an outline near its edge and a keepout anywhere inside", () => {
    const drawings = [line, frame, keepout, label];
    expect(hitDrawing(drawings, p(5, 0.05), 0.1 * MM, all)).toBe(1);
    expect(hitDrawing(drawings, p(25, 5), 0.1 * MM, all)).toBeNull();
    expect(hitDrawing(drawings, p(20.05, 5), 0.1 * MM, all)).toBe(2);
    expect(hitDrawing(drawings, p(51, 1), 0.1 * MM, all)).toBe(3);
    expect(hitDrawing(drawings, p(0, 19.5), 0.1 * MM, all)).toBe(4);
  });

  it("does not find drawings on hidden layers", () => {
    expect(hitDrawing([line], p(5, 0), 0.1 * MM, new Set(["keepout"]))).toBeNull();
  });

  it("moves every point of a shape and covers text with its box", () => {
    expect(shiftShape(frame.shape, p(1, 2))).toEqual({ kind: "rect", a: p(21, 2), b: p(31, 12) });
    expect(shiftShape(label.shape, null)).toBe(label.shape);
    const [min, max] = drawingPoints(label);
    expect(min?.y).toBe(19 * MM);
    expect(max?.y).toBe(20 * MM);
  });
});

describe("copper drawings", () => {
  it("take only text in the draw tool and lie on the outer copper layers", () => {
    expect(drawKindsFor("copper_top")).toEqual(["text"]);
    expect(drawKindsFor("keepout")).not.toContain("text");
    expect(drawKindsFor("silk_top")).toContain("line");
    expect(isCopperDraw("copper_bottom")).toBe(true);
    expect(isCopperDraw("silk_top")).toBe(false);
    expect(isBottom("copper_bottom")).toBe(true);
    expect(copperLayerOf("copper_top", 4)).toBe(0);
    expect(copperLayerOf("copper_bottom", 4)).toBe(3);
    expect(copperLayerOf("copper_bottom", 1)).toBeNull();
    expect(copperLayerOf("silk_top", 2)).toBeNull();
  });
});
