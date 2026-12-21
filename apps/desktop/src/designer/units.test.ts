import { describe, expect, it } from "vitest";
import { GRID } from "../schematic/geometry";
import { PinDef, SymbolUnit } from "../schematic/types";
import { DrawnSymbol } from "./symbol";
import { addUnit, copyUnit, drawingOf, nextUnitName, removeUnit, unitsProblem, withDrawing } from "./units";

const pin = (number: string, y = 0): PinDef => ({ number, name: number, kind: "passive", at: { x: 0, y: y * GRID }, direction: "right", length: GRID, hide_name: false, hide_number: false });
const gate: DrawnSymbol = { graphics: [], pins: [pin("1"), pin("2", 1), pin("3", 2)] };
const named = (name: string): SymbolUnit => ({ name, graphics: [], pins: [pin("1")] });

describe("units while drawing a symbol", () => {
  it("names units like a spreadsheet's columns and fills gaps", () => {
    expect(nextUnitName([])).toBe("A");
    expect(nextUnitName([named("A"), named("C")])).toBe("B");
    const alphabet = Array.from({ length: 26 }, (_, i) => named(String.fromCharCode(65 + i)));
    expect(nextUnitName(alphabet)).toBe("AA");
    expect(nextUnitName([...alphabet, named("AA")])).toBe("AB");
  });

  it("turns one drawing into unit A and back", () => {
    const units = addUnit(gate, []);
    expect(units.map((unit) => [unit.name, unit.pins.length])).toEqual([["A", 3], ["B", 0]]);
    expect(removeUnit({ graphics: [], pins: [] }, units, 1)).toEqual({ single: gate, units: [] });
  });

  it("copies a gate with the following pin numbers, in both forms", () => {
    const first: SymbolUnit = { name: "A", ...gate, alternate: structuredClone(gate) };
    const [, second] = copyUnit([first], 0);
    expect(second?.name).toBe("B");
    expect(second?.pins.map((p) => [p.number, p.name])).toEqual([["4", "4"], ["5", "5"], ["6", "6"]]);
    expect(second?.alternate?.pins.map((p) => p.number)).toEqual(["4", "5", "6"]);
    expect(first.pins[0]?.number).toBe("1");
    expect(unitsProblem([first, second!])).toBeNull();
  });

  it("changes only the drawing shown", () => {
    const units: SymbolUnit[] = [{ name: "A", ...gate, alternate: structuredClone(gate) }, named("B")];
    const sheet = { unit: 0, alternate: true };
    const next = withDrawing(units, sheet, { graphics: [], pins: [pin("9")] });
    expect(drawingOf(gate, next, sheet).pins[0]?.number).toBe("9");
    expect(next[0]?.pins).toEqual(gate.pins);
    expect(next[1]).toBe(units[1]);
  });

  it("finds what cannot be saved and says in which unit", () => {
    expect(unitsProblem([named("A"), named("A")])).toMatchObject({ unit: "A", code: "unitName" });
    expect(unitsProblem([named("A"), { ...named("B"), pins: [] }])).toMatchObject({ unit: "B", code: "noPins" });
    expect(unitsProblem([{ ...named("A"), alternate: { graphics: [], pins: [pin("2")] } }])).toMatchObject({ unit: "A", code: "alternatePins" });
  });
});
