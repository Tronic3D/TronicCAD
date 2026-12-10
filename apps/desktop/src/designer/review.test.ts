import { describe, expect, it } from "vitest";
import { PadDef } from "./model";
import { Pinout } from "./pinouts";
import { bodyFor, checkedCount, footprintShape, reviewCandidates, stillToCheck, withoutEntries } from "./review";

const MM = 1_000_000;
const pins = (names: string[]) => names.map((name, i) => ({ number: String(i + 1), name, functions: [] }));
const dip = (title: string, page: number, names = ["VCC", "A", "B", "GND", "C", "D", "E", "F"]): Pinout => ({ page, title, arrangement: "dual", pins: pins(names) });
const pad = (number: string, x: number, y: number, w: number, h: number, drill: number | null = null): PadDef => ({
  number,
  at: { x: x * MM, y: y * MM },
  size: { x: w * MM, y: h * MM },
  shape: "rect",
  drill: drill === null ? null : drill * MM,
  plated: drill !== null,
});

describe("check list of a datasheet", () => {
  it("makes one entry for drawings that give the same part", () => {
    const list = reviewCandidates({ name: "X", pinouts: [dip("8 PDIP", 3), dip("8 PDIP", 9), dip("8 DIP", 4)] }, "TST");
    expect(list).toHaveLength(1);
    expect(list[0]!.name).toBe("TST 8 PDIP");
    expect(list[0]!.titles).toEqual(["8 PDIP", "8 DIP"]);
    expect(list[0]!.pages).toEqual([3, 9, 4]);
    expect(list[0]!.status).toBe("open");
  });

  it("keeps packages apart when pins or footprint differ", () => {
    const other = dip("8 PDIP", 5, ["GND", "A", "B", "VCC", "C", "D", "E", "F"]);
    const soic = dip("8 SOIC", 6);
    const list = reviewCandidates({ name: null, pinouts: [dip("8 PDIP", 3), other, soic] }, "TST");
    expect(list.map((entry) => entry.titles[0])).toEqual(["8 PDIP", "8 PDIP", "8 SOIC"]);
    expect(list[0]!.preset).not.toBe(list[2]!.preset);
  });

  it("never merges drawings without a footprint", () => {
    const odd: Pinout = { page: 1, title: "7 XYZ", arrangement: "dual", pins: pins(["A", "B", "C", "D", "E", "F", "G"]) };
    const list = reviewCandidates({ name: null, pinouts: [odd, { ...odd, page: 2 }] }, "P");
    expect(list).toHaveLength(2);
    expect(list[0]!.preset).toBeNull();
  });

  it("counts only checked entries", () => {
    const list = reviewCandidates({ name: null, pinouts: [dip("8 PDIP", 1), dip("8 SOIC", 2)] }, "P");
    expect(checkedCount(list)).toBe(0);
    list[1]!.status = "checked";
    expect(checkedCount(list)).toBe(1);
  });
});

describe("body and picture of a footprint", () => {
  it("puts the body of a DIP between its rows of holes", () => {
    const pads = [pad("1", -3.81, -3.81, 1.6, 1.6, 0.8), pad("8", 3.81, -3.81, 1.6, 1.6, 0.8), pad("4", -3.81, 3.81, 1.6, 1.6, 0.8)];
    const body = bodyFor(pads, "dual");
    expect(body.width).toBe(6.35 * MM);
    expect(body.height).toBe(3.3 * MM);
    expect(body.length).toBeGreaterThan(7.62 * MM);
  });

  it("covers all pads of a package with pads underneath", () => {
    const pads = [pad("1", -2, 0, 0.8, 0.3), pad("2", 2, 0, 0.8, 0.3), pad("3", 0, 2, 0.3, 0.8), pad("4", 0, -2, 0.3, 0.8)];
    expect(bodyFor(pads, "quad_exposed")).toEqual({ width: 4.8 * MM, length: 4.8 * MM, height: 0.9 * MM });
    expect(bodyFor(pads, "quad")).toEqual({ width: 3.2 * MM, length: 3.2 * MM, height: 1.2 * MM });
  });

  it("draws a courtyard around the pads and marks pin 1", () => {
    const shape = footprintShape("T", [pad("1", -1, 0, 1, 1), pad("2", 1, 0, 1, 1)]);
    expect(shape.courtyard).toEqual([
      { x: -1.75 * MM, y: -0.75 * MM },
      { x: 1.75 * MM, y: 0.75 * MM },
    ]);
    expect(shape.silk).toHaveLength(1);
    expect(shape.pads).toHaveLength(2);
  });
});

describe("what is left to check", () => {
  const entry = (key: string, status: string) => ({ key, name: key, titles: [key], pages: [1], pinout: { page: 1, title: key, arrangement: "dual", pins: [] }, preset: null, status });

  it("drops the given entries and is null when nothing is left", () => {
    const list = [entry("a", "open"), entry("b", "checked")] as never[];
    expect(withoutEntries(list, ["a"])!.map((e: { key: string }) => e.key)).toEqual(["b"]);
    expect(withoutEntries(list, ["a", "b"])).toBeNull();
    expect(withoutEntries(null, [])).toBeNull();
  });

  it("leaves out entries an older version marked as taken", () => {
    expect(stillToCheck([entry("a", "saved"), entry("b", "open")])!.map((e) => e.key)).toEqual(["b"]);
    expect(stillToCheck([entry("a", "saved")])).toBeNull();
    expect(stillToCheck("nonsense")).toBeNull();
  });
});
