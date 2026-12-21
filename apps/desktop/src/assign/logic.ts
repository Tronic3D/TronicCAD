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
  /**
   * Only the category of the part's reference designator (C1: capacitors),
   * when the symbol names no footprint filters of its own.
   */
  category: boolean;
  /** Only surface-mounted or only through-hole footprints; empty for both. */
  mount: "" | "smd" | "tht";
  text: string;
}

export const DEFAULT_FILTER: FootprintFilter = { symbolFilters: true, pinCount: true, library: false, category: true, mount: "", text: "" };

/**
 * The footprint libraries of the TronicCAD library (as KiCad names them, by
 * the start of their name) that belong to a reference designator. The letters
 * follow `schematic/designators.ts`.
 */
const CATEGORY_LIBRARIES: Record<string, string[]> = {
  BT: ["Battery"],
  BZ: ["Buzzer_Beeper"],
  C: ["Capacitor_"],
  D: ["Diode_", "LED_", "Package_TO_SOT_"],
  DS: ["Display", "LED_"],
  F: ["Fuse"],
  FB: ["Inductor_", "Ferrite_"],
  FD: ["Fiducial"],
  FL: ["Filter"],
  H: ["MountingHole", "Mounting_", "MountingEquipment"],
  J: ["Connector", "TerminalBlock"],
  JP: ["Jumper", "Connector_PinHeader_"],
  K: ["Relay_"],
  L: ["Inductor_"],
  LS: ["Buzzer_Beeper"],
  M: ["Motors"],
  MP: ["MountingHole", "Mounting_", "MountingEquipment"],
  P: ["Connector", "TerminalBlock"],
  PS: ["Converter_"],
  Q: ["Package_TO_SOT_", "Package_SO", "Package_DFN_QFN", "Package_DirectFET", "Transistor_Power"],
  R: ["Resistor_"],
  RN: ["Resistor_"],
  RT: ["Resistor_"],
  RV: ["Potentiometer_", "Varistor"],
  S: ["Button_Switch_", "Rotary_Encoder"],
  SW: ["Button_Switch_", "Rotary_Encoder"],
  T: ["Transformer_"],
  TP: ["TestPoint"],
  U: ["Package_", "Module", "RF_", "Converter_", "Sensor", "OptoDevice", "Audio_Module"],
  X: ["Connector", "TerminalBlock"],
  XTAL: ["Crystal", "Oscillator"],
  Y: ["Crystal", "Oscillator"],
};

/** The category of a reference such as "C1": its designator and footprint libraries; null for none. */
export function categoryOf(reference: string): { designator: string; libraries: string[] } | null {
  let letters = (reference.trim().match(/^[A-Za-z]+/)?.[0] ?? "").toUpperCase();
  if (letters === "IC") letters = "U";
  for (const designator of [letters, letters.slice(0, 1)]) {
    const libraries = designator ? CATEGORY_LIBRARIES[designator] : undefined;
    if (libraries) return { designator, libraries };
  }
  return null;
}

const inCategory = (footprint: AssignFootprint, libraries: string[]) => libraries.some((start) => footprint.category.startsWith(start));

/** Own footprints first, then by name, numbers read as numbers (D3 before D10). */
export function sortFootprints(list: AssignFootprint[]): AssignFootprint[] {
  const own = (footprint: AssignFootprint) => (footprint.category ? 1 : 0);
  return [...list].sort((a, b) => own(a) - own(b) || a.name.localeCompare(b.name, "en", { numeric: true, sensitivity: "base" }));
}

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

/**
 * Whether a footprint is listed for the part. `categoryNames` are the names of
 * the part's category (in the languages searched, such as "Kondensatoren"), so
 * that a search for the word finds the footprints of that category.
 */
export function matchesPart(footprint: AssignFootprint, part: AssignPart | null, filter: FootprintFilter, library: string | null, categoryNames: string[] = []): boolean {
  if (filter.library && library && footprint.library !== library) return false;
  const symbolFilters = Boolean(part && filter.symbolFilters && part.filters.length > 0);
  if (part && symbolFilters && !part.filters.some((pattern) => filterMatches(pattern, bareName(footprint)))) return false;
  const category = part ? categoryOf(part.reference) : null;
  // Own footprints have no category and are always offered.
  if (category && filter.category && !symbolFilters && footprint.category && !inCategory(footprint, category.libraries)) return false;
  if (part && filter.pinCount && footprint.pads !== part.pins) return false;
  if (filter.mount && footprint.mount !== filter.mount) return false;
  const text = filter.text.trim().toLowerCase();
  if (text) {
    const named = category !== null && inCategory(footprint, category.libraries);
    const fields = [footprint.name, footprint.id, footprint.category, ...(named ? categoryNames : [])].map((field) => field.toLowerCase());
    if (!text.split(/\s+/).every((word) => fields.some((field) => field.includes(word)))) return false;
  }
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

/** The parts from one row to another, whichever comes first. */
export const rangeKeys = (parts: AssignPart[], from: number, to: number) => parts.slice(Math.min(from, to), Math.max(from, to) + 1).map(partKey);

/** Rows that Page up and Page down go at once. */
const PAGE = 10;

/**
 * Where a key leads in a list of `count` rows from row `index` (-1: none yet),
 * or null for a key that does not move.
 */
export function stepIndex(key: string, index: number, count: number): number | null {
  if (count === 0) return null;
  const steps: Record<string, number> = { ArrowDown: index + 1, ArrowUp: index - 1, PageDown: index + PAGE, PageUp: index - PAGE, Home: 0, End: count - 1 };
  const to = steps[key];
  return to === undefined ? null : Math.max(0, Math.min(count - 1, to));
}

/** The next part after `from` (going round) that has no footprint at all. */
export function nextWithout(parts: AssignPart[], pending: Map<string, string | null>, from: number): number | null {
  for (let step = 1; step <= parts.length; step++) {
    const index = (from + step) % parts.length;
    const part = parts[index];
    if (part && !effectiveFootprint(part, pending)) return index;
  }
  return null;
}

/** The kinds of the footprints that came with TronicCAD before its library, as "chip" in "chip:0805". */
const BUILTIN_KINDS = new Set(["axial", "board", "chip", "dip", "header", "hole", "led", "module", "radial", "soic", "sot", "to"]);

/** Whether a footprint is one of the built-in ones the TronicCAD library replaced. */
export const isBuiltinFootprint = (id: string) => BUILTIN_KINDS.has(id.split(":")[0] ?? "");

/**
 * Symbols whose pins are numbered the other way round than the library's
 * footprints (anode 1, where the library has the cathode on pad 1): an
 * automatic change would swap their polarity, so they keep their footprint.
 */
const SWAPPED_POLARITY = new Set(["device:diode", "device:diode_zener", "device:diode_schottky", "device:led", "device:photodiode"]);

/** The start of a chip footprint's name in the library, by the category of the part. */
const CHIP_PREFIX: Record<string, string> = { C: "C_", R: "R_", RT: "R_", L: "L_", FB: "L_", F: "Fuse_" };

/** The names in the library that may replace a built-in footprint, best first. */
function equivalentNames(builtin: string, part: AssignPart): (string | RegExp)[] {
  const [kind = "", rest = ""] = builtin.split(":");
  const designator = categoryOf(part.reference)?.designator ?? "";
  switch (kind) {
    case "chip": {
      const prefix = CHIP_PREFIX[designator];
      return prefix ? [new RegExp(`^${prefix}${rest}_\\d{4}Metric$`)] : [];
    }
    case "axial":
      if (rest === "do41") return ["D_DO-41_SOD81_P10.16mm_Horizontal"];
      if (rest === "r_carbon_0.5w_p12.70") return ["R_Axial_DIN0309_L9.0mm_D3.2mm_P12.70mm_Horizontal"];
      return designator.startsWith("R") ? ["R_Axial_DIN0207_L6.3mm_D2.5mm_P10.16mm_Horizontal"] : [];
    case "radial":
      if (rest === "disc_p5.08") return ["C_Disc_D5.0mm_W2.5mm_P5.00mm"];
      if (rest === "elko_d5_p2.0") return ["CP_Radial_D5.0mm_P2.00mm"];
      return [];
    case "soic":
      return rest === "24w" ? ["SOIC-24W_7.5x15.4mm_P1.27mm"] : [new RegExp(`^SOIC-${rest}_3\\.9x[0-9.]+mm_P1\\.27mm$`)];
    case "dip":
      return [`DIP-${rest}_W7.62mm`];
    case "sot":
      return rest === "223" ? ["SOT-223-3_TabPin2"] : rest === "23" ? ["SOT-23"] : [];
    case "to":
      return rest === "220_vertical" ? ["TO-220-3_Vertical"] : [];
    case "header": {
      const size = rest.match(/^(\d+)x(\d+)$/);
      return size ? [`PinHeader_${size[1]}x${size[2]!.padStart(2, "0")}_P2.54mm_Vertical`] : [];
    }
    case "hole":
      return rest === "m3" ? ["MountingHole_3.2mm_M3"] : rest === "m2_5" ? ["MountingHole_2.7mm_M2.5"] : [];
    default:
      return [];
  }
}

/**
 * The footprint of the TronicCAD library that replaces a built-in one, as
 * "chip:0805" of a capacitor becomes C_0805_2012Metric: same package, a pad
 * for every pin. Null where there is none or the pins would not match.
 */
export function libraryEquivalent(builtin: string, part: AssignPart, footprints: AssignFootprint[]): AssignFootprint | null {
  if (SWAPPED_POLARITY.has(part.symbol)) return null;
  for (const wanted of equivalentNames(builtin, part)) {
    const found = footprints.find((footprint) => footprint.category && footprint.pads === part.pins && (typeof wanted === "string" ? footprint.name === wanted : wanted.test(footprint.name)));
    if (found) return found;
  }
  return null;
}

/**
 * Footprints for the parts: a built-in footprint (its own or the symbol's) is
 * replaced by the same package of the TronicCAD library; a part without any
 * gets the only footprint that fits its filters and pin count. Other
 * assignments stay.
 */
export function autoAssign(parts: AssignPart[], pending: Map<string, string | null>, footprints: AssignFootprint[]): Map<string, string | null> {
  const next = new Map(pending);
  for (const part of parts) {
    const own = chosenFootprint(part, pending);
    const current = own ?? part.symbolFootprint;
    if (current) {
      if (!isBuiltinFootprint(current)) {
        // The symbol's own footprint, if there is one by that name; a name
        // nothing answers to (a symbol of another project) stays unassigned.
        if (!own && footprints.some((footprint) => footprint.id === current)) next.set(partKey(part), current);
        continue;
      }
      const replacement = libraryEquivalent(current, part, footprints);
      if (replacement) next.set(partKey(part), replacement.id);
      else if (!own) next.set(partKey(part), current);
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
