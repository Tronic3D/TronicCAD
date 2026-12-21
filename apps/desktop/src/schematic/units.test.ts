import { describe, expect, it } from "vitest";
import { componentBounds, pinPoints } from "./geometry";
import { Component, PartUnits, PinDef, SymbolDef } from "./types";
import { alike, freeSlots, nextSlot, shownReference, slotsFor, symbolOf, unitReference } from "./units";

const pin = (number: string, kind: PinDef["kind"], x: number, y: number): PinDef => ({ number, name: "", kind, at: { x, y }, direction: "left", length: 1, hide_name: false, hide_number: false });
const amp = (a: string, y: string, x = 0) => [pin(a, "input", x - 4, 0), pin(y, "output", x + 4, 0)];
const symbol = {
  id: "lib:dual",
  name: "Dual",
  kind: "part",
  graphics: [],
  pins: [...amp("1", "2"), ...amp("3", "4", 20), pin("8", "power_in", 40, 0)],
  units: [
    { name: "A", graphics: [], pins: amp("1", "2"), alternate: { graphics: [], pins: [pin("1", "input", -4, 2), pin("2", "output", 4, 0)] } },
    { name: "B", graphics: [], pins: amp("3", "4") },
    { name: "C", graphics: [], pins: [pin("8", "power_in", 0, 0)] },
  ],
} as unknown as SymbolDef;
const [a, b, c] = symbol.units!;
const component = (patch: Partial<Component>) => ({ id: 1, symbol: symbol.id, reference: "U1", value: "", at: { x: 100, y: 0 }, rotation: 0, mirror: false, ...patch }) as Component;
const part = (reference: string, units: string[]): PartUnits => ({ reference, symbol: symbol.id, footprint: null, placed: units.map((unit, id) => ({ unit, sheet: 1, id })) });

describe("units of a part", () => {
  it("draws the unit, its second form, or the whole symbol", () => {
    const symbols = { [symbol.id]: symbol };
    const points = (patch: Partial<Component>) => pinPoints(symbolOf(symbols, component(patch))!, component(patch));
    expect(points({ unit: "B" })).toEqual([{ x: 96, y: 0 }, { x: 104, y: 0 }]);
    expect(points({ unit: "A", alternate: true })[0]).toEqual({ x: 96, y: 2 });
    expect(points({})).toHaveLength(5);
    // A unit the symbol no longer has draws the whole symbol.
    expect(points({ unit: "Z" })).toHaveLength(5);
    expect(symbolOf(symbols, component({ unit: "B" }))).toBe(symbolOf(symbols, component({ unit: "B" })));
    expect(componentBounds(symbolOf(symbols, component({ unit: "C" }))!, component({ unit: "C" })).maxX).toBe(100);
  });

  it("names units like the backend", () => {
    expect(shownReference(component({ unit: "B" }))).toBe("U1B");
    expect(shownReference(component({}))).toBe("U1");
    expect(unitReference("U1", "2")).toBe("U1.2");
  });

  it("knows which units are of one kind", () => {
    expect(alike(a!, b!)).toBe(true);
    expect(alike(a!, c!)).toBe(false);
  });

  it("places free units first, staying with the part just begun", () => {
    const parts = [part("U1", ["A"]), part("U2", ["A"])];
    expect(freeSlots(parts, symbol).map((slot) => unitReference(slot.reference, slot.unit))).toEqual(["U1B", "U1C", "U2B", "U2C"]);
    expect(nextSlot(parts, symbol)).toEqual({ reference: "U1", unit: "B" });
    expect(nextSlot(parts, symbol, null, "U2")).toEqual({ reference: "U2", unit: "B" });
    expect(nextSlot(parts, symbol, { reference: "U1", unit: "C" })).toEqual({ reference: "U1", unit: "C" });
    // A chosen unit that was placed meanwhile gives way; a full part begins a new one.
    expect(nextSlot(parts, symbol, { reference: "U1", unit: "A" })).toEqual({ reference: "U1", unit: "B" });
    expect(nextSlot([part("U1", ["A", "B", "C"])], symbol)).toEqual({ reference: "", unit: "A" });
    expect(nextSlot([], { ...symbol, units: undefined })).toBeNull();
  });

  it("offers only places of the same kind", () => {
    expect(slotsFor([part("U1", ["A", "B"]), part("U2", ["C"])], symbol, "A").map((slot) => `${slot.reference}${slot.unit}${slot.taken ? "*" : ""}`)).toEqual(["U1A*", "U1B*", "U2A", "U2B"]);
  });
});
