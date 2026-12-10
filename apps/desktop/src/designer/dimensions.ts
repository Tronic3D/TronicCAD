// The dimension table of a package in the check list: which symbols a
// family needs, which table of the datasheet belongs to which drawing, and
// the values as millimetres in the form. Pure functions; the footprint and
// body are computed by the backend (package_preview).
import type { Density, DimensionRow, DimensionTable, PackageFamily } from "../api/backend";
import type { Pinout } from "./pinouts";

const NM = 1_000_000;

/** The table of one entry: where it came from and the rows as they stand now. */
export interface CandidateDimensions {
  /** The page and title of the table, or null when typed in by hand. */
  source: { page: number; title: string; inches: boolean; unitAssumed: boolean } | null;
  rows: DimensionRow[];
  density: Density;
}

/** The symbols a family needs, in the order a table prints them. */
export const SYMBOLS: Record<PackageFamily, string[]> = {
  gull_wing_dual: ["A", "A1", "b", "c", "D", "E", "E1", "e", "L"],
  gull_wing_quad: ["A", "A1", "b", "c", "D", "E", "E1", "e", "L"],
  sot: ["A", "A1", "b", "c", "D", "E", "E1", "e", "L"],
  dip: ["A", "A1", "b", "c", "D", "E1", "e", "eA", "L"],
  no_lead_dual: ["A", "A1", "b", "D", "D2", "E", "E2", "e", "L"],
  no_lead_quad: ["A", "A1", "b", "D", "D2", "E", "E2", "e", "L"],
  bga: ["A", "A1", "b", "D", "E", "e"],
};

/** Symbols a table may leave out: the backend then takes typical values. */
export const OPTIONAL = new Set(["A1", "c", "D2", "E2"]);

/** Package families as datasheets name them, grouped by what is the same footprint kind. */
const GROUPS: [string, string[]][] = [
  ["dip", ["PDIP", "CDIP", "DIP"]],
  ["qfn", ["VQFN", "WQFN", "QFN"]],
  ["dfn", ["WSON", "SON", "DFN"]],
  ["qfp", ["LQFP", "TQFP", "QFP"]],
  ["so", ["HTSSOP", "TSSOP", "VSSOP", "MSOP", "SSOP", "SOIC", "SOP"]],
  ["bga", ["BGA"]],
];

function groupOf(text: string): string | null {
  const upper = text.toUpperCase();
  for (const [group, names] of GROUPS) {
    if (names.some((name) => new RegExp(`(^|[^A-Z])${name}([^A-Z]|$)`).test(upper))) return group;
  }
  return null;
}

/** The family of a drawn package. */
export function familyOf(pinout: Pinout): PackageFamily {
  if (pinout.arrangement === "quad_exposed") return "no_lead_quad";
  if (pinout.arrangement === "quad") return "gull_wing_quad";
  return groupOf(pinout.title) === "dip" ? "dip" : "gull_wing_dual";
}

const GROUPS_OF: Record<PackageFamily, string[]> = {
  gull_wing_dual: ["so"],
  gull_wing_quad: ["qfp"],
  sot: [],
  dip: ["dip"],
  no_lead_dual: ["dfn"],
  no_lead_quad: ["qfn", "dfn"],
  bga: ["bga"],
};

/** The lead count a table title names, as in "8-Lead SOIC" or "16-Pin QFN". */
function countOf(title: string): number | null {
  // Some PDFs write the number apart, as "3 2-Lead".
  const found = /(\d+(?: \d+)?)\s*-?\s*(lead|pin|ld|ball)/i.exec(title) ?? /^\s*(\d+)\b/.exec(title);
  return found ? Number(found[1]!.replace(" ", "")) : null;
}

/**
 * The table of a drawn package: one of the same family group whose lead
 * count, if it names one, is the drawing's. With no family in the drawing's
 * title the table must be the only one that fits.
 */
export function matchTable(pinout: Pinout, tables: DimensionTable[]): DimensionTable | null {
  const family = familyOf(pinout);
  const named = groupOf(pinout.title);
  const pins = pinout.pins.length;
  const fits = tables.filter((table) => {
    const group = groupOf(`${table.family ?? ""} ${table.title}`);
    if (group === null || !GROUPS_OF[family].includes(group)) return false;
    if (named !== null && group !== named) return false;
    const count = countOf(table.title);
    return count === null || count === pins;
  });
  if (named !== null) return fits[0] ?? null;
  return fits.length === 1 ? fits[0]! : null;
}

/** The rows of an entry: every symbol the family needs, filled from the table where it has them. */
export function dimensionsFor(pinout: Pinout, table: DimensionTable | null): CandidateDimensions {
  const rows = SYMBOLS[familyOf(pinout)].map(
    (symbol) => table?.rows.find((row) => row.symbol === symbol) ?? { symbol, min: null, nom: null, max: null },
  );
  return {
    source: table ? { page: table.page, title: table.title, inches: table.inches, unitAssumed: table.unitAssumed } : null,
    rows,
    density: "nominal",
  };
}

/** A value for the form: millimetres with up to three decimals. */
export function toMm(value: number | null): string {
  if (value === null) return "";
  return String(Math.round(value / 1000) / 1000);
}

/** A typed value: millimetres with point or comma; empty is no value, anything else is wrong. */
export function parseMm(text: string): number | null | "invalid" {
  const trimmed = text.trim().replace(",", ".");
  if (trimmed === "") return null;
  if (!/^\d*\.?\d+$|^\d+\.$/.test(trimmed)) return "invalid";
  const value = Number(trimmed);
  if (!Number.isFinite(value) || value >= 1000) return "invalid";
  return Math.round(value * NM);
}

/** Symbols whose values are in the wrong order, as min above max. */
export function disorderedRows(rows: DimensionRow[]): string[] {
  return rows
    .filter((row) => {
      const values = [row.min, row.nom, row.max].filter((value): value is number => value !== null);
      return values.some((value, i) => i > 0 && value < values[i - 1]!);
    })
    .map((row) => row.symbol);
}

/** Whether the rows have a value for every symbol the backend cannot do without. */
export function complete(dimensions: CandidateDimensions): boolean {
  return dimensions.rows.every((row) => OPTIONAL.has(row.symbol) || row.min !== null || row.nom !== null || row.max !== null);
}
