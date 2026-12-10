// Every sheet of the schematic as a page on paper, for PDF and printing
// (docs/specs/drawing-frame.md). A sheet with a frame keeps its paper and
// real size; a sheet without one goes on the smallest ISO sheet it fits.
import type { TFunction } from "i18next";
import { backend } from "../api/backend";
import { frameLabels, Logo } from "./frame";
import { GRID } from "./geometry";
import { loosePage, PdfDocument, PdfPage, RecordingContext, spillsOver } from "./printout";
import { drawScene, FrameLogo, Overlay } from "./render";

/** Millimetres per grid unit: the drawing code works in grid units. */
const MM_PER_UNIT = GRID / 1_000_000;

const NOTHING: Overlay = {
  selection: new Set(),
  highlight: null,
  violations: [],
  moveDelta: null,
  routing: null,
  ghost: null,
  box: null,
  cursor: null,
  textDrag: null,
};

/** The size of a logo picture, which a PDF needs to keep its proportions. */
export async function logoOf(logo: Logo | null | undefined): Promise<FrameLogo | null> {
  if (!logo) return null;
  const image = new Image();
  image.src = `data:${logo.mime};base64,${logo.data}`;
  try {
    await image.decode();
  } catch {
    return null;
  }
  return { image, width: image.naturalWidth, height: image.naturalHeight, mime: logo.mime, data: logo.data };
}

export interface SheetPages {
  document: PdfDocument;
  /** Names of sheets with something drawn beyond their paper. */
  spilled: string[];
}

/** Draws every sheet, in the order of the sheet list, onto its page. */
export async function sheetPages(t: TFunction, title: string): Promise<SheetPages> {
  const first = await backend.schematic.view(0);
  const labels = frameLabels(t);
  const settings = await backend.schematic.frameSettings();
  const logo = await logoOf(settings?.logo);
  const pages: PdfPage[] = [];
  const bookmarks: PdfDocument["bookmarks"] = [];
  const spilled: string[] = [];
  for (const [index, entry] of first.sheets.entries()) {
    const view = entry.id === first.sheet.id ? first : await backend.schematic.view(entry.id);
    const frame = await backend.schematic.frame(entry.id, labels);
    const recorder = new RecordingContext();
    const camera = { scale: MM_PER_UNIT, ox: 0, oy: 0 };
    if (frame) {
      const width = frame.drawing.paper.x / 1_000_000;
      const height = frame.drawing.paper.y / 1_000_000;
      drawScene(recorder as unknown as CanvasRenderingContext2D, width, height, 1, camera, view, NOTHING, { paper: true, frame: frame.drawing, logo });
      const page = { width, height, items: recorder.items };
      if (spillsOver(page)) spilled.push(entry.name);
      pages.push(page);
    } else {
      // Large enough that nothing is left out; the page is chosen afterwards.
      const far = 100_000;
      drawScene(recorder as unknown as CanvasRenderingContext2D, far, far, 1, { scale: MM_PER_UNIT, ox: far / 2, oy: far / 2 }, view, NOTHING, { paper: true });
      pages.push(loosePage(recorder.items));
    }
    bookmarks.push({ title: t("frame.output.bookmark", { number: index + 1, name: entry.name }), page: index });
  }
  return { document: { title, pages, bookmarks }, spilled };
}
