import { describe, expect, it } from "vitest";
import { assignments, autoAssign, categoryOf, DEFAULT_FILTER, filterMatches, isBuiltinFootprint, libraryEquivalent, matchesPart, nextWithout, partKey, sortFootprints } from "./logic";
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
const footprint = (id: string, name: string, pads: number, library = "tronic", category = ""): AssignFootprint => ({ id, name, library, category, pads, mount: "smd", group: null });

describe("footprint filters", () => {
  it("match: * any run, ? one character or none, case ignored", () => {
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

describe("the category of a reference designator", () => {
  it("follows the letters of the reference", () => {
    expect(categoryOf("C1")?.designator).toBe("C");
    expect(categoryOf("c12")?.designator).toBe("C");
    expect(categoryOf("IC3")?.designator).toBe("U");
    expect(categoryOf("JP2")?.designator).toBe("JP");
    // An unknown combination falls back to its first letter.
    expect(categoryOf("JV1")?.designator).toBe("J");
    expect(categoryOf("#PWR01")).toBeNull();
    expect(categoryOf("ZZ9")).toBeNull();
  });

  it("shows a part without footprint filters only the footprints of its category", () => {
    // C1 of an older project: the built-in capacitor names no footprint filters.
    const c1 = part("C1", 1);
    const capacitor = footprint("lib:C_0805_2012Metric", "C_0805_2012Metric", 2, "tronic", "Capacitor_SMD");
    const tantalum = footprint("lib:CP_EIA-3216-18_Kemet-A", "CP_EIA-3216-18_Kemet-A", 2, "tronic", "Capacitor_Tantalum_SMD");
    const connector = footprint("lib:AMASS_XT30PW-F", "AMASS_XT30PW-F_1x02_P2.50mm_Horizontal", 2, "tronic", "Connector_AMASS");
    const own = footprint("own:cp10", "cp10", 2, "own:x", "");
    expect(matchesPart(capacitor, c1, DEFAULT_FILTER, null)).toBe(true);
    expect(matchesPart(tantalum, c1, DEFAULT_FILTER, null)).toBe(true);
    expect(matchesPart(connector, c1, DEFAULT_FILTER, null)).toBe(false);
    // Own footprints have no category and stay.
    expect(matchesPart(own, c1, DEFAULT_FILTER, null)).toBe(true);
    // Switched off, every footprint with two pads.
    expect(matchesPart(connector, c1, { ...DEFAULT_FILTER, category: false }, null)).toBe(true);
    // A designator without category limits nothing.
    expect(matchesPart(connector, part("ZZ1", 2), DEFAULT_FILTER, null)).toBe(true);
    // The symbol's own filters come first.
    const r1 = part("R1", 3, { filters: ["R_*"] });
    const resistor = footprint("lib:R_0805_2012Metric", "R_0805_2012Metric", 2, "tronic", "Resistor_SMD");
    expect(matchesPart(resistor, r1, DEFAULT_FILTER, null)).toBe(true);
    expect(matchesPart(capacitor, r1, DEFAULT_FILTER, null)).toBe(false);
  });

  it("is searched by name, library and category name", () => {
    const c1 = part("C1", 1);
    const capacitor = footprint("lib:C_0805_2012Metric", "C_0805_2012Metric", 2, "tronic", "Capacitor_SMD");
    const tht = footprint("lib:C_Disc_D3.0mm_W1.6mm_P2.50mm", "C_Disc_D3.0mm_W1.6mm_P2.50mm", 2, "tronic", "Capacitor_THT");
    const search = (text: string, item: AssignFootprint) => matchesPart(item, c1, { ...DEFAULT_FILTER, text }, null, ["Kondensatoren", "Capacitors"]);
    expect(search("0805", capacitor)).toBe(true);
    expect(search("0805", tht)).toBe(false);
    expect(search("tht", tht)).toBe(true);
    expect(search("smd 0805", capacitor)).toBe(true);
    expect(search("kondensator", tht)).toBe(true);
  });
});

describe("the list", () => {
  it("is sorted by number as people read it, own footprints first", () => {
    const list = [
      footprint("lib:C_1206", "C_1206_3216Metric", 2, "tronic", "Capacitor_SMD"),
      footprint("lib:C_0201", "C_0201_0603Metric", 2, "tronic", "Capacitor_SMD"),
      footprint("lib:C_Disc_D10", "C_Disc_D10.0mm", 2, "tronic", "Capacitor_THT"),
      footprint("lib:C_Disc_D3", "C_Disc_D3.0mm", 2, "tronic", "Capacitor_THT"),
      footprint("own:cp10", "cp10", 2, "own:x", ""),
    ];
    expect(sortFootprints(list).map((item) => item.name)).toEqual(["cp10", "C_0201_0603Metric", "C_1206_3216Metric", "C_Disc_D3.0mm", "C_Disc_D10.0mm"]);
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

  it("replaces the built-in footprints of an older project by the same package of the TronicCAD library", () => {
    const lib = (name: string, category: string, pads: number) => ({ ...footprint(`lib:${name}`, name, pads, "base", category) });
    const footprints = [
      lib("C_0805_2012Metric", "Capacitor_SMD", 2),
      lib("C_0805_2012Metric_Pad1.18x1.45mm_HandSolder", "Capacitor_SMD", 2),
      lib("R_0805_2012Metric", "Resistor_SMD", 2),
      lib("R_1206_3216Metric", "Resistor_SMD", 2),
      lib("D_0805_2012Metric", "Diode_SMD", 2),
      lib("SOT-23", "Package_TO_SOT_SMD", 3),
      lib("SOIC-8_3.9x4.9mm_P1.27mm", "Package_SO", 8),
      lib("TO-220-3_Vertical", "Package_TO_SOT_THT", 3),
      lib("PinHeader_1x03_P2.54mm_Vertical", "Connector_PinHeader_2.54mm", 3),
    ];
    const parts = [
      part("C1", 1, { footprint: "chip:0805", symbolFootprint: "chip:0805" }),
      part("R1", 2, { symbolFootprint: "chip:1206" }),
      part("Q1", 3, { pins: 3, footprint: "sot:23" }),
      part("U1", 4, { pins: 8, symbolFootprint: "soic:8" }),
      part("U2", 5, { pins: 3, footprint: "to:220_vertical" }),
      part("RV1", 6, { pins: 3, symbolFootprint: "header:1x03" }),
      // Anode on pin 1, the library's diodes have the cathode there: kept.
      part("D1", 7, { symbol: "device:diode", footprint: "chip:0805" }),
      // A footprint kept in the project and one of the library stay as they are.
      part("R2", 8, { footprint: "lfs:r2512", symbolFootprint: "chip:0805" }),
      part("R3", 9, { footprint: "lib:R_0805_2012Metric" }),
      // No equivalent in the library: the symbol's built-in one, as before.
      part("C2", 10, { symbolFootprint: "chip:0201" }),
      // A symbol's footprint that no library has is not assigned.
      part("D9", 12, { symbolFootprint: "smd:sma" }),
      part("R8", 13, { symbolFootprint: "lib:R_1206_3216Metric" }),
    ];
    const result = autoAssign(parts, new Map(), footprints);
    expect(Object.fromEntries([...result].map(([key, id]) => [parts.find((p) => partKey(p) === key)!.reference, id]))).toEqual({
      C1: "lib:C_0805_2012Metric",
      R1: "lib:R_1206_3216Metric",
      Q1: "lib:SOT-23",
      U1: "lib:SOIC-8_3.9x4.9mm_P1.27mm",
      U2: "lib:TO-220-3_Vertical",
      RV1: "lib:PinHeader_1x03_P2.54mm_Vertical",
      C2: "chip:0201",
      R8: "lib:R_1206_3216Metric",
    });
    expect(isBuiltinFootprint("chip:0805") && isBuiltinFootprint("header:1x03")).toBe(true);
    expect(isBuiltinFootprint("lib:R_0805_2012Metric") || isBuiltinFootprint("lfs:r2512") || isBuiltinFootprint("kicad:Resistor_SMD:R_0805")).toBe(false);
    // The pins must fit: a three-pin part gets no two-pad chip.
    expect(libraryEquivalent("chip:0805", part("R9", 11, { pins: 3 }), footprints)).toBeNull();
  });

  it("shows only surface-mounted or only through-hole footprints when asked", () => {
    const smd = footprint("a", "R_0805", 2);
    const tht = { ...footprint("b", "R_Axial", 2), mount: "tht" as const };
    const r = part("R1", 1);
    expect([smd, tht].filter((f) => matchesPart(f, r, DEFAULT_FILTER, null)).map((f) => f.id)).toEqual(["a", "b"]);
    expect([smd, tht].filter((f) => matchesPart(f, r, { ...DEFAULT_FILTER, mount: "smd" }, null)).map((f) => f.id)).toEqual(["a"]);
    expect([smd, tht].filter((f) => matchesPart(f, r, { ...DEFAULT_FILTER, mount: "tht" }, null)).map((f) => f.id)).toEqual(["b"]);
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
