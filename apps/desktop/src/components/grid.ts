// Grid sizes of the editors (settings `schematic_grid`, `pcb_grid`), the same
// lists the backend accepts (src-tauri/src/lib.rs, SCHEMATIC_GRIDS, PCB_GRIDS).
import type { Crosshair, GridUnit } from "../api/backend";

export const MIL = 25_400;
export const MM = 1_000_000;

export const GRID_CHOICES: Record<"schematic" | "pcb", Record<GridUnit, number[]>> = {
  schematic: {
    mil: [2_540_000, 1_270_000, 635_000, 254_000, 127_000],
    mm: [2_500_000, 2_000_000, 1_000_000, 500_000, 250_000, 100_000],
  },
  pcb: {
    mil: [2_540_000, 1_270_000, 635_000, 254_000, 127_000],
    mm: [1_000_000, 500_000, 250_000, 100_000, 50_000],
  },
};

/** "50 mil" or "1,27 mm", in the language's number format. */
export function formatGrid(nm: number, unit: GridUnit, language: string): string {
  const value = unit === "mil" ? nm / MIL : nm / MM;
  return `${new Intl.NumberFormat(language, { maximumFractionDigits: 3 }).format(value)} ${unit}`;
}

/** A length in the chosen unit, for coordinates in the status bar. */
export function formatLength(nm: number, unit: GridUnit, language: string): string {
  const value = unit === "mil" ? nm / MIL : nm / MM;
  return `${new Intl.NumberFormat(language, { minimumFractionDigits: unit === "mil" ? 0 : 2, maximumFractionDigits: unit === "mil" ? 1 : 3 }).format(value)} ${unit}`;
}

/** Whether the pins of symbols (on 50 mil) all lie on this schematic grid. */
export const pinsOnGrid = (nm: number) => 1_270_000 % nm === 0;

/** Half the length of a crosshair's arms on screen, in pixels. */
export const CROSSHAIR_ARM = { pointer: 8, small: 32 } as const;

/**
 * The cross drawn at the pointer. The chosen one (small or across the view)
 * while it is to be seen, always or while drawing; otherwise only a small
 * pointer cross, so that the snapped point stays visible.
 */
export function crosshairShown(chosen: Crosshair, always: boolean, drawing: boolean): Crosshair | "pointer" {
  return always || drawing ? chosen : "pointer";
}
