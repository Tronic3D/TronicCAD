// The footprint assignment's rules, as pure functions: filters, the next part
// without a footprint and the automatic assignment.
import type { AssignFootprint, AssignPart, Assignment } from "./types";

/** What the right column shows; every filter can be switched on and off. */
export interface FootprintFilter {
  /** The symbol's footprint filters with `*` and `?`. */
  symbolFilters: boolean;
  /** As many pads as the symbol has pins. */
  pinCount: boolean;
  /** Only the library chosen on the left. */
  library: boolean;
  text: string;
}

export const DEFAULT_FILTER: FootprintFilter = { symbolFilters: true, pinCount: true, library: false, text: "" };

/**
 * KiCad's footprint filter: `*` any run of characters, `?` one character or
 * none, case ignored. The same rule as the backend (`filter_matches`).
 */
export function filterMatches(filter: string, name: string): boolean {
  const f = [...filter.toLowerCase()];
  const n = [...name.toLowerCase()];
  // reach[j]: the first i characters of the filter can match the first j of the name.
  let reach = Array.from({ length: n.length + 1 }, (_, j) => j === 0);
  for (const c of f) {
    const next = Array.from({ length: n.length + 1 }, () => false);
    for (let j = 0; j <= n.length; j++) {
      if (!reach[j]) continue;
      if (c === "*") {
        for (let k = j; k <= n.length; k++) next[k] = true;
        break;
      }
      if (c === "?") {
        next[j] = true;
        if (j < n.length) next[j + 1] = true;
      } else if (j < n.length && n[j] === c) next[j + 1] = true;
    }
    reach = next;
  }
  return reach[n.length] ?? false;
}

/** The name a filter is matched against: a KiCad footprint without its library. */
const bareName = (footprint: AssignFootprint) => footprint.name;

export function matchesPart(footprint: AssignFootprint, part: AssignPart | null, filter: FootprintFilter, library: string | null): boolean {
  if (filter.library && library && footprint.library !== library) return false;
  if (part && filter.symbolFilters && part.filters.length > 0 && !part.filters.some((pattern) => filterMatches(pattern, bareName(footprint)))) return false;
  if (part && filter.pinCount && footprint.pads !== part.pins) return false;
  const text = filter.text.trim().toLowerCase();
  if (text && !text.split(/\s+/).every((word) => footprint.name.toLowerCase().includes(word) || footprint.id.toLowerCase().includes(word))) return false;
  return true;
}

export const partKey = (part: { sheet: number; id: number }) => `${part.sheet}:${part.id}`;

/** The footprint a part has with the changes not yet applied; null for none of its own. */
export function chosenFootprint(part: AssignPart, pending: Map<string, string | null>): string | null {
  const key = partKey(part);
  return pending.has(key) ? (pending.get(key) ?? null) : part.footprint;
}

/** The footprint the part ends up with: its own, else the symbol's. */
export const effectiveFootprint = (part: AssignPart, pending: Map<string, string | null>) => chosenFootprint(part, pending) ?? part.symbolFootprint;

/** The next part after `from` (going round) that has no footprint at all. */
export function nextWithout(parts: AssignPart[], pending: Map<string, string | null>, from: number): number | null {
  for (let step = 1; step <= parts.length; step++) {
    const index = (from + step) % parts.length;
    const part = parts[index];
    if (part && !effectiveFootprint(part, pending)) return index;
  }
  return null;
}

/**
 * Footprints for the parts that have none of their own: the symbol's, else the
 * only footprint that fits its filters and pin count. Assignments that exist
 * stay.
 */
export function autoAssign(parts: AssignPart[], pending: Map<string, string | null>, footprints: AssignFootprint[]): Map<string, string | null> {
  const next = new Map(pending);
  for (const part of parts) {
    if (chosenFootprint(part, pending)) continue;
    if (part.symbolFootprint) {
      next.set(partKey(part), part.symbolFootprint);
      continue;
    }
    if (part.filters.length === 0) continue;
    const fitting = footprints.filter((footprint) => matchesPart(footprint, part, { ...DEFAULT_FILTER, symbolFilters: true, pinCount: true }, null));
    if (fitting.length === 1 && fitting[0]) next.set(partKey(part), fitting[0].id);
  }
  return next;
}

/** The changes as the backend takes them; only those that differ from the schematic. */
export function assignments(parts: AssignPart[], pending: Map<string, string | null>): Assignment[] {
  return parts.filter((part) => pending.has(partKey(part)) && (pending.get(partKey(part)) ?? null) !== part.footprint).map((part) => ({ sheet: part.sheet, id: part.id, footprint: pending.get(partKey(part)) ?? null }));
}
