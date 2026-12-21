// The footprint editor's data as the backend sends and takes it. Lengths in
// nanometres, Y pointing down.
import type { PadDef } from "../designer/model";
import type { PadOutline } from "../pcb/padShape";
import type { Point } from "../pcb/types";

export type FootprintLayer = "silk" | "fab" | "courtyard";

export type FootprintShape =
  | { type: "line"; points: Point[] }
  | { type: "rect"; a: Point; b: Point; filled: boolean }
  | { type: "circle"; center: Point; radius: number; filled: boolean }
  /** From start to end with growing angle; Y points down. */
  | { type: "arc"; center: Point; radius: number; start_deg: number; end_deg: number }
  | { type: "polygon"; points: Point[]; filled: boolean }
  /** One line of text, centred above `at`. */
  | { type: "text"; at: Point; text: string; height: number };

export interface FootprintGraphic {
  layer: FootprintLayer;
  width: number;
  shape: FootprintShape;
}

export type PackageGroup = "two_pad" | "sot" | "soic" | "qfp" | "qfn" | "bga" | "axial" | "radial" | "dip" | "header" | "to" | "other";

export const PACKAGE_GROUPS: PackageGroup[] = ["two_pad", "sot", "soic", "qfp", "qfn", "bga", "axial", "radial", "dip", "header", "to", "other"];

export type MountText = "smd" | "tht" | "mechanical";

export interface BodySpec {
  width: number;
  length: number;
  height: number;
  color: [number, number, number];
}

export interface ModelPlacement {
  path: string;
  scale: number;
  zOffset: number;
  /** Shift in millimetres: x, y (upwards), z. */
  offset: [number, number, number];
  /** Turn in degrees about X, then Y, then Z. */
  rotate: [number, number, number];
}

/** The footprint editor's 3D preview: the part on a plate with its pads. */
export interface FootprintScene {
  scene: import("../view3d/types").Scene;
  board: import("../pcb/types").BoardView;
  /** The model could not be read; the body shows instead, if there is one. */
  modelFailed: boolean;
}

/** A footprint of the user's libraries in the editor's list. */
export interface FootprintListEntry {
  id: string;
  name: string;
  library: string;
  group: PackageGroup;
  mount: MountText;
  pads: number;
  model: string | null;
  file: string;
}

/** An opening in solder mask or paste beside those of the pads. */
export interface Opening extends PadOutline {
  layer: "paste" | "mask";
  /** On the other side than the part. */
  back?: boolean;
}

/** A footprint opened in the editor; `library` is null for a copy. */
export interface EditedFootprint {
  id: string;
  name: string;
  library: string | null;
  file: string | null;
  pads: PadDef[];
  graphics: FootprintGraphic[];
  openings?: Opening[];
  /** Its 3D body, or only a suggested size without one (`hasBody`). */
  body: BodySpec;
  hasBody: boolean;
  shapedBody: boolean;
  model: ModelPlacement | null;
  group: PackageGroup;
  mount: MountText;
}

/** What the editor sends to save. */
export interface FootprintSpec {
  name: string;
  pads: PadDef[];
  graphics: FootprintGraphic[];
  openings?: Opening[];
  body: BodySpec;
  /** No 3D body: the part shows as its footprint only. */
  outlineOnly: boolean;
  keepBodyOf: string | null;
  /** A datasheet's dimension table, for a shaped 3D body. */
  package?: { dimensions: Record<string, unknown>; density: import("../api/backend").Density };
  model: ModelPlacement | null;
  /** The user has checked the model's proposal the footprint came from. */
  checkedProposal?: boolean;
}
