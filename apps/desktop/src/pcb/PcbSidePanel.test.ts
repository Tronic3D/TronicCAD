import { describe, expect, it } from "vitest";
import { parseSignedMm, partEditOf } from "./PcbSidePanel";

describe("changing a part from the board editor", () => {
  it("passes the edits of the schematic properties on by reference", () => {
    expect(partEditOf({ type: "set_component", sheet: 1, id: 7, reference: "R2", value: "10k" })).toEqual({ type: "component", reference: "R2", value: "10k" });
    expect(partEditOf({ type: "set_footprint", sheet: 1, id: 7, footprint: "chip:0603" })).toEqual({ type: "footprint", footprint: "chip:0603" });
    expect(partEditOf({ type: "set_datasheet", sheet: 1, id: 7, datasheet: null })).toEqual({ type: "datasheet", datasheet: null });
    expect(partEditOf({ type: "move_text", sheet: 1, id: 7, field: "value", offset: null })).toEqual({ type: "reset_text", field: "value" });
  });

  it("passes nothing else on", () => {
    expect(partEditOf({ type: "move_text", sheet: 1, id: 7, field: "value", offset: { x: 1, y: 1 } })).toBeNull();
    expect(partEditOf({ type: "delete", sheet: 1, ids: [7] } as never)).toBeNull();
  });

  it("reads positions with sign, comma or dot", () => {
    expect(parseSignedMm("-12,5")).toBe(-12_500_000);
    expect(parseSignedMm("3.25")).toBe(3_250_000);
    expect(parseSignedMm("")).toBeNull();
    expect(parseSignedMm("abc")).toBeNull();
    expect(parseSignedMm("20000")).toBeNull();
  });
});
