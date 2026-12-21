// The manufacturing files as TronicCAD reads them back (crate tronic-gerber).
import type { Point } from "../schematic/types";

export type Aperture =
  | { shape: "circle"; diameter: number }
  | { shape: "rect"; width: number; height: number }
  | { shape: "obround"; width: number; height: number }
  | { shape: "polygon"; diameter: number; vertices: number; rotation: number }
  | { shape: "macro"; parts: MacroPart[] };

/** Parts of a macro relative to the flash, Y pointing down. */
export type MacroPart =
  | { part: "disc"; at: Point; diameter: number }
  | { part: "stroke"; a: Point; b: Point; width: number }
  | { part: "outline"; points: Point[] };

export type GerberObject = { dark: boolean } & (
  | { kind: "line"; a: Point; b: Point; aperture: number }
  | { kind: "flash"; at: Point; aperture: number }
  | { kind: "region"; points: Point[] }
);

export interface GerberImage {
  function: string | null;
  polarity: string | null;
  apertures: Aperture[];
  objects: GerberObject[];
}

export interface DrillImage {
  plated: boolean | null;
  /** `to` is the other end of a slot. */
  holes: { at: Point; diameter: number; to?: Point }[];
}

export interface ReadError {
  code: string;
  line: number;
  detail: string;
}

export type Side = "top" | "inner" | "bottom";

export type LayerKind =
  | { kind: "copper"; number: number; side: Side }
  | { kind: "mask"; side: Side }
  | { kind: "silk"; side: Side }
  | { kind: "paste"; side: Side }
  | { kind: "outline" }
  | { kind: "drill"; plated: boolean }
  | { kind: "other" };

export type Content =
  | ({ format: "gerber" } & GerberImage)
  | ({ format: "drill" } & DrillImage)
  | ({ format: "error" } & ReadError);

export type Layer = LayerKind & { name: string; content: Content };

export interface Mismatch {
  code: string;
  file: string;
  at: Point | null;
  params: Record<string, string>;
}

export interface GerberPreview {
  layers: Layer[];
  mismatches: Mismatch[];
}
