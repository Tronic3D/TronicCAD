import { describe, expect, it } from "vitest";
import { fit, footprintBox } from "./Preview";

describe("part previews", () => {
  it("fit what they show into the picture, centred, with a margin", () => {
    const { scale, ox, oy } = fit({ minX: -2, minY: -1, maxX: 2, maxY: 1 }, 200, 100, 10);
    // 180 px for 4 units across, 80 px for 2 units down: the height decides.
    expect(scale).toBe(40);
    expect(ox + -2 * scale).toBe(20);
    expect(oy + -1 * scale).toBe(10);
    expect(ox + 2 * scale).toBe(180);
  });

  it("show the whole footprint: courtyard, pads reaching out and print", () => {
    const box = footprintBox({
      name: "R",
      courtyard: [
        { x: -1, y: -1 },
        { x: 1, y: 1 },
      ],
      pads: [{ number: "1", at: { x: 2, y: 0 }, size: { x: 2, y: 1 }, shape: "rect", drill: null }],
      silk: [
        [
          { x: -3, y: 0 },
          { x: 0, y: 4 },
        ],
      ],
    });
    expect(box).toEqual({ minX: -3, minY: -1, maxX: 3, maxY: 4 });
  });
});
