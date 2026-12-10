import { describe, expect, it } from "vitest";
import { GRID } from "../schematic/geometry";
import { kindOf, Pinout, pinoutSymbol, presetFor } from "./pinouts";
import { symbolProblem } from "./symbol";

const pins = (names: string[]) => names.map((name, i) => ({ number: String(i + 1), name, functions: [] }));

const pdip: Pinout = { page: 12, title: "28 PDIP", arrangement: "dual", pins: pins(Array.from({ length: 28 }, (_, i) => (i === 6 ? "VCC" : i === 7 ? "GND" : `P${i}`))) };
const tqfp: Pinout = { page: 12, title: "32 TQFP", arrangement: "quad", pins: pins(Array.from({ length: 32 }, (_, i) => `Q${i}`)) };
const qfn: Pinout = { page: 12, title: "28 QFN", arrangement: "quad_exposed", pins: pins(Array.from({ length: 28 }, (_, i) => `N${i}`)) };

describe("parts from pinout drawings", () => {
  it("guesses supply pins and leaves the rest to the user", () => {
    expect(kindOf("VCC")).toBe("power_in");
    expect(kindOf("AVCC")).toBe("power_in");
    expect(kindOf("GND")).toBe("power_in");
    expect(kindOf("NC")).toBe("not_connected");
    expect(kindOf("PD3")).toBe("bidirectional");
  });

  it("draws a dual package down the left and up the right, on the grid", () => {
    const symbol = pinoutSymbol(pdip);
    expect(symbolProblem(symbol)).toBeNull();
    const first = symbol.pins[0];
    const last = symbol.pins[27];
    expect(first?.direction).toBe("right");
    expect(last?.direction).toBe("left");
    // Pin 28 sits opposite pin 1, as in the drawing.
    expect(last?.at.y).toBe(first?.at.y);
    expect(symbol.pins[6]?.kind).toBe("power_in");
  });

  it("draws a four-sided package with its pins on four sides in order", () => {
    const symbol = pinoutSymbol(tqfp);
    expect(symbolProblem(symbol)).toBeNull();
    expect(symbol.pins.slice(0, 8).every((pin) => pin.direction === "right")).toBe(true);
    expect(symbol.pins.slice(8, 16).every((pin) => pin.direction === "up")).toBe(true);
    expect(symbol.pins.slice(16, 24).every((pin) => pin.direction === "left")).toBe(true);
    expect(symbol.pins.slice(24).every((pin) => pin.direction === "down")).toBe(true);
    // Pin 1 at the top of the left side, pin 9 at the left of the bottom.
    expect(symbol.pins[0]?.at.y).toBeLessThan(symbol.pins[7]?.at.y ?? 0);
    expect(symbol.pins[8]?.at.x).toBeLessThan(symbol.pins[15]?.at.x ?? 0);
    expect(Math.abs(symbol.pins[0]?.at.x ?? 0) % GRID).toBe(0);
  });

  it("finds the footprint preset of the same family and pin count", () => {
    expect(presetFor(pdip)?.name).toBe("DIP-28");
    expect(presetFor(tqfp)?.name).toBe("TQFP-32 (7 × 7 mm)");
    expect(presetFor(qfn)?.name).toBe("VQFN-28 (4 × 4 mm, 0,45 mm)");
    expect(presetFor({ ...tqfp, pins: tqfp.pins.slice(0, 20) })).toBeNull();
  });
});
