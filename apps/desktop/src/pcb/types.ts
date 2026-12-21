import type { DrawLayer, DrawShape, Drawing } from "./drawings";
import type { PadForm, PadSlot } from "./padShape";
import type { Deviation } from "./deviations";
// Mirrors the Rust types of crates/tronic-pcb as sent over IPC.
import { Point, Rotation } from "../schematic/types";

export type { Point };

export interface DesignRules {
  min_clearance: number;
  min_track_width: number;
  track_width: number;
  via_drill: number;
  via_diameter: number;
  min_drill: number;
  max_drill: number;
  min_annular_ring: number;
  min_hole_spacing: number;
  edge_clearance: number;
  mask_margin: number;
  /** Smallest via drill where it differs from `min_drill`; absent means the same. */
  min_via_drill?: number | null;
  /** Smallest ring around a via where it differs from `min_annular_ring`. */
  min_via_annular_ring?: number | null;
}

export interface FootprintView {
  id: number;
  reference: string;
  value: string;
  /** The footprint's name, for showing. */
  footprint: string;
  /** Its id (`lib:…`, `own:…`), for opening it in the footprint editor. */
  footprint_id: string;
  at: Point;
  rotation: Rotation;
  bottom: boolean;
  /** Fixed in place: cannot be moved, turned or flipped until unlocked. */
  locked: boolean;
  /** The reference where the user moved it: its bottom centre, from `at`. Absent puts it above the part. */
  reference_at?: Point | null;
  silk: [Point, Point][];
  courtyard: [Point, Point];
  /** Bodies seen from above, lowest first: four corners, or a centre and radius. */
  /** Seen from above, lowest first; a piece of a 3D model may have holes. */
  bodies: { corners: Point[]; radius: number | null; holes?: Point[][]; color: [number, number, number]; top: number }[];
}

export interface PadView extends PadForm {
  instance: number;
  reference: string;
  number: string;
  net: string | null;
  at: Point;
  size: Point;
  shape: "rect" | "round" | "oblong";
  drill: number | null;
  slot?: PadSlot;
  plated: boolean;
  layer: number | null;
  bottom: boolean;
}

export interface TrackView {
  id: number;
  net: string;
  layer: number;
  a: Point;
  b: Point;
  width: number;
}

export interface ViaView {
  id: number;
  net: string;
  at: Point;
  drill: number;
  diameter: number;
}

export interface ZoneView {
  id: number;
  net: string;
  layer: number;
  outline: Point[];
}

export interface ZoneFillView {
  zone: number;
  net: string;
  layer: number;
  shapes: Point[][][];
}

export interface BoardView {
  copper_layers: number;
  rules: DesignRules;
  outline: Point[];
  footprints: FootprintView[];
  pads: PadView[];
  /** Openings in solder mask and paste the parts bring along, with the drawing layer they show on. */
  openings?: (PadView & { on: DrawLayer })[];
  tracks: TrackView[];
  vias: ViaView[];
  zones: ZoneView[];
  drawings: Drawing[];
  fills: ZoneFillView[];
  airwires: { net: string; a: Point; b: Point }[];
  net_lengths: Record<string, number>;
  nets: string[];
}

export interface PcbView {
  board: BoardView;
  deviations: Deviation[];
  can_undo: boolean;
  can_redo: boolean;
  dirty: boolean;
}

export interface SyncReport {
  added: string[];
  removed: string[];
  updated: string[];
  no_footprint: string[];
  unknown_footprint: [string, string][];
  missing_pads: [string, string][];
  /** Footprints of older copies that got their 3D body from the library. */
  refreshed: string[];
}

export interface DrcViolation {
  code: string;
  severity: "error" | "warning";
  at: Point;
  layer: number | null;
  elements: number[];
  params: Record<string, string>;
}

export interface Mechanics {
  thickness: number;
  part_clearance: number;
  max_height_top: number | null;
  max_height_bottom: number | null;
}

export type PcbCommand =
  | { type: "set_mechanics"; mechanics: Mechanics }
  | { type: "set_footprint_model"; footprint: string; model: null }
  | { type: "set_outline"; points: Point[] }
  | { type: "set_locked"; ids: number[]; locked: boolean }
  | { type: "edit_text"; id: number; text: string; height: number; mask_open: boolean }
  | { type: "move_reference"; id: number; offset: Point | null }
  | { type: "add_tracks"; net: string; layer: number; points: Point[]; width: number }
  | { type: "add_via"; net: string; at: Point }
  | { type: "add_zone"; net: string; layer: number; outline: Point[] }
  | { type: "add_drawing"; layer: DrawLayer; shape: DrawShape; width: number; filled: boolean; mask_open?: boolean }
  | { type: "move"; ids: number[]; delta: Point }
  | { type: "rotate"; ids: number[] }
  | { type: "flip"; ids: number[] }
  | { type: "delete"; ids: number[] }
  | { type: "set_rules"; rules: DesignRules }
  | { type: "set_layer_count"; layers: number };

/** One proposal of the router, by the strategy that found it. */
export interface RouteProposal {
  strategy: "standard" | "few_vias" | "short_tracks" | "turned" | "long_first";
  result: RouteResult;
  /** Length of all new tracks in nanometres. */
  length: number;
}

export interface RouteResult {
  tracks: { net: string; layer: number; a: Point; b: Point; width: number }[];
  vias: { net: string; at: Point }[];
  total: number;
  remaining: { net: string; a: Point; b: Point }[];
  cancelled: boolean;
  timed_out: boolean;
  rip_ups: number;
  elapsed_ms: number;
}
