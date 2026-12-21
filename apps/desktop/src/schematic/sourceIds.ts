/** Parts read from a library only when needed: KiCad sources and the base library. */
export const SOURCE_PREFIXES = ["kicad:", "lib:"] as const;

/** Whether an id or a category belongs to a part read from a library source. */
export function isSourceId(id: string | null | undefined): id is string {
  return !!id && SOURCE_PREFIXES.some((prefix) => id.startsWith(prefix));
}
