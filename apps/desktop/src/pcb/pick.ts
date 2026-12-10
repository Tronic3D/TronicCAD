// Which element a click in the board editor takes.
import { DrawLayer, hitDrawing } from "./drawings";
import { hitElement, zoneAt } from "./geometry";
import { BoardView, Point } from "./types";

export interface PickOptions {
  /** A drawing layer is being worked on: its drawings come first. */
  drawFirst: boolean;
  /** The copper layer being worked on: its zones come first. */
  activeLayer: number;
}

/**
 * The element under a point. Small things come before large areas: vias,
 * tracks, then lines, texts and graphics, then parts, then copper zones and
 * last the inside of filled drawings. So a text lying on a zone can be taken
 * and moved, whichever tool was used before.
 */
export function pickElement(
  board: BoardView,
  p: Point,
  tolerance: number,
  copper: ReadonlySet<number>,
  drawShown: ReadonlySet<DrawLayer>,
  options: PickOptions,
): number | null {
  const zone = () => zoneAt(board, p, copper, options.activeLayer);
  if (options.drawFirst) {
    return hitDrawing(board.drawings, p, tolerance, drawShown) ?? hitElement(board, p, tolerance, copper, drawShown, false) ?? zone();
  }
  const small = hitElement({ ...board, footprints: [] }, p, tolerance, copper, drawShown, false);
  return (
    small ??
    hitDrawing(board.drawings, p, tolerance, drawShown, false) ??
    hitElement({ ...board, vias: [], tracks: [] }, p, tolerance, copper, drawShown, false) ??
    zone() ??
    hitDrawing(board.drawings, p, tolerance, drawShown)
  );
}
