import { describe, expect, it } from "vitest";
import { fitForm, fitSlot, holeReach, mirrorForm, onPad, padBounds, padLook, PadOutline, quarterTurn, slotLength, traceHole, tracePad, withLook, withSlot } from "./padShape";

const MM = 1_000_000;
const pad = (more: Partial<PadOutline> = {}): PadOutline => ({ at: { x: 0, y: 0 }, size: { x: 4 * MM, y: 2 * MM }, shape: "rect", ...more });

/** Records what is drawn. */
function recorder() {
  const calls: [string, ...number[]][] = [];
  const ctx = new Proxy({}, { get: (_, name) => (...args: number[]) => void calls.push([String(name), ...args]) });
  return { calls, ctx: ctx as unknown as CanvasRenderingContext2D };
}

describe("pad shapes", () => {
  it("draws plain pads as before and others corner by corner", () => {
    const plain = recorder();
    tracePad(plain.ctx, pad(), 10, 20, 1 / MM);
    expect(plain.calls).toEqual([["rect", 8, 19, 4, 2]]);
    const rounded = recorder();
    tracePad(rounded.ctx, pad({ corner: MM / 2 }), 10, 20, 1 / MM);
    expect(rounded.calls.map(([name]) => name)).toEqual(["moveTo", "arcTo", "arcTo", "arcTo", "arcTo", "closePath"]);
    expect(rounded.calls[1]).toEqual(["arcTo", 12, 19, 12, 20, 0.5]);
  });

  it("widens the bottom and turns clockwise", () => {
    const drawn = recorder();
    tracePad(drawn.ctx, pad({ taper_x: 2 * MM }), 0, 0, 1 / MM);
    expect(drawn.calls.slice(1, 5)).toEqual([["lineTo", 1.5, -1], ["lineTo", 2.5, 1], ["lineTo", -2.5, 1], ["lineTo", -1.5, -1]]);
    const turned = recorder();
    tracePad(turned.ctx, pad({ angle: 90_000 }), 0, 0, 1 / MM);
    // The top right corner goes to the bottom right.
    expect(turned.calls[1]![1]).toBeCloseTo(1);
    expect(turned.calls[1]![2]).toBeCloseTo(2);
  });

  it("knows the box around a pad", () => {
    expect(padBounds(pad())).toEqual({ minX: -2 * MM, minY: -MM, maxX: 2 * MM, maxY: MM });
    const square = padBounds(pad({ size: { x: 2 * MM, y: 2 * MM }, angle: 45_000 }));
    expect(square.maxX).toBeCloseTo(Math.SQRT2 * MM, 0);
    // A lying oblong, turned: half the straight part at an angle, and its round end.
    const oblong = padBounds(pad({ shape: "oblong", angle: 30_000 }));
    expect(oblong.maxX).toBeCloseTo((Math.cos(Math.PI / 6) + 1) * MM, 0);
    expect(oblong.maxY).toBeCloseTo((0.5 + 1) * MM, 0);
  });

  it("finds a pad under the cursor as it lies", () => {
    const turned = pad({ angle: 90_000 });
    expect(onPad(turned, { x: 0, y: 1.9 * MM })).toBe(true);
    expect(onPad(turned, { x: 1.9 * MM, y: 0 })).toBe(false);
    const trapezoid = pad({ taper_x: 2 * MM });
    expect(onPad(trapezoid, { x: 2.3 * MM, y: 0.9 * MM })).toBe(true);
    expect(onPad(trapezoid, { x: 2.3 * MM, y: -0.9 * MM })).toBe(false);
  });

  it("names the shape and starts a new one with usual values", () => {
    expect(padLook(pad())).toBe("rect");
    expect(withLook(pad(), "rounded")).toEqual(pad({ corner: 250_000 }));
    expect(padLook(withLook(pad(), "trapezoid"))).toBe("trapezoid");
    expect(withLook(pad({ corner: 5, angle: 10_000 }), "round")).toEqual(pad({ shape: "round" }));
    expect(withLook(pad({ corner: 5, angle: 10_000 }), "rect")).toEqual(pad({ angle: 10_000 }));
  });

  it("cuts a radius back that no longer fits", () => {
    expect(fitForm(pad({ size: { x: MM, y: MM }, corner: 2 * MM })).corner).toBe(MM / 2);
  });

  it("turns and mirrors the form with the pad", () => {
    const start = pad({ taper_x: MM, angle: 10_000 });
    expect(quarterTurn(start)).toEqual(pad({ size: { x: 2 * MM, y: 4 * MM }, taper_y: -MM, angle: 10_000 }));
    expect([1, 2, 3, 4].reduce((p) => quarterTurn(p), start)).toEqual(start);
    expect(mirrorForm(pad({ taper_y: MM, angle: 10_000 }))).toEqual(pad({ taper_y: -MM, angle: -10_000 }));
  });

  it("draws, finds, turns and mirrors further copper of a composed pad", () => {
    // Anticlockwise on screen; it is drawn the other way round, like the pad itself.
    const tongue = [{ x: 0, y: 0 }, { x: 0, y: MM }, { x: 5 * MM, y: MM }, { x: 5 * MM, y: 0 }];
    const composed = pad({ extra: [tongue] });
    const drawn = recorder();
    tracePad(drawn.ctx, composed, 0, 0, 1 / MM);
    expect(drawn.calls).toEqual([["rect", -2, -1, 4, 2], ["moveTo", 5, 0], ["lineTo", 5, 1], ["lineTo", 0, 1], ["lineTo", 0, 0], ["closePath"]]);
    expect(padBounds(composed).maxX).toBe(5 * MM);
    expect(onPad(composed, { x: 4 * MM, y: MM / 2 })).toBe(true);
    expect(onPad(composed, { x: 4 * MM, y: -MM / 2 })).toBe(false);
    expect(quarterTurn(composed).extra![0]![3]).toEqual({ x: 0, y: 5 * MM });
    expect(mirrorForm(composed).extra![0]![2]).toEqual({ x: -5 * MM, y: MM });
    expect(withLook(composed, "round").extra).toEqual([tongue]);
  });

  it("draws, turns and edits a slot", () => {
    const round = { ...pad(), drill: MM };
    const long = withSlot(round, 3 * MM);
    expect(long.slot).toEqual({ size: { x: 3 * MM, y: MM } });
    expect(slotLength(long)).toBe(3 * MM);
    expect(holeReach(long)).toEqual({ x: MM, y: 0 });
    const turned = quarterTurn(long);
    expect(holeReach(turned).y).toBeCloseTo(MM);
    expect(mirrorForm({ ...long, slot: { size: { x: 3 * MM, y: MM }, angle: 10_000 } }).slot).toEqual({ size: { x: 3 * MM, y: MM }, angle: -10_000 });
    // The width follows the drill; no longer than the drill it is a round hole.
    expect(fitSlot({ ...long, drill: 2 * MM }).slot).toEqual({ size: { x: 3 * MM, y: 2 * MM } });
    expect(withSlot(long, MM).slot).toBeUndefined();
    expect(fitSlot({ ...long, drill: null }).slot).toBeUndefined();
    const drawn = recorder();
    traceHole(drawn.ctx, long, 0, 0, 1 / MM);
    expect(drawn.calls.map((call) => call.slice(0, 4))).toEqual([["arc", 1, 0, 0.5], ["arc", -1, 0, 0.5], ["closePath"]]);
  });
});
