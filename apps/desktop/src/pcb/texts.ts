// The reference of a part on the board: where it is drawn and whether it is
// under the pointer. The user can move it so that it covers no pad or track;
// until then it sits centred above the part. Pure functions, in nanometres.
import { FootprintView, Point } from "./types";

/** Height of the reference on screen and on the silkscreen. */
export const REFERENCE_HEIGHT = 1_000_000;
/** Gap between the part's courtyard and its reference. */
const GAP = 200_000;

/** Bottom centre of the reference; `moved` previews a drag as an offset from the part. */
export function referenceAnchor(footprint: FootprintView, moved?: Point | null): Point {
  const offset = moved ?? footprint.reference_at;
  if (offset) return { x: footprint.at.x + offset.x, y: footprint.at.y + offset.y };
  const [min, max] = footprint.courtyard;
  return { x: (min.x + max.x) / 2, y: min.y - GAP };
}

/** The part whose reference is under `p`, with the reference's anchor. */
export function referenceAt(footprints: FootprintView[], p: Point): { id: number; anchor: Point } | null {
  for (let i = footprints.length - 1; i >= 0; i--) {
    const footprint = footprints[i]!;
    if (!footprint.reference) continue;
    const anchor = referenceAnchor(footprint);
    // About 0.6 of the height per character, as the font is drawn.
    const half = Math.max(footprint.reference.length * 0.6 * REFERENCE_HEIGHT, REFERENCE_HEIGHT) / 2;
    if (Math.abs(p.x - anchor.x) <= half && p.y <= anchor.y + GAP && p.y >= anchor.y - REFERENCE_HEIGHT) {
      return { id: footprint.id, anchor };
    }
  }
  return null;
}
