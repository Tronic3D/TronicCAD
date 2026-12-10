// Parts made from the pinout drawings of a datasheet: one per package, with a
// symbol that has its pins on the same sides as the drawing and a footprint
// from the matching package preset. Read on this computer, without a model.
import type { DimensionTable } from "../api/backend";
import { GRID } from "../schematic/geometry";
import { PinDef, PinDirection, PinKind } from "../schematic/types";
import { PRESETS, Preset } from "./presets";
import { DrawnSymbol } from "./symbol";

export type Arrangement = "dual" | "quad" | "quad_exposed";

export interface DrawnPin {
  number: string;
  name: string;
  functions: string[];
}

/** One package as the backend read it from a drawing. */
export interface Pinout {
  page: number;
  title: string;
  arrangement: Arrangement;
  pins: DrawnPin[];
}

export interface PinoutResult {
  /** The part name the datasheet prints on most pages, if any. */
  name: string | null;
  pinouts: Pinout[];
  /** Dimension tables of the package pages. */
  tables?: DimensionTable[];
}

/** A guess of the pin type from its name; the user checks it. */
export function kindOf(name: string): PinKind {
  const upper = name.toUpperCase();
  if (/^(A|D|P)?(VCC|VDD|VBAT|VIN|V\+)\d*$/.test(upper) || /^(A|D|P)?(GND|VSS|V-)\d*$/.test(upper)) return "power_in";
  if (upper === "NC" || upper === "N/C" || upper === "DNC") return "not_connected";
  return "bidirectional";
}

const pin = (drawn: DrawnPin, x: number, y: number, direction: PinDirection): PinDef => ({
  number: drawn.number,
  name: drawn.name,
  kind: kindOf(drawn.name),
  at: { x: x * GRID, y: y * GRID },
  direction,
  length: 3 * GRID,
  hide_name: false,
  hide_number: false,
});

/**
 * A symbol laid out like the drawing: a dual package with pins down the left
 * and up the right, a four-sided one with its pins on four sides in the same
 * order. Pins sit two grid steps apart.
 */
export function pinoutSymbol(pinout: Pinout): DrawnSymbol {
  const pins = pinout.pins;
  if (pinout.arrangement === "dual") {
    const half = Math.ceil(pins.length / 2);
    const top = -(half - 1);
    const width = 8;
    return {
      graphics: [{ type: "rect", a: { x: -width * GRID, y: (top - 2) * GRID }, b: { x: width * GRID, y: (-top + 2) * GRID } }],
      pins: pins.map((drawn, index) =>
        index < half ? pin(drawn, -width - 3, top + 2 * index, "right") : pin(drawn, width + 3, -top - 2 * (index - half), "left"),
      ),
    };
  }
  // Four sides: left downwards, bottom to the right, right upwards, top to the left.
  const side = Math.ceil(pins.length / 4);
  const half = side + 1;
  const first = -(side - 1);
  return {
    graphics: [{ type: "rect", a: { x: -half * 2 * GRID, y: -half * 2 * GRID }, b: { x: half * 2 * GRID, y: half * 2 * GRID } }],
    pins: pins.map((drawn, index) => {
      const along = first + 2 * (index % side);
      const reach = half * 2 + 3;
      switch (Math.floor(index / side)) {
        case 0:
          return pin(drawn, -reach, along, "right");
        case 1:
          return pin(drawn, along, reach, "up");
        case 2:
          return pin(drawn, reach, -along, "left");
        default:
          return pin(drawn, -along, -reach, "down");
      }
    }),
  };
}

/** The package preset for a drawing: same family and pin count. */
export function presetFor(pinout: Pinout): Preset | null {
  const count = pinout.pins.length;
  const family = pinout.title.replace(/^\d+\s*/, "").toUpperCase();
  const candidates = PRESETS.filter((preset) => {
    const pins = Number(preset.template.pins || "0");
    if (pinout.arrangement === "dual") return preset.template.kind === "dual" && pins === count && (family.includes("DIP") ? preset.group === "dip" : preset.group === "soic");
    if (pinout.arrangement === "quad_exposed") return preset.template.kind === "qfn" && pins === count;
    return preset.template.kind === "quad" && pins === count;
  });
  return candidates[0] ?? null;
}
