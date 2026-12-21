// The care of the libraries as the backend sends it (docs/specs/library-care.md).
import type { PadDef } from "../designer/model";
import type { FootprintGraphic } from "../footprint/types";
import type { SymbolDef } from "../schematic/types";

export type FindingKind = "unreadable" | "unknownFootprint" | "pinWithoutPad" | "modelMissing" | "noFootprint" | "noModel" | "noLicense";

export interface Finding {
  kind: FindingKind;
  /** The part cannot work as it is; otherwise only a hint. */
  error: boolean;
  subject: "symbol" | "footprint" | "library";
  id: string;
  name: string;
  /** The footprint, the pin numbers, the model file or the reason. */
  detail: string;
}

export interface CheckedLibrary {
  /** "own" or the id of its source. */
  key: string;
  name: string;
  own: boolean;
  symbols: number;
  footprints: number;
  findings: Finding[];
}

export interface FootprintLook {
  pads: PadDef[];
  graphics: FootprintGraphic[];
}

interface Changed {
  id: string;
  name: string;
  references: string[];
}

export type ChangedPart = Changed &
  (
    | { kind: "symbol"; changes: ("drawing" | "pins" | "units" | "details")[]; fit: "fits" | "renumbered" | "pins" | "units" | "connections"; old: SymbolDef; new: SymbolDef }
    | { kind: "footprint"; changes: ("pads" | "print" | "model")[]; fit: "fits" | "moved" | "pads"; old: FootprintLook; new: FootprintLook }
  );

export interface LibraryChanges {
  parts: ChangedPart[];
  /** Parts whose library no longer has them, or is not there. */
  missing: { kind: "symbol" | "footprint"; id: string; references: string[] }[];
  compared: number;
}

/** A PDF of the user's libraries that may belong to a part. */
export interface SheetSuggestion {
  path: string;
  name: string;
  evidence: "fileName" | "firstPage";
  /** The same type designation, not a variant of it. */
  exact: boolean;
}

export interface PartWithoutSheet {
  library: string;
  id: string;
  name: string;
  /** The link whose file is gone. */
  missing: string | null;
  suggestions: SheetSuggestion[];
}

export interface DatasheetOverview {
  libraries: { key: string; name: string }[];
  files: { path: string; name: string; library: string; text: "read" | "none" | "unreadable"; used: number }[];
  parts: PartWithoutSheet[];
}

export interface SheetReport {
  assigned: string[];
  kept: string[];
}

export interface PartChoice {
  kind: "symbol" | "footprint";
  id: string;
}

export interface UpdateReport {
  symbols: string[];
  footprints: string[];
  kept: string[];
}
