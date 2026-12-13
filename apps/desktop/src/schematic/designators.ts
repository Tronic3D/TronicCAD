// The library is ordered by reference designator, as in common part
// overviews: "C – Capacitors", "R – Resistors", … The list follows the
// designators of IEEE 315 / IEC 81346 as collected in the Wikipedia article
// "Reference designator", plus the ones TronicCAD's own parts use.
import { SymbolDef } from "./types";

/** Designators with a translated name, sorted. */
export const DESIGNATORS = [
  "A", "AE", "AT", "BR", "BT", "BZ", "C", "CN", "D", "DL", "DS", "F", "FB", "FD", "FL", "G", "GN", "H", "HY", "I",
  "J", "JP", "K", "L", "LS", "M", "MK", "MP", "P", "PS", "Q", "R", "RN", "RT", "RV", "S", "SW", "T", "TC", "TH",
  "TP", "TUN", "U", "V", "VR", "X", "XTAL", "Y", "Z",
] as const;

/** Power symbols carry this prefix; they come last, without a letter. */
export const POWER_PREFIX = "#PWR";

/** The translation key below `library.designators` for a prefix. */
export function designatorKey(prefix: string): string {
  if (prefix === POWER_PREFIX) return "power";
  return (DESIGNATORS as readonly string[]).includes(prefix) ? prefix : "other";
}

/**
 * Parts grouped by their reference prefix: groups sorted by letter, power
 * symbols last, the parts of a group sorted by `name`.
 */
export function designatorGroups(symbols: SymbolDef[], name: (symbol: SymbolDef) => string): { prefix: string; symbols: SymbolDef[] }[] {
  const groups = new Map<string, SymbolDef[]>();
  for (const symbol of symbols) {
    const prefix = symbol.reference_prefix.trim() || "?";
    groups.set(prefix, [...(groups.get(prefix) ?? []), symbol]);
  }
  const rank = (prefix: string) => (prefix === POWER_PREFIX ? 1 : 0);
  return [...groups.entries()]
    .sort(([a], [b]) => rank(a) - rank(b) || a.localeCompare(b, "en"))
    .map(([prefix, list]) => ({ prefix, symbols: [...list].sort((a, b) => name(a).localeCompare(name(b))) }));
}

/** The shortest search term that may open a whole group by its name. */
export const GROUP_TERM_MIN = 3;

/**
 * Whether a search term names the group of `prefix`: its letter exactly, or
 * part of the group's name in any of the given languages (German and English
 * whatever the interface shows), from three characters on.
 */
export function termNamesGroup(term: string, prefix: string, groupNames: string[]): boolean {
  const wanted = term.trim().toLowerCase();
  if (!wanted) return false;
  if (prefix.toLowerCase() === wanted) return true;
  if (wanted.length < GROUP_TERM_MIN) return false;
  return groupNames.some((name) => name.toLowerCase().includes(wanted));
}
