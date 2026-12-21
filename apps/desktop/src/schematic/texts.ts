// Reference and value of a part: where they are drawn, and which one is under
// the pointer. The user can move them so that they cover nothing; until then
// they sit right of the symbol. Pure functions, in nanometres.
import { componentBounds, GRID } from "./geometry";
import { Component, Point, SymbolDef } from "./types";
import { shownReference, symbolOf } from "./units";

export type TextField = "reference" | "value";

/** Text never drawn smaller than this on screen, in pixels, so names stay readable when zoomed out. */
export const MIN_TEXT_PX = 8;
/** Size of reference and value, in grid units. */
export const PART_TEXT = 1.1;

/** The size of reference and value at the zoom `scale` (pixels per grid unit), in grid units. */
export const partTextSize = (scale: number) => Math.max(PART_TEXT, MIN_TEXT_PX / scale);

/**
 * Where a text of a part starts: left end, middle of its height. A moved text
 * sits where the user put it, relative to the part; otherwise it is right of
 * the symbol, the reference above the value. `moved` previews a drag.
 */
export function textAnchor(component: Component, symbol: SymbolDef, field: TextField, scale: number, moved?: Point | null): Point {
  const custom = field === "reference" ? component.reference_at : component.value_at;
  const offset = moved ?? custom;
  if (offset) return { x: component.at.x + offset.x, y: component.at.y + offset.y };
  const bounds = componentBounds(symbol, component);
  const gap = (partTextSize(scale) / PART_TEXT) * 0.8 * GRID;
  const y = (bounds.minY + bounds.maxY) / 2;
  return { x: bounds.maxX + GRID / 2, y: field === "reference" ? y - gap : y + gap };
}

/** The text of a part under `p`, if any; supply symbols show only their name, which is not moved. */
export function textAt(
  components: Component[],
  symbols: Record<string, SymbolDef>,
  p: Point,
  scale: number,
): { id: number; field: TextField; anchor: Point } | null {
  const size = partTextSize(scale) * GRID;
  for (let i = components.length - 1; i >= 0; i--) {
    const component = components[i]!;
    const symbol = symbolOf(symbols, component);
    if (!symbol || symbol.kind === "supply_port") continue;
    for (const field of ["reference", "value"] as const) {
      const text = field === "reference" ? shownReference(component) : component.value;
      if (!text) continue;
      const anchor = textAnchor(component, symbol, field, scale);
      // About 0.6 of the height per character, as the font is drawn.
      const width = Math.max(text.length * 0.6 * size, size);
      if (p.x >= anchor.x - size * 0.2 && p.x <= anchor.x + width && Math.abs(p.y - anchor.y) <= size * 0.6) {
        return { id: component.id, field, anchor };
      }
    }
  }
  return null;
}
