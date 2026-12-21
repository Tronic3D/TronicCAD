// Mirrors the Rust types of crates/tronic-schematic as sent over IPC.

export interface Point {
  x: number;
  y: number;
}

export type Rotation = 0 | 90 | 180 | 270;

export type PinKind =
  | "input"
  | "output"
  | "bidirectional"
  | "tri_state"
  | "passive"
  | "power_in"
  | "power_out"
  | "open_collector"
  | "open_emitter"
  | "not_connected"
  | "supply_port";

export type PinDirection = "left" | "right" | "up" | "down";

/** How a pin is drawn (the graphic styles of imported libraries); absent means a plain line. */
export type PinStyle = "line" | "inverted" | "clock" | "inverted_clock" | "input_low" | "output_low" | "falling_edge" | "non_logic";

export interface PinDef {
  number: string;
  name: string;
  kind: PinKind;
  at: Point;
  direction: PinDirection;
  length: number;
  hide_name: boolean;
  hide_number: boolean;
  style?: PinStyle;
}

export type Graphic =
  | { type: "line"; points: Point[] }
  | { type: "polygon"; points: Point[]; filled: boolean }
  | { type: "rect"; a: Point; b: Point }
  | { type: "circle"; center: Point; radius: number; filled: boolean }
  | { type: "arc"; center: Point; radius: number; start_deg: number; end_deg: number }
  | { type: "text"; at: Point; text: string; size: number };

/** One part of a symbol about its own origin: a gate, an amplifier, the supply. */
export interface SymbolUnit {
  name: string;
  /** Units of the same group can stand in for each other. */
  swap_group?: number | null;
  graphics: Graphic[];
  pins: PinDef[];
  /** The second form (De Morgan), with the same pins. */
  alternate?: { graphics: Graphic[]; pins: PinDef[] } | null;
}

/** One place of a part: unit "B" of "U1". Without a reference: of a new part. */
export interface UnitSlot {
  reference: string;
  unit: string;
}

/** A part drawn in units, and what of it is placed on any sheet. */
export interface PartUnits {
  reference: string;
  symbol: string;
  footprint: string | null;
  placed: { unit: string; sheet: number; id: number }[];
}

export interface SymbolDef {
  id: string;
  name: string;
  category: string;
  kind: "part" | "supply_port";
  reference_prefix: string;
  default_value: string;
  description: string;
  graphics: Graphic[];
  pins: PinDef[];
  /** Absent for a symbol in one piece. `graphics` and `pins` show all units beside each other. */
  units?: SymbolUnit[];
  part: {
    footprint: string | null;
    model_3d: string | null;
    manufacturer: string | null;
    part_number: string | null;
    datasheet: string | null;
    limits: { parameter: string; value: string; unit: string }[];
    /** Words for the search; absent when empty. */
    keywords?: string;
    /** Footprint name patterns with `*` and `?`; absent when empty. */
    footprint_filters?: string[];
  };
  /** `changes`: what differs from the original it was converted from, as translation keys. */
  provenance: { source: string; author: string; license: string; reviewed: boolean; changes?: string[] };
}

export interface Component {
  id: number;
  symbol: string;
  reference: string;
  value: string;
  at: Point;
  rotation: Rotation;
  mirror: boolean;
  footprint?: string | null;
  /** Web address or file path of the datasheet; none uses the symbol's. */
  datasheet?: string | null;
  /** For ordering; none uses the symbol's. */
  manufacturer?: string | null;
  part_number?: string | null;
  /** Where reference and value start when moved by hand, from `at`; absent puts them beside the symbol. */
  reference_at?: Point | null;
  value_at?: Point | null;
  /** The unit drawn here, "B" of U1B; absent draws the whole symbol. */
  unit?: string | null;
  /** Draws the unit's second form (De Morgan). */
  alternate?: boolean;
}

export interface Segment {
  id: number;
  a: Point;
  b: Point;
}

export type LabelKind = "local" | "global" | "hierarchical";

export interface Label {
  id: number;
  at: Point;
  name: string;
  kind: LabelKind;
  rotation: Rotation;
}

export interface Marker {
  id: number;
  at: Point;
}

export interface SheetInstance {
  id: number;
  sheet: number;
  at: Point;
  size: Point;
  ports: { name: string; at: Point }[];
}

export interface Sheet {
  id: number;
  name: string;
  parent: number | null;
  components: Component[];
  wires: Segment[];
  buses: Segment[];
  labels: Label[];
  no_connects: Marker[];
  junctions: Marker[];
  instances: SheetInstance[];
  /** A paper format of its own, other than the frame's. */
  format?: import("./frame").PaperFormat | null;
}

export interface SheetEntry {
  id: number;
  name: string;
  parent: number | null;
  depth: number;
}

export interface SchematicView {
  sheets: SheetEntry[];
  sheet: Sheet;
  junctions: Point[];
  cross_references: { label: number; sheets: string[] }[];
  symbols: Record<string, SymbolDef>;
  /** Parts drawn in units, over all sheets. */
  parts: PartUnits[];
  can_undo: boolean;
  can_redo: boolean;
  dirty: boolean;
}

export interface ApplyResult {
  view: SchematicView;
  created: number[];
}

export interface Violation {
  code: string;
  severity: "error" | "warning" | "note";
  sheet: number;
  at: Point;
  elements: number[];
  params: Record<string, string>;
}

export interface NetHighlight {
  name: string;
  elements: number[];
  pins: Point[];
}

export interface Clip {
  components: Component[];
  wires: Segment[];
  buses: Segment[];
  labels: Label[];
  no_connects: Marker[];
  junctions: Marker[];
}

export type EditCommand =
  | { type: "place_component"; sheet: number; symbol: string; at: Point; rotation: Rotation; mirror: boolean; footprint?: string | null; slot?: UnitSlot | null }
  | { type: "set_unit"; sheet: number; id: number; slot: UnitSlot }
  | { type: "set_alternate"; sheet: number; id: number; alternate: boolean }
  | { type: "add_wires"; sheet: number; points: Point[] }
  | { type: "add_buses"; sheet: number; points: Point[] }
  | { type: "add_label"; sheet: number; at: Point; name: string; kind: LabelKind }
  | { type: "add_no_connect"; sheet: number; at: Point }
  | { type: "add_junction"; sheet: number; at: Point }
  | { type: "add_sheet"; name: string }
  | { type: "add_block"; sheet: number; at: Point; name: string }
  | { type: "rename_sheet"; sheet: number; name: string }
  | { type: "delete_sheet"; sheet: number }
  | { type: "move"; sheet: number; ids: number[]; delta: Point }
  | { type: "rotate"; sheet: number; ids: number[] }
  | { type: "mirror"; sheet: number; ids: number[] }
  | { type: "delete"; sheet: number; ids: number[] }
  | { type: "set_component"; sheet: number; id: number; reference: string; value: string }
  | { type: "set_footprint"; sheet: number; id: number; footprint: string | null }
  | { type: "set_datasheet"; sheet: number; id: number; datasheet: string | null }
  | { type: "set_part_number"; sheet: number; id: number; manufacturer: string | null; part_number: string | null }
  | { type: "set_label"; sheet: number; id: number; name: string }
  | { type: "move_text"; sheet: number; id: number; field: "reference" | "value"; offset: Point | null }
  | { type: "paste"; sheet: number; clip: Clip; delta: Point }
  | { type: "annotate" }
  | { type: "set_frame"; frame: import("./frame").DrawingFrame | null }
  | { type: "set_sheet_format"; sheet: number; format: import("./frame").PaperFormat | null };

