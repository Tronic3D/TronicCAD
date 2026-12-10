// PDF and printing of the schematic (docs/specs/drawing-frame.md). The
// sheets are drawn by the same code as on screen, into a context that
// records every line, shape and text in millimetres instead of pixels. The
// backend makes a PDF of the records (tronic-pdf); for printing they become
// SVG pages for the system's print dialog.
import type { Point } from "./types";

export type Rgb = [number, number, number];

export type PdfItem =
  | { kind: "path"; points: [number, number][]; closed: boolean; stroke: [number, Rgb] | null; fill: Rgb | null; dash: number[] }
  | {
      kind: "text";
      at: [number, number];
      size: number;
      text: string;
      bold: boolean;
      color: Rgb;
      align: "start" | "center" | "end";
      baseline: "alphabetic" | "middle" | "top" | "bottom";
      angle: number;
    }
  | { kind: "image"; at: [number, number]; size: [number, number]; mime: string; data: string };

export interface PdfPage {
  width: number;
  height: number;
  items: PdfItem[];
}

export interface PdfDocument {
  title: string;
  pages: PdfPage[];
  bookmarks: { title: string; page: number }[];
}

type Matrix = [number, number, number, number, number, number];

interface Style {
  matrix: Matrix;
  strokeStyle: string;
  fillStyle: string;
  lineWidth: number;
  font: string;
  textAlign: CanvasTextAlign;
  textBaseline: CanvasTextBaseline;
  globalAlpha: number;
  dash: number[];
}

/** Segments of a full circle when an arc becomes lines. */
const ARC_SEGMENTS = 32;

/** Reads a CSS colour as the canvas code writes them; anything else is black. */
export function parseColor(text: string): Rgb {
  const value = text.trim().toLowerCase();
  const hex = /^#([0-9a-f]{3}|[0-9a-f]{6})$/.exec(value);
  if (hex) {
    const digits = hex[1]!.length === 3 ? [...hex[1]!].map((c) => c + c).join("") : hex[1]!;
    return [0, 2, 4].map((i) => parseInt(digits.slice(i, i + 2), 16)) as Rgb;
  }
  const rgb = /^rgba?\(\s*([\d.]+)[\s,]+([\d.]+)[\s,]+([\d.]+)/.exec(value);
  if (rgb) return [Number(rgb[1]), Number(rgb[2]), Number(rgb[3])].map((c) => Math.max(0, Math.min(255, Math.round(c)))) as Rgb;
  if (value === "white") return [255, 255, 255];
  return [0, 0, 0];
}

/** A colour seen through `alpha` on white paper. */
function onPaper(color: Rgb, alpha: number): Rgb {
  if (alpha >= 1) return color;
  return color.map((c) => Math.round(255 - (255 - c) * Math.max(0, alpha))) as Rgb;
}

/** A canvas text measure for the record; without a real canvas, an estimate. */
let measurer: CanvasRenderingContext2D | null | undefined;
function measure(font: string, text: string): number {
  if (measurer === undefined) {
    try {
      measurer = document.createElement("canvas").getContext("2d");
    } catch {
      measurer = null;
    }
  }
  if (measurer) {
    measurer.font = font;
    const width = measurer.measureText(text).width;
    if (width > 0) return width;
  }
  const size = Number(/([\d.]+)px/.exec(font)?.[1] ?? "10");
  return text.length * size * 0.55;
}

/**
 * Records drawing calls of the kinds the schematic uses. Cast to
 * CanvasRenderingContext2D to hand it to the drawing code.
 */
export class RecordingContext {
  items: PdfItem[] = [];
  private style: Style = {
    matrix: [1, 0, 0, 1, 0, 0],
    strokeStyle: "#000",
    fillStyle: "#000",
    lineWidth: 1,
    font: "10px sans-serif",
    textAlign: "start",
    textBaseline: "alphabetic",
    globalAlpha: 1,
    dash: [],
  };
  private stack: Style[] = [];
  private paths: { points: [number, number][]; closed: boolean }[] = [];
  lineCap: CanvasLineCap = "butt";
  lineJoin: CanvasLineJoin = "miter";

  get strokeStyle() {
    return this.style.strokeStyle;
  }
  set strokeStyle(value: string) {
    this.style.strokeStyle = String(value);
  }
  get fillStyle() {
    return this.style.fillStyle;
  }
  set fillStyle(value: string) {
    this.style.fillStyle = String(value);
  }
  get lineWidth() {
    return this.style.lineWidth;
  }
  set lineWidth(value: number) {
    this.style.lineWidth = value;
  }
  get font() {
    return this.style.font;
  }
  set font(value: string) {
    this.style.font = value;
  }
  get textAlign() {
    return this.style.textAlign;
  }
  set textAlign(value: CanvasTextAlign) {
    this.style.textAlign = value;
  }
  get textBaseline() {
    return this.style.textBaseline;
  }
  set textBaseline(value: CanvasTextBaseline) {
    this.style.textBaseline = value;
  }
  get globalAlpha() {
    return this.style.globalAlpha;
  }
  set globalAlpha(value: number) {
    this.style.globalAlpha = value;
  }

  save() {
    this.stack.push({ ...this.style, matrix: [...this.style.matrix] as Matrix, dash: [...this.style.dash] });
  }
  restore() {
    const top = this.stack.pop();
    if (top) this.style = top;
  }
  setTransform(a: number, b: number, c: number, d: number, e: number, f: number) {
    this.style.matrix = [a, b, c, d, e, f];
  }
  private multiply(n: Matrix) {
    const [a, b, c, d, e, f] = this.style.matrix;
    this.style.matrix = [a * n[0] + c * n[1], b * n[0] + d * n[1], a * n[2] + c * n[3], b * n[2] + d * n[3], a * n[4] + c * n[5] + e, b * n[4] + d * n[5] + f];
  }
  translate(x: number, y: number) {
    this.multiply([1, 0, 0, 1, x, y]);
  }
  rotate(angle: number) {
    const [cos, sin] = [Math.cos(angle), Math.sin(angle)];
    this.multiply([cos, sin, -sin, cos, 0, 0]);
  }
  scale(x: number, y: number) {
    this.multiply([x, 0, 0, y, 0, 0]);
  }
  setLineDash(segments: number[]) {
    this.style.dash = [...segments];
  }
  getLineDash() {
    return [...this.style.dash];
  }
  private point(x: number, y: number): [number, number] {
    const [a, b, c, d, e, f] = this.style.matrix;
    return [a * x + c * y + e, b * x + d * y + f];
  }
  private scaleFactor() {
    const [a, b, c, d] = this.style.matrix;
    return Math.sqrt(Math.abs(a * d - b * c));
  }

  beginPath() {
    this.paths = [];
  }
  moveTo(x: number, y: number) {
    this.paths.push({ points: [this.point(x, y)], closed: false });
  }
  lineTo(x: number, y: number) {
    const current = this.paths[this.paths.length - 1];
    if (current) current.points.push(this.point(x, y));
    else this.moveTo(x, y);
  }
  closePath() {
    const current = this.paths[this.paths.length - 1];
    if (current) current.closed = true;
  }
  rect(x: number, y: number, w: number, h: number) {
    this.paths.push({ points: [this.point(x, y), this.point(x + w, y), this.point(x + w, y + h), this.point(x, y + h)], closed: true });
  }
  arc(x: number, y: number, r: number, start: number, end: number, counterclockwise = false) {
    let sweep = end - start;
    if (counterclockwise) sweep = sweep > 0 ? sweep - Math.PI * 2 * Math.ceil(sweep / (Math.PI * 2)) : sweep;
    else if (sweep < 0) sweep += Math.PI * 2 * Math.ceil(-sweep / (Math.PI * 2));
    sweep = Math.max(-Math.PI * 2, Math.min(Math.PI * 2, sweep));
    const steps = Math.max(2, Math.ceil((Math.abs(sweep) / (Math.PI * 2)) * ARC_SEGMENTS));
    const points: [number, number][] = [];
    for (let i = 0; i <= steps; i++) {
      const angle = start + (sweep * i) / steps;
      points.push(this.point(x + r * Math.cos(angle), y + r * Math.sin(angle)));
    }
    const current = this.paths[this.paths.length - 1];
    if (current && !current.closed) current.points.push(...points);
    else this.paths.push({ points, closed: false });
  }
  private width() {
    return this.style.lineWidth * this.scaleFactor();
  }
  private dashes() {
    return this.style.dash.map((d) => d * this.scaleFactor());
  }
  stroke() {
    const color = onPaper(parseColor(this.style.strokeStyle), this.style.globalAlpha);
    for (const path of this.paths) {
      if (path.points.length < 2) continue;
      this.items.push({ kind: "path", points: path.points, closed: path.closed, stroke: [this.width(), color], fill: null, dash: this.dashes() });
    }
  }
  fill() {
    const color = onPaper(parseColor(this.style.fillStyle), this.style.globalAlpha);
    for (const path of this.paths) {
      if (path.points.length < 3) continue;
      this.items.push({ kind: "path", points: path.points, closed: true, stroke: null, fill: color, dash: [] });
    }
  }
  fillRect(x: number, y: number, w: number, h: number) {
    const saved = this.paths;
    this.paths = [];
    this.rect(x, y, w, h);
    this.fill();
    this.paths = saved;
  }
  strokeRect(x: number, y: number, w: number, h: number) {
    const saved = this.paths;
    this.paths = [];
    this.rect(x, y, w, h);
    this.stroke();
    this.paths = saved;
  }
  measureText(text: string): TextMetrics {
    return { width: measure(this.style.font, text) } as TextMetrics;
  }
  fillText(text: string, x: number, y: number) {
    if (!text.trim()) return;
    const [a, b] = this.style.matrix;
    const px = Number(/([\d.]+)px/.exec(this.style.font)?.[1] ?? "10");
    const align = this.style.textAlign;
    const baseline = this.style.textBaseline;
    this.items.push({
      kind: "text",
      at: this.point(x, y),
      size: px * this.scaleFactor(),
      text,
      bold: /\bbold\b|\b[6-9]00\b/.test(this.style.font),
      color: onPaper(parseColor(this.style.fillStyle), this.style.globalAlpha),
      align: align === "center" ? "center" : align === "right" || align === "end" ? "end" : "start",
      baseline: baseline === "middle" ? "middle" : baseline === "top" || baseline === "hanging" ? "top" : baseline === "bottom" || baseline === "ideographic" ? "bottom" : "alphabetic",
      angle: Math.atan2(b, a),
    });
  }
  /** A picture given as its file, for logos (a canvas image cannot be recorded). */
  recordImage(mime: string, data: string, x: number, y: number, w: number, h: number) {
    const [x0, y0] = this.point(x, y);
    const [x1, y1] = this.point(x + w, y + h);
    this.items.push({ kind: "image", at: [Math.min(x0, x1), Math.min(y0, y1)], size: [Math.abs(x1 - x0), Math.abs(y1 - y0)], mime, data });
  }
  drawImage() {
    // Pictures go through recordImage.
  }
}

export function isRecording(ctx: unknown): ctx is RecordingContext {
  return ctx instanceof RecordingContext;
}

/** Where the items lie: smallest and largest corner, or null if there are none. */
export function itemBounds(items: PdfItem[]): { min: [number, number]; max: [number, number] } | null {
  let min: [number, number] = [Infinity, Infinity];
  let max: [number, number] = [-Infinity, -Infinity];
  const add = ([x, y]: [number, number]) => {
    min = [Math.min(min[0], x), Math.min(min[1], y)];
    max = [Math.max(max[0], x), Math.max(max[1], y)];
  };
  for (const item of items) {
    if (item.kind === "path") item.points.forEach(add);
    else if (item.kind === "text") add(item.at);
    else {
      add(item.at);
      add([item.at[0] + item.size[0], item.at[1] + item.size[1]]);
    }
  }
  return Number.isFinite(min[0]) ? { min, max } : null;
}

/** The items moved by (dx, dy) after scaling by `factor` about the origin. */
export function transformItems(items: PdfItem[], factor: number, dx: number, dy: number): PdfItem[] {
  const at = ([x, y]: [number, number]): [number, number] => [x * factor + dx, y * factor + dy];
  return items.map((item) => {
    if (item.kind === "path")
      return { ...item, points: item.points.map(at), stroke: item.stroke ? [item.stroke[0] * factor, item.stroke[1]] : null, dash: item.dash.map((d) => d * factor) };
    if (item.kind === "text") return { ...item, at: at(item.at), size: item.size * factor };
    return { ...item, at: at(item.at), size: [item.size[0] * factor, item.size[1] * factor] };
  });
}

/** ISO paper sizes from small to large, landscape, in millimetres. */
const ISO_LANDSCAPE: [number, number][] = [
  [297, 210],
  [420, 297],
  [594, 420],
  [841, 594],
  [1189, 841],
];
const LOOSE_MARGIN = 10;

/**
 * A page for a sheet without a frame: the smallest ISO sheet, landscape,
 * that holds the drawing at its real size with a margin; on A0 it is
 * made smaller if it is larger still.
 */
export function loosePage(items: PdfItem[]): PdfPage {
  const bounds = itemBounds(items);
  if (!bounds) return { width: 297, height: 210, items: [] };
  const size: [number, number] = [bounds.max[0] - bounds.min[0], bounds.max[1] - bounds.min[1]];
  const fits = ISO_LANDSCAPE.find(([w, h]) => size[0] + 2 * LOOSE_MARGIN <= w && size[1] + 2 * LOOSE_MARGIN <= h);
  const [width, height] = fits ?? ISO_LANDSCAPE[ISO_LANDSCAPE.length - 1]!;
  const factor = fits ? 1 : Math.min((width - 2 * LOOSE_MARGIN) / size[0], (height - 2 * LOOSE_MARGIN) / size[1]);
  const dx = (width - size[0] * factor) / 2 - bounds.min[0] * factor;
  const dy = (height - size[1] * factor) / 2 - bounds.min[1] * factor;
  return { width, height, items: transformItems(items, factor, dx, dy) };
}

/** Whether a page has something drawn beyond its paper. */
export function spillsOver(page: PdfPage): boolean {
  const bounds = itemBounds(page.items);
  return bounds !== null && (bounds.min[0] < -0.5 || bounds.min[1] < -0.5 || bounds.max[0] > page.width + 0.5 || bounds.max[1] > page.height + 0.5);
}

const escapeXml = (text: string) => text.replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;").replace(/"/g, "&quot;");
const rgb = (c: Rgb) => `rgb(${c[0]},${c[1]},${c[2]})`;
const num = (n: number) => String(Math.round(n * 1000) / 1000);

/** One page as SVG in millimetres, for printing. */
export function pageSvg(page: PdfPage): string {
  const parts: string[] = [];
  for (const item of page.items) {
    if (item.kind === "path") {
      const d = item.points.map(([x, y], i) => `${i === 0 ? "M" : "L"}${num(x)} ${num(y)}`).join("") + (item.closed ? "Z" : "");
      const stroke = item.stroke ? ` stroke="${rgb(item.stroke[1])}" stroke-width="${num(item.stroke[0])}" stroke-linecap="round" stroke-linejoin="round"` : ' stroke="none"';
      const dash = item.dash.length ? ` stroke-dasharray="${item.dash.map(num).join(" ")}"` : "";
      parts.push(`<path d="${d}" fill="${item.fill ? rgb(item.fill) : "none"}"${stroke}${dash}/>`);
    } else if (item.kind === "text") {
      const anchor = item.align === "center" ? "middle" : item.align;
      const baseline = { alphabetic: "alphabetic", middle: "central", top: "hanging", bottom: "text-after-edge" }[item.baseline];
      const turn = item.angle ? ` transform="rotate(${num((item.angle * 180) / Math.PI)} ${num(item.at[0])} ${num(item.at[1])})"` : "";
      parts.push(
        `<text x="${num(item.at[0])}" y="${num(item.at[1])}" font-size="${num(item.size)}" text-anchor="${anchor}" dominant-baseline="${baseline}" fill="${rgb(item.color)}"${item.bold ? ' font-weight="bold"' : ""}${turn}>${escapeXml(item.text)}</text>`,
      );
    } else {
      parts.push(
        `<image x="${num(item.at[0])}" y="${num(item.at[1])}" width="${num(item.size[0])}" height="${num(item.size[1])}" preserveAspectRatio="xMidYMid meet" href="data:${escapeXml(item.mime)};base64,${escapeXml(item.data)}"/>`,
      );
    }
  }
  return `<svg xmlns="http://www.w3.org/2000/svg" width="${num(page.width)}mm" height="${num(page.height)}mm" viewBox="0 0 ${num(page.width)} ${num(page.height)}" font-family="'Noto Sans', 'Segoe UI', 'Microsoft YaHei UI', sans-serif">${parts.join("")}</svg>`;
}

const PRINT_ID = "troniccad-print";

const sizeOf = (page: PdfPage) => `${num(page.width)}mm ${num(page.height)}mm`;

/** The print rules: a named page per paper size, and only the pages shown when printing. */
export function printCss(document: PdfDocument): string {
  const sizes = [...new Set(document.pages.map(sizeOf))];
  return (
    sizes.map((size, i) => `@page tronic${i} { size: ${size}; margin: 0; }`).join("\n") +
    `\n#${PRINT_ID} { display: none; }\n@media print { body > *:not(#${PRINT_ID}) { display: none !important; } #${PRINT_ID} { display: block; } .print-page { break-after: page; overflow: hidden; } }`
  );
}

/**
 * Puts the pages into the window for the print dialog, prints and clears
 * them again. The rules go in as a constructed style sheet: the content
 * security policy allows no style elements.
 */
export function printPages(document: PdfDocument, print: () => void = () => window.print()) {
  const doc = window.document;
  doc.getElementById(PRINT_ID)?.remove();
  const sizes = [...new Set(document.pages.map(sizeOf))];
  let removeRules = () => undefined as void;
  if (typeof CSSStyleSheet !== "undefined" && "replaceSync" in CSSStyleSheet.prototype && "adoptedStyleSheets" in doc) {
    const rules = new CSSStyleSheet();
    rules.replaceSync(printCss(document));
    doc.adoptedStyleSheets = [...doc.adoptedStyleSheets, rules];
    removeRules = () => {
      doc.adoptedStyleSheets = doc.adoptedStyleSheets.filter((sheet) => sheet !== rules);
    };
  }
  const container = doc.createElement("div");
  container.id = PRINT_ID;
  container.setAttribute("aria-hidden", "true");
  document.pages.forEach((page) => {
    const sheet = doc.createElement("div");
    sheet.className = "print-page";
    sheet.style.width = `${num(page.width)}mm`;
    sheet.style.height = `${num(page.height)}mm`;
    sheet.style.setProperty("page", `tronic${sizes.indexOf(sizeOf(page))}`);
    sheet.innerHTML = pageSvg(page);
    container.appendChild(sheet);
  });
  doc.body.appendChild(container);
  const clear = () => {
    container.remove();
    removeRules();
    window.removeEventListener("afterprint", clear);
  };
  window.addEventListener("afterprint", clear);
  print();
}

/** Millimetres of a point in nanometres. */
export const mm = (p: Point): [number, number] => [p.x / 1_000_000, p.y / 1_000_000];
