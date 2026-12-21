// Parts drawn in several units (U1A, U1B …): which drawing a placed unit
// has, and which units of a part are still free. The document itself is
// changed only by the backend (docs/specs/multi-part-symbols.md).
import { Component, PartUnits, Point, SymbolDef, SymbolUnit, UnitSlot } from "./types";

const views = new WeakMap<SymbolDef, Map<string, SymbolDef>>();

/** The symbol as one unit draws it: the unit's graphics and pins. One object per unit, so that caches keep working. */
export function unitView(symbol: SymbolDef, name: string, alternate = false): SymbolDef {
  const unit = symbol.units?.find((entry) => entry.name === name);
  if (!unit) return symbol;
  const drawing = alternate && unit.alternate ? unit.alternate : unit;
  let known = views.get(symbol);
  if (!known) views.set(symbol, (known = new Map()));
  const key = `${drawing === unit ? "" : "~"}${name}`;
  let view = known.get(key);
  if (!view) known.set(key, (view = { ...symbol, graphics: drawing.graphics, pins: drawing.pins, units: undefined }));
  return view;
}

/** What a component draws: its unit, or the whole symbol. */
export function symbolOf(symbols: Record<string, SymbolDef>, component: Pick<Component, "symbol" | "unit" | "alternate">): SymbolDef | undefined {
  const symbol = symbols[component.symbol];
  return symbol && component.unit ? unitView(symbol, component.unit, component.alternate) : symbol;
}

/** U1 and B as shown: U1B, or U1.2 for a unit named by a number. */
export function unitReference(reference: string, unit?: string | null): string {
  if (!unit) return reference;
  return /^\d/.test(unit) ? `${reference}.${unit}` : `${reference}${unit}`;
}

export const shownReference = (component: Pick<Component, "reference" | "unit">) => unitReference(component.reference, component.unit);

/** Whether two units can stand in for each other, as the backend decides it. */
export function alike(a: SymbolUnit, b: SymbolUnit): boolean {
  if (a.swap_group != null && a.swap_group === b.swap_group) return true;
  const shape = (unit: SymbolUnit) => {
    const at = (p: Point) => `${p.x},${p.y}`;
    const places = new Set(unit.pins.map((pin) => at(pin.at)));
    return places.size === unit.pins.length
      ? unit.pins
          .map((pin) => `${at(pin.at)} ${pin.kind}`)
          .sort()
          .join(";")
      : null;
  };
  const shapeOfA = shape(a);
  return shapeOfA !== null && shapeOfA === shape(b);
}

/** The free units of every started part with this symbol. */
export function freeSlots(parts: PartUnits[], symbol: SymbolDef): UnitSlot[] {
  return parts
    .filter((part) => part.symbol === symbol.id && !part.reference.includes("?"))
    .flatMap((part) =>
      (symbol.units ?? [])
        .filter((unit) => !part.placed.some((placed) => placed.unit === unit.name))
        .map((unit) => ({ reference: part.reference, unit: unit.name })),
    );
}

export const sameSlot = (a: UnitSlot, b: UnitSlot) => a.reference === b.reference && a.unit === b.unit;

/**
 * The unit the next click places: the chosen one while it is free, else the
 * next one of the part just begun, else the first free one, else the first
 * of a new part (no reference yet). Null for a symbol without units.
 */
export function nextSlot(parts: PartUnits[], symbol: SymbolDef, chosen?: UnitSlot | null, begun?: string | null): UnitSlot | null {
  const first = symbol.units?.[0];
  if (!first) return null;
  const free = freeSlots(parts, symbol);
  if (chosen && (chosen.reference === "" || free.some((slot) => sameSlot(slot, chosen)))) return chosen;
  return free.find((slot) => slot.reference === begun) ?? free[0] ?? { reference: "", unit: first.name };
}

/** The places a placed unit can move to: every one of its kind in every part of the symbol, and whether it is taken. */
export function slotsFor(parts: PartUnits[], symbol: SymbolDef, unit: string): (UnitSlot & { taken: boolean })[] {
  const own = symbol.units?.find((entry) => entry.name === unit);
  if (!own) return [];
  const names = (symbol.units ?? []).filter((entry) => entry.name === unit || alike(own, entry)).map((entry) => entry.name);
  return parts
    .filter((part) => part.symbol === symbol.id)
    .flatMap((part) => names.map((name) => ({ reference: part.reference, unit: name, taken: part.placed.some((placed) => placed.unit === name) })));
}
