// Mirrors the Rust types of crates/tronic-3d as sent over IPC.
import { Mechanics } from "../pcb/types";

export interface Mesh {
  positions: number[];
  normals: number[];
}

export interface ScenePart {
  id: number;
  reference: string;
  footprint: string;
  model_name: string | null;
  has_model: boolean;
  /** The colour rings of an axial resistor, from left to right. */
  color_code?: Ring[];
  meshes: { color: [number, number, number]; mesh: Mesh }[];
}

export type Ring =
  | "black"
  | "brown"
  | "red"
  | "orange"
  | "yellow"
  | "green"
  | "blue"
  | "violet"
  | "grey"
  | "white"
  | "gold"
  | "silver";

/** As the viewer paints them (crates/tronic-3d/src/colorcode.rs). */
export const RING_RGB: Record<Ring, string> = {
  black: "rgb(24 24 24)",
  brown: "rgb(122 70 34)",
  red: "rgb(204 32 32)",
  orange: "rgb(240 120 24)",
  yellow: "rgb(240 208 32)",
  green: "rgb(36 150 60)",
  blue: "rgb(36 92 204)",
  violet: "rgb(130 60 170)",
  grey: "rgb(128 128 128)",
  white: "rgb(242 242 242)",
  gold: "rgb(212 172 52)",
  silver: "rgb(196 196 204)",
};

export interface Finding {
  code: "collision" | "too_close" | "too_high" | "no_model";
  elements: number[];
  params: Record<string, string>;
}

export interface PartHeight {
  id: number;
  reference: string;
  bottom: boolean;
  height: number;
  has_model: boolean;
}

export interface MechanicsReport {
  findings: Finding[];
  heights: PartHeight[];
  max_top: number;
  max_bottom: number;
}

export interface Scene {
  thickness: number;
  rules: Mechanics;
  outline: [number, number][];
  /** The board has no outline yet; a plate around the parts stands in. */
  provisional_outline: boolean;
  board: Mesh;
  parts: ScenePart[];
  mechanics: MechanicsReport;
}
