import { describe, expect, it } from "vitest";
import { MIN_TEXT_PX, setFont } from "./render";

describe("text in the schematic", () => {
  it("keeps a readable size on screen when zoomed out", () => {
    const ctx = { font: "" } as CanvasRenderingContext2D;
    // Zoomed in: the size of the drawing.
    expect(setFont(ctx, 1.1, 20)).toBe(1.1);
    // Zoomed out to 4 pixels per grid unit: 1.1 units would be 4.4 pixels.
    expect(setFont(ctx, 1.1, 4) * 4).toBe(MIN_TEXT_PX);
    expect(ctx.font.startsWith(`${MIN_TEXT_PX / 4}px`)).toBe(true);
    // Without a scale, as for text that belongs to a symbol's drawing.
    expect(setFont(ctx, 0.5)).toBe(0.5);
  });
});
