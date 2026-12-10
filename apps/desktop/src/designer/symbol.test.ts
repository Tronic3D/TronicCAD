import { describe, expect, it } from "vitest";
import { GRID } from "../schematic/geometry";
import { PinDef } from "../schematic/types";
import { arrangeAsBox, boxSymbol, hitItem, mirrorGraphic, mirrorItems, moveItem, moveOrigin, nextPinNumber, removeItem, rotateGraphic, symbolProblem, turnPin } from "./symbol";

const g = (x: number, y: number) => ({ x: x * GRID, y: y * GRID });

describe("drawn symbol", () => {
  const box = boxSymbol([
    { number: "1", name: "IN", kind: "input", side: "left" },
    { number: "2", name: "GND", kind: "power_in", side: "left" },
    { number: "3", name: "OUT", kind: "output", side: "right" },
  ]);

  it("starts as the same box the backend draws from a pin list", () => {
    // Two rows: the box spans 8 grid units either side, pins 3 grid units long.
    expect(box.graphics).toEqual([{ type: "rect", a: g(-8, -3), b: g(8, 3) }]);
    expect(box.pins.map((pin) => [pin.number, pin.at, pin.direction])).toEqual([
      ["1", g(-11, -1), "right"],
      ["2", g(-11, 1), "right"],
      ["3", g(11, -1), "left"],
    ]);
    expect(symbolProblem(box)).toBeNull();
  });

  it("finds pins before the outline they touch", () => {
    expect(hitItem(box, g(-9, -1), GRID / 4)).toEqual({ kind: "pin", index: 0 });
    expect(hitItem(box, g(0, -3), GRID / 4)).toEqual({ kind: "graphic", index: 0 });
    expect(hitItem(box, g(0, 0), GRID / 4)).toBeNull();
  });

  it("keeps pins on the grid when they move and moves graphics freely", () => {
    const moved = moveItem(box, { kind: "pin", index: 0 }, { x: 0.4 * GRID, y: 1.6 * GRID });
    expect(moved.pins[0]?.at).toEqual(g(-11, 1));
    const shifted = moveItem(box, { kind: "graphic", index: 0 }, { x: GRID / 2, y: 0 });
    expect(shifted.graphics[0]).toEqual({ type: "rect", a: g(-7.5, -3), b: g(8.5, 3) });
  });

  it("turns a pin clockwise and numbers new pins after the highest", () => {
    const pin = box.pins[0];
    if (!pin) throw new Error("no pin");
    expect(turnPin(pin).direction).toBe("down");
    expect(turnPin(turnPin(turnPin(turnPin(pin)))).direction).toBe("right");
    expect(nextPinNumber(box.pins)).toBe("4");
    expect(nextPinNumber([])).toBe("1");
  });

  it("reports what the backend would refuse", () => {
    expect(symbolProblem({ graphics: [], pins: [] })?.code).toBe("noPins");
    const twice = { ...box, pins: [...box.pins, { ...(box.pins[0] as PinDef), at: g(-11, 3) }] };
    expect(symbolProblem(twice)).toEqual({ code: "duplicate", detail: "1" });
    const off = { ...box, pins: [{ ...(box.pins[0] as PinDef), at: { x: GRID / 2, y: 0 } }] };
    expect(symbolProblem(off)?.code).toBe("offGrid");
    expect(removeItem(box, { kind: "pin", index: 2 }).pins).toHaveLength(2);
  });
});

describe("copy of a TronicCAD part", () => {
  it("takes drawing, pins and prefix without touching the original", async () => {
    const { copyOfBuiltin } = await import("./symbol");
    const original = {
      name: "Op amp",
      reference_prefix: "U",
      graphics: [{ type: "polygon" as const, points: [{ x: 0, y: 0 }, { x: 1, y: 1 }, { x: 0, y: 2 }], filled: false }],
      pins: [
        { number: "1", name: "IN +", kind: "input" as const, at: { x: -5080000, y: 0 }, direction: "right" as const, length: 2540000, hide_name: false, hide_number: false },
        { number: "2", name: "OUT", kind: "output" as const, at: { x: 5080000, y: 0 }, direction: "left" as const, length: 2540000, hide_name: false, hide_number: false },
      ],
    };
    const copy = copyOfBuiltin(original);
    expect(copy.prefix).toBe("U");
    expect(copy.pinsText).toBe("1 IN_+ input left\n2 OUT output right");
    copy.drawn.pins[0]!.name = "changed";
    expect(original.pins[0]!.name).toBe("IN +");
    expect(copy.drawn.graphics).toEqual(original.graphics);
  });
});

describe("turning, mirroring and the origin", () => {
  const pin = (x: number, y: number, direction: "left" | "right"): PinDef => ({
    number: "1",
    name: "A",
    kind: "passive",
    at: { x, y },
    direction,
    length: 3 * GRID,
    hide_name: false,
    hide_number: false,
  });

  it("mirrors the whole symbol about the vertical axis, pins turn round", () => {
    const symbol = { graphics: [{ type: "rect" as const, a: { x: -GRID, y: 0 }, b: { x: 2 * GRID, y: GRID } }], pins: [pin(-4 * GRID, 0, "right")] };
    const mirrored = mirrorItems(symbol, null);
    expect(mirrored.pins[0]).toMatchObject({ at: { x: 4 * GRID, y: 0 }, direction: "left" });
    expect(mirrored.graphics[0]).toMatchObject({ a: { x: GRID }, b: { x: -2 * GRID } });
  });

  it("keeps the sweep of a mirrored arc", () => {
    const arc = { type: "arc" as const, center: { x: GRID, y: 0 }, radius: GRID, start_deg: 0, end_deg: 90 };
    expect(mirrorGraphic(arc)).toEqual({ ...arc, center: { x: -GRID, y: 0 }, start_deg: 90, end_deg: 180 });
  });

  it("turns a line a quarter about its first point", () => {
    const line = { type: "line" as const, points: [{ x: 0, y: 0 }, { x: GRID, y: 0 }] };
    expect(rotateGraphic(line)).toEqual({ type: "line", points: [{ x: 0, y: 0 }, { x: 0, y: GRID }] });
  });

  it("moves the origin onto the pin grid", () => {
    const moved = moveOrigin({ graphics: [], pins: [pin(2 * GRID, GRID, "left")] }, { x: 2.2 * GRID, y: 0.9 * GRID });
    expect(moved.pins[0]?.at).toEqual({ x: 0, y: 0 });
  });
});

describe("arranging as a box", () => {
  const pin = (number: string, extra: Partial<PinDef> = {}): PinDef => ({
    number,
    name: `P${number}`,
    kind: "passive",
    at: { x: 0, y: Number(number) * GRID },
    direction: "right",
    length: 3 * GRID,
    hide_name: false,
    hide_number: false,
    ...extra,
  });

  it("keeps the graphic style and what is shown of each pin", () => {
    const arranged = arrangeAsBox([pin("1", { style: "clock" }), pin("2", { hide_name: true }), pin("3", { direction: "left", style: "inverted" })]);
    expect(arranged.pins.map((p) => [p.number, p.style ?? "line", p.hide_name])).toEqual([
      ["1", "clock", false],
      ["2", "line", true],
      ["3", "inverted", false],
    ]);
  });

  it("splits pins that all point the same way over both sides", () => {
    const arranged = arrangeAsBox(["1", "2", "3", "4"].map((n) => pin(n)));
    expect(arranged.pins.map((p) => p.direction)).toEqual(["right", "right", "left", "left"]);
  });
});
