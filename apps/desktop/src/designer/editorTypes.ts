// The symbol editor's data as the backend sends and takes it.
import type { Graphic, PinDef, SymbolUnit, SymbolDef } from "../schematic/types";

export interface SymbolListEntry {
  id: string;
  name: string;
  library: string;
  pins: number;
  footprint: string | null;
  description: string;
  file: string;
}

/** A symbol opened in the editor; `library` is null for a copy. */
export interface EditedSymbol {
  symbol: SymbolDef;
  library: string | null;
  file: string | null;
}

export interface SymbolSpec {
  name: string;
  referencePrefix: string;
  value: string;
  description: string;
  keywords: string;
  footprintFilters: string[];
  datasheet: string | null;
  footprint: string | null;
  symbol: { graphics: Graphic[]; pins: PinDef[] };
  /** The parts A, B … of the symbol; `symbol` is then made from them. */
  units?: SymbolUnit[];
  /** The user has checked the model's proposal the symbol came from. */
  checkedProposal?: boolean;
}
