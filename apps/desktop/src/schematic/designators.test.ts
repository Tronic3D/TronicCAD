import { describe, expect, it } from "vitest";
import { designatorGroups, designatorKey } from "./designators";
import { SymbolDef } from "./types";

const part = (id: string, prefix: string) => ({ id, name: id, reference_prefix: prefix }) as SymbolDef;

describe("reference designator groups", () => {
  it("sorts the groups by letter with power symbols last", () => {
    const groups = designatorGroups([part("vcc", "#PWR"), part("r", "R"), part("u", "U"), part("c", "C"), part("sw", "SW")], (s) => s.name);
    expect(groups.map((group) => group.prefix)).toEqual(["C", "R", "SW", "U", "#PWR"]);
  });

  it("sorts the parts of a group by their shown name", () => {
    const [group] = designatorGroups([part("b", "R"), part("a", "R")], (s) => s.name);
    expect(group?.symbols.map((s) => s.id)).toEqual(["a", "b"]);
  });

  it("names unknown prefixes as other parts", () => {
    expect(designatorKey("C")).toBe("C");
    expect(designatorKey("#PWR")).toBe("power");
    expect(designatorKey("QQ")).toBe("other");
  });
});
