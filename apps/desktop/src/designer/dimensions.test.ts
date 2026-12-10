import { describe, expect, it } from "vitest";
import type { ColoredMesh, DimensionTable } from "../api/backend";
import { complete, dimensionsFor, disorderedRows, familyOf, matchTable, parseMm, toMm } from "./dimensions";
import { projectMeshes } from "./packageView";
import { Pinout } from "./pinouts";
import { reviewCandidates } from "./review";

const pins = (count: number) => Array.from({ length: count }, (_, i) => ({ number: String(i + 1), name: `P${i + 1}`, functions: [] }));
const drawing = (title: string, arrangement: Pinout["arrangement"], count: number): Pinout => ({ page: 1, title, arrangement, pins: pins(count) });
const table = (title: string, family: string | null, rows = [{ symbol: "D", min: 1, nom: 2, max: 3 }]): DimensionTable => ({
  page: 2,
  title,
  family,
  inches: false,
  unitAssumed: false,
  rows,
});

describe("the family of a drawn package", () => {
  it("follows the arrangement and the name", () => {
    expect(familyOf(drawing("8 PDIP", "dual", 8))).toBe("dip");
    expect(familyOf(drawing("8 SOIC", "dual", 8))).toBe("gull_wing_dual");
    expect(familyOf(drawing("32 TQFP", "quad", 32))).toBe("gull_wing_quad");
    expect(familyOf(drawing("16 QFN", "quad_exposed", 16))).toBe("no_lead_quad");
  });
});

describe("the table of a drawing", () => {
  const tables = [table("8-Lead PDIP (300 mil)", "PDIP"), table("16-Lead QFN 3x3 mm", "QFN"), table("14-Lead SOIC", "SOIC")];

  it("is the one of the same family and lead count", () => {
    expect(matchTable(drawing("8 PDIP", "dual", 8), tables)?.title).toBe("8-Lead PDIP (300 mil)");
    expect(matchTable(drawing("16 QFN", "quad_exposed", 16), tables)?.family).toBe("QFN");
    // A SOIC with 8 leads does not take the table of the 14-lead one.
    expect(matchTable(drawing("8 SOIC", "dual", 8), tables)).toBeNull();
    // A count the PDF wrote apart, as Microchip's "3 2-Lead … [VQFN]".
    const split = [table("3 2-Lead Thin Plastic Quad Flat, No Lead Package (S4B) - 5x5 mm Body [VQFN]", "VQFN")];
    expect(matchTable(drawing("32 VQFN", "quad_exposed", 32), split)).not.toBeNull();
  });

  it("without a family in the drawing's title only when exactly one fits", () => {
    expect(matchTable(drawing("16 Top View", "quad_exposed", 16), tables)?.family).toBe("QFN");
    const two = [...tables, table("16-Pin VQFN", "VQFN")];
    expect(matchTable(drawing("16 Top View", "quad_exposed", 16), two)).toBeNull();
  });

  it("goes into the check list with the entry", () => {
    const list = reviewCandidates({ name: "TST", pinouts: [drawing("8 PDIP", "dual", 8), drawing("8 SOIC", "dual", 8)], tables }, "TST");
    expect(list[0]!.dimensions?.source).toEqual({ page: 2, title: "8-Lead PDIP (300 mil)", inches: false, unitAssumed: false });
    expect(list[0]!.dimensions?.rows.map((row) => row.symbol)).toEqual(["A", "A1", "b", "c", "D", "E1", "e", "eA", "L"]);
    expect(list[0]!.dimensions?.rows.find((row) => row.symbol === "D")).toEqual({ symbol: "D", min: 1, nom: 2, max: 3 });
    expect(list[1]!.dimensions).toBeNull();
  });
});

describe("dimensions in the form", () => {
  it("are millimetres with point or comma", () => {
    expect(parseMm("1.27")).toBe(1_270_000);
    expect(parseMm("0,5")).toBe(500_000);
    expect(parseMm(".25")).toBe(250_000);
    expect(parseMm("")).toBeNull();
    expect(parseMm("1.2.3")).toBe("invalid");
    expect(parseMm("-1")).toBe("invalid");
    expect(parseMm("abc")).toBe("invalid");
    expect(toMm(1_270_000)).toBe("1.27");
    expect(toMm(null)).toBe("");
  });

  it("are complete only with every needed symbol, and named when out of order", () => {
    const empty = dimensionsFor(drawing("8 SOIC", "dual", 8), null);
    expect(empty.source).toBeNull();
    expect(complete(empty)).toBe(false);
    const filled = { ...empty, rows: empty.rows.map((row) => (row.symbol === "A1" || row.symbol === "c" ? row : { ...row, nom: 1 })) };
    expect(complete(filled)).toBe(true);
    expect(disorderedRows([{ symbol: "D", min: 5, nom: 4.9, max: 4.8 }, { symbol: "E", min: 1, nom: null, max: 2 }])).toEqual(["D"]);
  });
});

describe("the 3D picture of a package", () => {
  // A cube from 0 to 1, faces pointing outwards.
  const cube = (): ColoredMesh => {
    const positions: number[] = [];
    const quad = (a: number[], b: number[], c: number[], d: number[]) => positions.push(...a, ...b, ...c, ...a, ...c, ...d);
    quad([0, 0, 1], [1, 0, 1], [1, 1, 1], [0, 1, 1]);
    quad([0, 1, 0], [1, 1, 0], [1, 0, 0], [0, 0, 0]);
    quad([0, 0, 0], [1, 0, 0], [1, 0, 1], [0, 0, 1]);
    quad([1, 1, 0], [0, 1, 0], [0, 1, 1], [1, 1, 1]);
    quad([1, 0, 0], [1, 1, 0], [1, 1, 1], [1, 0, 1]);
    quad([0, 1, 0], [0, 0, 0], [0, 0, 1], [0, 1, 1]);
    return { color: [200, 100, 50], mesh: { positions, normals: [] } };
  };

  it("shows the three faces turned to the viewer, far ones first, inside the picture", () => {
    const faces = projectMeshes([cube()], -0.6, 0.95, 150, 110);
    // Top, front and one side: two triangles each.
    expect(faces).toHaveLength(6);
    for (let i = 1; i < faces.length; i++) expect(faces[i]!.depth).toBeGreaterThanOrEqual(faces[i - 1]!.depth);
    for (const face of faces) {
      for (const [x, y] of face.points) {
        expect(x).toBeGreaterThanOrEqual(7.9);
        expect(x).toBeLessThanOrEqual(142.1);
        expect(y).toBeGreaterThanOrEqual(7.9);
        expect(y).toBeLessThanOrEqual(102.1);
      }
    }
    // Seen from straight above only the top is left.
    expect(projectMeshes([cube()], 0, 0, 150, 110)).toHaveLength(2);
    expect(projectMeshes([], 0, 0, 150, 110)).toEqual([]);
  });
});
