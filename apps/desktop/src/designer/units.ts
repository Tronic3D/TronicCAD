// The units of a symbol while it is drawn: A, B … each with its own drawing
// and, where wanted, a second form (De Morgan). No units means one drawing.
import { PinDef, SymbolUnit } from "../schematic/types";
import { DrawnSymbol, nextPinNumber, symbolProblem } from "./symbol";

/** Which drawing is on the canvas. */
export interface Sheet {
  unit: number;
  alternate: boolean;
}

export const FIRST_SHEET: Sheet = { unit: 0, alternate: false };

/** A, B … Z, AA: the first name not taken yet. */
export function nextUnitName(units: SymbolUnit[]): string {
  const taken = new Set(units.map((unit) => unit.name));
  for (let n = 0; ; n++) {
    let name = "";
    for (let rest = n; rest >= 0; rest = Math.floor(rest / 26) - 1) name = String.fromCharCode(65 + (rest % 26)) + name;
    if (!taken.has(name)) return name;
  }
}

/** The drawing on the canvas. */
export function drawingOf(single: DrawnSymbol, units: SymbolUnit[], sheet: Sheet): DrawnSymbol {
  const unit = units[sheet.unit];
  if (!unit) return single;
  const drawing = sheet.alternate && unit.alternate ? unit.alternate : unit;
  return { graphics: drawing.graphics, pins: drawing.pins };
}

/** The units with the drawing on the canvas changed. */
export function withDrawing(units: SymbolUnit[], sheet: Sheet, next: DrawnSymbol): SymbolUnit[] {
  return units.map((unit, index) => {
    if (index !== sheet.unit) return unit;
    return sheet.alternate && unit.alternate ? { ...unit, alternate: { ...next } } : { ...unit, ...next };
  });
}

/** One more unit, empty. The first call turns the one drawing into unit A. */
export function addUnit(single: DrawnSymbol, units: SymbolUnit[]): SymbolUnit[] {
  const all: SymbolUnit[] = units.length > 0 ? units : [{ name: "A", ...single }];
  return [...all, { name: nextUnitName(all), graphics: [], pins: [] }];
}

/** A unit once more, for the next gate of the same kind: same drawing, the following pin numbers. */
export function copyUnit(units: SymbolUnit[], index: number): SymbolUnit[] {
  const unit = units[index];
  if (!unit) return units;
  let pins: PinDef[] = units.flatMap((entry) => entry.pins);
  const numbers = new Map<string, string>();
  for (const pin of unit.pins) {
    const number = nextPinNumber(pins);
    numbers.set(pin.number, number);
    pins = [...pins, { ...pin, number }];
  }
  const renumber = <T extends DrawnSymbol>(drawing: T): T => {
    const copy = structuredClone(drawing);
    for (const pin of copy.pins) {
      const number = numbers.get(pin.number) ?? pin.number;
      if (pin.name === pin.number) pin.name = number;
      pin.number = number;
    }
    return copy;
  };
  const copy: SymbolUnit = { ...renumber(unit), name: nextUnitName(units), alternate: unit.alternate ? renumber(unit.alternate) : unit.alternate };
  return [...units, copy];
}

/** What is left after a unit went. A last unit without a second form is a plain symbol again. */
export function removeUnit(single: DrawnSymbol, units: SymbolUnit[], index: number): { single: DrawnSymbol; units: SymbolUnit[] } {
  const left = units.filter((_, i) => i !== index);
  const last = left.length === 1 ? left[0] : undefined;
  if (last && !last.alternate) return { single: { graphics: last.graphics, pins: last.pins }, units: [] };
  return { single, units: left };
}

export interface UnitProblem {
  unit: string;
  code: NonNullable<ReturnType<typeof symbolProblem>>["code"] | "unitName" | "alternatePins";
  detail: string;
}

/** What the backend would refuse in the units, found early. */
export function unitsProblem(units: SymbolUnit[]): UnitProblem | null {
  const names = new Set<string>();
  for (const unit of units) {
    const name = unit.name.trim();
    if (name === "" || /\s/.test(name) || names.has(name)) return { unit: unit.name, code: "unitName", detail: unit.name };
    names.add(name);
    const problem = symbolProblem(unit) ?? (unit.alternate ? symbolProblem(unit.alternate) : null);
    if (problem) return { unit: name, ...problem };
    if (unit.alternate) {
      const numbers = (pins: PinDef[]) =>
        pins
          .map((pin) => pin.number.trim())
          .sort()
          .join("\n");
      if (numbers(unit.pins) !== numbers(unit.alternate.pins)) return { unit: name, code: "alternatePins", detail: "" };
    }
  }
  return null;
}
