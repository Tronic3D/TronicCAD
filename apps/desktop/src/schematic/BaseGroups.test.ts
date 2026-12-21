import { describe, expect, it } from "vitest";
import { byLibrary, listedGroups, OTHER } from "./BaseGroups";

describe("the groups of the TronicCAD library", () => {
  it("lists named designators by letter, the others together and power symbols last", () => {
    const groups = listedGroups([
      { designator: "#PWR", count: 100 },
      { designator: "U", count: 16000 },
      { designator: "TR", count: 81 },
      { designator: "C", count: 40 },
      { designator: "NT", count: 3 },
    ]);
    expect(groups.map((group) => group.prefix)).toEqual(["C", "U", OTHER, "#PWR"]);
    expect(groups[2]).toEqual({ prefix: OTHER, designators: ["TR", "NT"], count: 84 });
  });

  it("divides a large group by the library each part came from", () => {
    const part = (name: string, library: string) => ({ id: `lib:${name}`, name, library, description: "" });
    expect(byLibrary([part("TL071", "Amplifier_Operational"), part("7805", "Regulator_Linear"), part("LM358", "Amplifier_Operational")])).toEqual([
      ["Amplifier_Operational", [part("TL071", "Amplifier_Operational"), part("LM358", "Amplifier_Operational")]],
      ["Regulator_Linear", [part("7805", "Regulator_Linear")]],
    ]);
  });
});
