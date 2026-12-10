// The check list of parts read from a datasheet: nothing goes into a library
// before the user has looked at it. Packages that would give the same part
// (same footprint, same pins) are one entry. Pure functions.
import type { FootprintPreview } from "../api/backend";
import { CandidateDimensions, dimensionsFor, matchTable } from "./dimensions";
import { PadDef } from "./model";
import { Arrangement, Pinout, PinoutResult, presetFor } from "./pinouts";

const MM = 1_000_000;

export type ReviewStatus = "open" | "checked";

/** One part to check: a package, or several that give the same part. */
export interface Candidate {
  key: string;
  name: string;
  /** The package names as the datasheet prints them, e.g. "32 TQFP". */
  titles: string[];
  pages: number[];
  pinout: Pinout;
  /** The package preset for the footprint, or null when none fits. */
  preset: string | null;
  status: ReviewStatus;
  /** The dimension table of the package, if one was found or typed in. */
  dimensions?: CandidateDimensions | null;
}

const samePins = (a: Pinout, b: Pinout) =>
  a.pins.length === b.pins.length && a.pins.every((pin, i) => pin.number === b.pins[i]?.number && pin.name === b.pins[i]?.name);

/** The dimensions of a drawing from the datasheet's tables, or null without a matching table. */
function tableFor(result: PinoutResult, pinout: Pinout): CandidateDimensions | null {
  const table = matchTable(pinout, result.tables ?? []);
  return table ? dimensionsFor(pinout, table) : null;
}

/**
 * The entries of the check list. Drawings with the same footprint preset and
 * the same pins, in the same order, become one entry with all their names; an
 * entry is named after the part and its first package.
 */
export function reviewCandidates(result: PinoutResult, partName: string): Candidate[] {
  const list: Candidate[] = [];
  for (const pinout of result.pinouts) {
    const preset = presetFor(pinout)?.name ?? null;
    const same = list.find((entry) => entry.preset !== null && entry.preset === preset && samePins(entry.pinout, pinout));
    if (same) {
      if (!same.titles.includes(pinout.title)) same.titles.push(pinout.title);
      if (!same.pages.includes(pinout.page)) same.pages.push(pinout.page);
      continue;
    }
    list.push({
      key: `${pinout.page}-${pinout.title}-${list.length}`,
      name: `${partName} ${pinout.title}`.trim(),
      titles: [pinout.title],
      pages: [pinout.page],
      pinout,
      preset,
      status: "open",
      dimensions: tableFor(result, pinout),
    });
  }
  return list;
}

/**
 * A body that fits the pads, for the picture and the 3D view until the real
 * sizes are known: between the rows of a two-row package, inside the pads of
 * a four-sided one, over all pads of a package with pads underneath.
 * Heights are typical: DIP 3.3 mm, SOIC 1.5 mm, QFP 1.2 mm, QFN 0.9 mm.
 */
export function bodyFor(pads: PadDef[], arrangement: Arrangement): { width: number; length: number; height: number } {
  if (pads.length === 0) return { width: 4 * MM, length: 4 * MM, height: MM };
  const through = pads.some((pad) => pad.drill);
  const outerX = Math.max(...pads.map((pad) => Math.abs(pad.at.x) + pad.size.x / 2));
  const outerY = Math.max(...pads.map((pad) => Math.abs(pad.at.y) + pad.size.y / 2));
  const round = (value: number) => Math.max(Math.round(value / 10_000) * 10_000, MM / 2);
  if (arrangement === "quad_exposed") return { width: round(2 * outerX), length: round(2 * outerY), height: 0.9 * MM };
  // Inner edges of the pads that sit at the left and right, and at top and bottom.
  const sideX = pads.filter((pad) => Math.abs(pad.at.x) >= Math.abs(pad.at.y));
  const sideY = pads.filter((pad) => Math.abs(pad.at.y) > Math.abs(pad.at.x));
  const innerX = sideX.length ? Math.min(...sideX.map((pad) => Math.abs(pad.at.x) - pad.size.x / 2)) : outerX;
  if (arrangement === "dual") {
    const width = through ? 2 * Math.min(...pads.map((pad) => Math.abs(pad.at.x))) - 1.27 * MM : 2 * innerX;
    return { width: round(width), length: round(2 * outerY + (through ? 0.5 * MM : -0.4 * MM)), height: through ? 3.3 * MM : 1.5 * MM };
  }
  const innerY = sideY.length ? Math.min(...sideY.map((pad) => Math.abs(pad.at.y) - pad.size.y / 2)) : outerY;
  return { width: round(2 * innerX), length: round(2 * innerY), height: 1.2 * MM };
}

/** A footprint for its picture: the pads, a courtyard around them and a pin-1 mark. */
export function footprintShape(name: string, pads: PadDef[]): FootprintPreview {
  const xs = pads.flatMap((pad) => [pad.at.x - pad.size.x / 2, pad.at.x + pad.size.x / 2]);
  const ys = pads.flatMap((pad) => [pad.at.y - pad.size.y / 2, pad.at.y + pad.size.y / 2]);
  const margin = 0.25 * MM;
  const minX = Math.min(...xs, 0) - margin;
  const maxX = Math.max(...xs, 0) + margin;
  const minY = Math.min(...ys, 0) - margin;
  const maxY = Math.max(...ys, 0) + margin;
  const first = pads.find((pad) => pad.number === "1" || pad.number === "A1");
  const mark = 0.4 * MM;
  const silk: [{ x: number; y: number }, { x: number; y: number }][] = first
    ? [[{ x: first.at.x - first.size.x / 2 - mark, y: first.at.y - mark }, { x: first.at.x - first.size.x / 2 - mark, y: first.at.y + mark }]]
    : [];
  return {
    name,
    pads: pads.map((pad) => ({ number: pad.number, at: pad.at, size: pad.size, shape: pad.shape, drill: pad.drill })),
    silk,
    courtyard: [
      { x: minX, y: minY },
      { x: maxX, y: maxY },
    ],
  };
}

/**
 * The list without the given entries: what was taken into the library, loaded
 * into the designer or removed is no longer to check. An empty list is null.
 */
export function withoutEntries(list: Candidate[] | null, keys: string[]): Candidate[] | null {
  const rest = (list ?? []).filter((entry) => !keys.includes(entry.key));
  return rest.length > 0 ? rest : null;
}

/** A stored list as it can be shown: entries marked as taken by an older version are gone. */
export function stillToCheck(stored: unknown): Candidate[] | null {
  if (!Array.isArray(stored)) return null;
  const rest = (stored as (Omit<Candidate, "status"> & { status: string })[]).filter((entry) => entry.status === "open" || entry.status === "checked");
  return rest.length > 0 ? (rest as Candidate[]) : null;
}

/** How many entries are checked and can be taken into the library. */
export const checkedCount = (list: Candidate[]) => list.filter((entry) => entry.status === "checked").length;
