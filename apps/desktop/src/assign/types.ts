// The footprint assignment's data as the backend sends it.
import type { MountText, PackageGroup } from "../footprint/types";

export interface AssignLibrary {
  key: string;
  /** Empty for the TronicCAD and the own library; the interface names them. */
  name: string;
  kind: "builtin" | "own" | "kicad";
  count: number;
}

export interface AssignFootprint {
  id: string;
  name: string;
  library: string;
  /** The library it comes from, such as "Capacitor_SMD"; empty for own footprints. */
  category: string;
  pads: number;
  mount: MountText | null;
  group: PackageGroup | null;
}

export interface AssignPart {
  sheet: number;
  id: number;
  reference: string;
  value: string;
  symbol: string;
  symbolName: string;
  pins: number;
  filters: string[];
  /** Chosen for this part; null uses the symbol's own. */
  footprint: string | null;
  symbolFootprint: string | null;
}

export interface Assignment {
  sheet: number;
  id: number;
  footprint: string | null;
}
