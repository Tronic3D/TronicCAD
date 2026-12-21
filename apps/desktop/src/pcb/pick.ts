// Which element a click in the board editor takes.
import { DrawLayer, hitDrawing } from "./drawings";
import { hitElement, zoneEdgeAt } from "./geometry";
import { BoardView, Point } from "./types";

export interface PickOptions {
  /** A drawing layer is being worked on: its drawings come first. */
  drawFirst: boolean;
  /** The copper layer being worked on: its zones come first. */
  activeLayer: number;
}

/**
 * The element under a point. Small things come before large areas: vias,
 * tracks, then lines, texts and graphics, then parts, then the edges of copper
 * zones and last the inside of filled drawings. So a text lying on a zone can
 * be taken and moved, whichever tool was used before, and a click inside a zone
 * starts a selection box instead of moving the zone.
 */
export function pickElement(
  board: BoardView,
  p: Point,
  tolerance: number,
  copper: ReadonlySet<number>,
  drawShown: ReadonlySet<DrawLayer>,
  options: PickOptions,
): number | null {
  const zone = () => zoneEdgeAt(board, p, tolerance, copper, options.activeLayer);
  if (options.drawFirst) {
    return hitDrawing(board.drawings, p, tolerance, drawShown) ?? hitElement(board, p, tolerance, copper, drawShown) ?? zone();
  }
  const small = hitElement({ ...board, footprints: [] }, p, tolerance, copper, drawShown);
  return (
    small ??
    hitDrawing(board.drawings, p, tolerance, drawShown, false) ??
    hitElement({ ...board, vias: [], tracks: [] }, p, tolerance, copper, drawShown) ??
    zone() ??
    hitDrawing(board.drawings, p, tolerance, drawShown)
  );
}
