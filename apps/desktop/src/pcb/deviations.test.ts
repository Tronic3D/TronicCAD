import { describe, expect, it } from "vitest";
import i18n from "../i18n";
import { describeDeviation } from "./deviations";

describe("differences between board and schematic", () => {
  it("name the part and say why", async () => {
    await i18n.changeLanguage("de-DE");
    const t = i18n.t.bind(i18n);
    expect(describeDeviation(t, { kind: "missing_footprint", reference: "SW1", footprint: null })).toBe(
      "SW1: kein Footprint zugeordnet. Im Schaltplan unter Eigenschaften einen wählen.",
    );
    expect(describeDeviation(t, { kind: "missing_footprint", reference: "R1", footprint: "kicad:Resistor_SMD:R_0805" })).toBe(
      "R1: noch nicht auf der Platine (Resistor_SMD:R_0805).",
    );
    expect(describeDeviation(t, { kind: "pin_net_differs", reference: "U1", pin: "3", expected: "VCC", actual: null })).toBe(
      "U1 Pin 3: nicht mit VCC verbunden.",
    );
  });
});
