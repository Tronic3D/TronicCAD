import { describe, expect, it } from "vitest";
import { referenceAnchor, referenceAt } from "./texts";
import { FootprintView } from "./types";

const MM = 1_000_000;
const part = (patch: Partial<FootprintView> = {}): FootprintView =>
  ({
    id: 3,
    reference: "U1",
    value: "NE555",
    footprint: "SOIC-8",
    at: { x: 10 * MM, y: 10 * MM },
    rotation: 0,
    bottom: false,
    locked: false,
    silk: [],
    courtyard: [
      { x: 7 * MM, y: 8 * MM },
      { x: 13 * MM, y: 12 * MM },
    ],
    bodies: [],
    ...patch,
  }) as FootprintView;

describe("reference on the board", () => {
  it("sits centred above the part until it is moved", () => {
    expect(referenceAnchor(part())).toEqual({ x: 10 * MM, y: 7.8 * MM });
    expect(referenceAnchor(part({ reference_at: { x: 0, y: 4 * MM } }))).toEqual({ x: 10 * MM, y: 14 * MM });
    expect(referenceAnchor(part(), { x: MM, y: 0 })).toEqual({ x: 11 * MM, y: 10 * MM });
  });

  it("is found under the pointer where it is drawn", () => {
    expect(referenceAt([part()], { x: 10 * MM, y: 7.4 * MM })).toMatchObject({ id: 3 });
    expect(referenceAt([part()], { x: 10 * MM, y: 10 * MM })).toBeNull();
    const moved = part({ reference_at: { x: 0, y: 4 * MM } });
    expect(referenceAt([moved], { x: 10 * MM, y: 13.6 * MM })).toMatchObject({ id: 3 });
    expect(referenceAt([moved], { x: 10 * MM, y: 7.4 * MM })).toBeNull();
  });
});
