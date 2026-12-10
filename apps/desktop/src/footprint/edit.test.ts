import { describe, expect, it } from "vitest";
import type { PadDef } from "../designer/model";
import { convertPads, footprintProblem, hitItem, measure, mirrorItems, MM, moveOrigin, newPad, nextPadNumber, rotateItem, snap } from "./edit";
import type { FootprintGraphic } from "./types";

const pad = (number: string, x: number, drill: number | null = null): PadDef => ({ number, at: { x, y: 0 }, size: { x: MM, y: 2 * MM }, shape: "rect", drill, plated: true });
const line: FootprintGraphic = { layer: "silk", width: 120_000, shape: { type: "line", points: [{ x: -2 * MM, y: 3 * MM }, { x: 2 * MM, y: 3 * MM }] } };

describe("footprint editing", () => {
  it("snaps to the chosen grid", () => {
    expect(snap({ x: 1.3 * MM, y: -0.6 * MM }, 0.5 * MM)).toEqual({ x: 1.5 * MM, y: -0.5 * MM });
  });

  it("finds pads before graphics and graphics near their line", () => {
    const drawing = { pads: [pad("1", 0)], graphics: [line] };
    expect(hitItem(drawing, { x: 0.2 * MM, y: 0.5 * MM }, 0.1 * MM)).toEqual({ kind: "pad", index: 0 });
    expect(hitItem(drawing, { x: MM, y: 3.05 * MM }, 0.1 * MM)).toEqual({ kind: "graphic", index: 0 });
    expect(hitItem(drawing, { x: MM, y: 5 * MM }, 0.1 * MM)).toBeNull();
    // Hidden layers are not hit.
    expect(hitItem(drawing, { x: MM, y: 3 * MM }, 0.1 * MM, () => false)).toBeNull();
  });

  it("turns a pad by swapping width and height, and mirrors everything about the origin", () => {
    const drawing = { pads: [pad("1", -MM), pad("2", MM)], graphics: [line] };
    expect(rotateItem(drawing, { kind: "pad", index: 0 }).pads[0]?.size).toEqual({ x: 2 * MM, y: MM });
    const mirrored = mirrorItems(drawing, null);
    expect(mirrored.pads.map((p) => p.at.x)).toEqual([MM, -MM]);
    expect(mirrored.graphics[0]?.shape).toEqual({ type: "line", points: [{ x: 2 * MM, y: 3 * MM }, { x: -2 * MM, y: 3 * MM }] });
  });

  it("moves the origin", () => {
    expect(moveOrigin({ pads: [pad("1", MM)], graphics: [] }, { x: MM, y: 0 }).pads[0]?.at).toEqual({ x: 0, y: 0 });
  });

  it("numbers new pads on and makes them of the chosen mount", () => {
    expect(nextPadNumber([pad("1", 0), pad("7", 0), pad("A", 0)])).toBe("8");
    expect(newPad([], { x: 0, y: 0 }, "smd").drill).toBeNull();
    expect(newPad([], { x: 0, y: 0 }, "tht").drill).toBe(MM);
  });

  it("converts pads between SMD and THT", () => {
    const tht = convertPads([pad("1", 0)], "tht");
    expect(tht[0]?.drill).toBe(600_000);
    expect(convertPads(tht, "smd")[0]?.drill).toBeNull();
  });

  it("finds what the backend would refuse", () => {
    expect(footprintProblem({ pads: [], graphics: [] })?.code).toBe("noPads");
    expect(footprintProblem({ pads: [pad("1", 0), pad("1", 3 * MM)], graphics: [] })).toEqual({ code: "duplicate", detail: "1" });
    expect(footprintProblem({ pads: [pad("1", 0, 2 * MM)], graphics: [] })?.code).toBe("drillTooLarge");
    expect(footprintProblem({ pads: [pad("1", 0), pad("2", 3 * MM)], graphics: [] })).toBeNull();
  });

  it("measures in millimetres", () => {
    expect(measure({ x: 0, y: 0 }, { x: 3 * MM, y: 4 * MM })).toEqual({ distance: 5, dx: 3, dy: 4 });
  });
});
