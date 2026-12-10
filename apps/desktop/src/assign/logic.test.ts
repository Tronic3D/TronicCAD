import { describe, expect, it } from "vitest";
import { assignments, autoAssign, DEFAULT_FILTER, filterMatches, matchesPart, nextWithout, partKey } from "./logic";
import type { AssignFootprint, AssignPart } from "./types";

const part = (reference: string, id: number, extra: Partial<AssignPart> = {}): AssignPart => ({
  sheet: 1,
  id,
  reference,
  value: "",
  symbol: "s",
  symbolName: "S",
  pins: 2,
  filters: [],
  footprint: null,
  symbolFootprint: null,
  ...extra,
});
const footprint = (id: string, name: string, pads: number, library = "tronic"): AssignFootprint => ({ id, name, library, pads, mount: "smd", group: null });

describe("footprint filters", () => {
  it("match like KiCad: * any run, ? one character or none, case ignored", () => {
    expect(filterMatches("R_*", "R_0805_2012Metric")).toBe(true);
    expect(filterMatches("r_*metric", "R_0805_2012Metric")).toBe(true);
    expect(filterMatches("SOIC?8*", "SOIC-8_3.9x4.9mm")).toBe(true);
    expect(filterMatches("SOIC?8*", "SOIC8")).toBe(true);
    expect(filterMatches("SOIC?8*", "SOIC--8")).toBe(false);
    expect(filterMatches("C_*", "R_0805")).toBe(false);
  });

  it("combine symbol filters, pin count, library and text", () => {
    const resistor = part("R1", 1, { filters: ["R_*"] });
    const fits = footprint("kicad:Resistor_SMD:R_0805", "R_0805", 2, "kicad:Resistor_SMD");
    const other = footprint("kicad:Capacitor_SMD:C_0805", "C_0805", 2, "kicad:Capacitor_SMD");
    const three = footprint("x", "R_Array", 3);
    expect(matchesPart(fits, resistor, DEFAULT_FILTER, null)).toBe(true);
    expect(matchesPart(other, resistor, DEFAULT_FILTER, null)).toBe(false);
    expect(matchesPart(other, resistor, { ...DEFAULT_FILTER, symbolFilters: false }, null)).toBe(true);
    expect(matchesPart(three, resistor, DEFAULT_FILTER, null)).toBe(false);
    expect(matchesPart(fits, resistor, { ...DEFAULT_FILTER, library: true }, "kicad:Capacitor_SMD")).toBe(false);
    expect(matchesPart(fits, resistor, { ...DEFAULT_FILTER, text: "0805 r_" }, null)).toBe(true);
    expect(matchesPart(fits, resistor, { ...DEFAULT_FILTER, text: "0603" }, null)).toBe(false);
  });
});

describe("assigning", () => {
  it("jumps to the next part without a footprint, going round", () => {
    const parts = [part("R1", 1), part("R2", 2, { footprint: "chip:0805" }), part("R3", 3, { symbolFootprint: "chip:0603" }), part("R4", 4)];
    expect(nextWithout(parts, new Map(), 0)).toBe(3);
    expect(nextWithout(parts, new Map([[partKey(parts[3]!), "chip:0805"]]), 0)).toBe(0);
    expect(nextWithout(parts, new Map([[partKey(parts[0]!), "a"], [partKey(parts[3]!), "b"]]), 0)).toBeNull();
  });

  it("fills only parts without a footprint: the symbol's, else the only fitting one", () => {
    const parts = [
      part("R1", 1, { footprint: "chip:1206" }),
      part("R2", 2, { symbolFootprint: "chip:0603" }),
      part("R3", 3, { filters: ["R_*"] }),
      part("C1", 4, { filters: ["C_*"] }),
      part("U1", 5),
    ];
    const footprints = [footprint("r", "R_0805", 2), footprint("c1", "C_0805", 2), footprint("c2", "C_0603", 2)];
    const result = autoAssign(parts, new Map(), footprints);
    expect([...result]).toEqual([
      ["1:2", "chip:0603"],
      ["1:3", "r"],
    ]);
    expect(assignments(parts, result)).toEqual([
      { sheet: 1, id: 2, footprint: "chip:0603" },
      { sheet: 1, id: 3, footprint: "r" },
    ]);
  });

  it("sends a removal, and nothing for a change back to what the schematic has", () => {
    const parts = [part("R1", 1, { footprint: "chip:0805" }), part("R2", 2, { footprint: "chip:0603" })];
    const pending = new Map<string, string | null>([
      ["1:1", null],
      ["1:2", "chip:0603"],
    ]);
    expect(assignments(parts, pending)).toEqual([{ sheet: 1, id: 1, footprint: null }]);
  });
});
