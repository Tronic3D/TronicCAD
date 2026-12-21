// The designer's data: what the form holds, in millimetres as typed, and what
// the backend takes, in nanometres.

import type { PadForm, PadSlot } from "../pcb/padShape";

export const NM_PER_MM = 1_000_000;

export type PadShape = "rect" | "round" | "oblong";

/** A pad as the backend stores it. */
export interface PadDef extends PadForm {
  number: string;
  at: { x: number; y: number };
  size: { x: number; y: number };
  shape: PadShape;
  drill: number | null;
  /** Makes the hole a slot. */
  slot?: PadSlot;
  plated: boolean;
}

/** One row of the pad table, as typed. */
export interface PadRow {
  number: string;
  x: string;
  y: string;
  width: string;
  height: string;
  shape: PadShape;
  /** Empty for a surface-mount pad. */
  drill: string;
}

export type TemplateKind = "chip" | "dual" | "quad" | "header" | "sot" | "tab" | "qfn" | "bga";

/** The template parameters as typed, all lengths in millimetres. */
export interface TemplateForm {
  kind: TemplateKind;
  pins: string;
  rows: string;
  pitch: string;
  span: string;
  padWidth: string;
  padHeight: string;
  drill: string;
  /** The tab of a SOT-223 and the like. */
  tabWidth: string;
  tabHeight: string;
  /** Side of the exposed pad of a QFN. */
  thermal: string;
  /** Columns of a ball grid; `rows` are its rows and `padWidth` its ball. */
  columns: string;
}

const NO_EXTRA = { tabWidth: "", tabHeight: "", thermal: "", columns: "" };

export const TEMPLATE_DEFAULTS: Record<TemplateKind, TemplateForm> = {
  chip: { kind: "chip", pins: "2", rows: "1", pitch: "1.9", span: "", padWidth: "1", padHeight: "1.3", drill: "", ...NO_EXTRA },
  dual: { kind: "dual", pins: "8", rows: "2", pitch: "1.27", span: "5.4", padWidth: "1.5", padHeight: "0.6", drill: "", ...NO_EXTRA },
  quad: { kind: "quad", pins: "32", rows: "4", pitch: "0.5", span: "6", padWidth: "1.2", padHeight: "0.3", drill: "", ...NO_EXTRA },
  header: { kind: "header", pins: "4", rows: "1", pitch: "2.54", span: "", padWidth: "1.7", padHeight: "1.7", drill: "1", ...NO_EXTRA },
  sot: { kind: "sot", pins: "3", rows: "", pitch: "0.95", span: "2.2", padWidth: "0.6", padHeight: "1", drill: "", ...NO_EXTRA },
  tab: { kind: "tab", pins: "3", rows: "", pitch: "2.3", span: "6.3", padWidth: "1", padHeight: "2", drill: "", ...NO_EXTRA, tabWidth: "3.6", tabHeight: "2" },
  qfn: { kind: "qfn", pins: "32", rows: "", pitch: "0.5", span: "4.9", padWidth: "0.8", padHeight: "0.25", drill: "", ...NO_EXTRA, thermal: "3.1" },
  bga: { kind: "bga", pins: "", rows: "8", pitch: "0.8", span: "", padWidth: "0.4", padHeight: "", drill: "", ...NO_EXTRA, columns: "8" },
};

/** Millimetres typed with a comma or a point; null if it is not a number. */
export function readMm(text: string): number | null {
  const trimmed = text.trim().replace(",", ".");
  if (trimmed === "") return null;
  const value = Number(trimmed);
  return Number.isFinite(value) ? value : null;
}

const nm = (mm: number) => Math.round(mm * NM_PER_MM);
const mmText = (value: number) => String(Math.round((value / NM_PER_MM) * 10_000) / 10_000);

/** The request for the backend's template, or the field that is wrong. */
export function templateRequest(form: TemplateForm): { ok: true; template: Record<string, unknown> } | { ok: false; field: keyof TemplateForm } {
  const number = (field: keyof TemplateForm, positive = true) => {
    const value = readMm(form[field]);
    return value === null || (positive && value <= 0) ? null : value;
  };
  const count = (field: keyof TemplateForm) => {
    const value = Number(form[field]);
    return Number.isInteger(value) && value > 0 ? value : null;
  };
  const need = <T,>(value: T | null, field: keyof TemplateForm): T => {
    if (value === null) throw field;
    return value;
  };
  try {
    switch (form.kind) {
      case "chip":
        return {
          ok: true,
          template: {
            kind: "chip",
            pitch: nm(need(number("pitch"), "pitch")),
            pad_width: nm(need(number("padWidth"), "padWidth")),
            pad_height: nm(need(number("padHeight"), "padHeight")),
          },
        };
      case "dual": {
        const drill = form.drill.trim() ? nm(need(number("drill"), "drill")) : null;
        return {
          ok: true,
          template: {
            kind: "dual",
            pins: need(count("pins"), "pins"),
            pitch: nm(need(number("pitch"), "pitch")),
            span: nm(need(number("span"), "span")),
            pad_width: nm(need(number("padWidth"), "padWidth")),
            pad_height: nm(need(number("padHeight"), "padHeight")),
            drill,
          },
        };
      }
      case "quad": {
        const pins = need(count("pins"), "pins");
        if (pins % 4 !== 0) throw "pins";
        return {
          ok: true,
          template: {
            kind: "quad",
            pins_per_side: pins / 4,
            pitch: nm(need(number("pitch"), "pitch")),
            span: nm(need(number("span"), "span")),
            pad_width: nm(need(number("padWidth"), "padWidth")),
            pad_height: nm(need(number("padHeight"), "padHeight")),
          },
        };
      }
      case "header":
        return {
          ok: true,
          template: {
            kind: "header",
            pins: need(count("pins"), "pins"),
            rows: need(count("rows"), "rows"),
            pitch: nm(need(number("pitch"), "pitch")),
            pad: nm(need(number("padWidth"), "padWidth")),
            drill: nm(need(number("drill"), "drill")),
          },
        };
      case "sot":
        return {
          ok: true,
          template: {
            kind: "sot",
            pins: need(count("pins"), "pins"),
            pitch: nm(need(number("pitch"), "pitch")),
            span: nm(need(number("span"), "span")),
            pad_width: nm(need(number("padWidth"), "padWidth")),
            pad_height: nm(need(number("padHeight"), "padHeight")),
          },
        };
      case "tab":
        return {
          ok: true,
          template: {
            kind: "tab",
            pins: need(count("pins"), "pins"),
            pitch: nm(need(number("pitch"), "pitch")),
            span: nm(need(number("span"), "span")),
            pad_width: nm(need(number("padWidth"), "padWidth")),
            pad_height: nm(need(number("padHeight"), "padHeight")),
            tab_width: nm(need(number("tabWidth"), "tabWidth")),
            tab_height: nm(need(number("tabHeight"), "tabHeight")),
          },
        };
      case "qfn": {
        const pins = need(count("pins"), "pins");
        if (pins % 4 !== 0) throw "pins";
        return {
          ok: true,
          template: {
            kind: "qfn",
            pins_per_side: pins / 4,
            pitch: nm(need(number("pitch"), "pitch")),
            span: nm(need(number("span"), "span")),
            pad_width: nm(need(number("padWidth"), "padWidth")),
            pad_height: nm(need(number("padHeight"), "padHeight")),
            thermal: nm(need(number("thermal"), "thermal")),
          },
        };
      }
      case "bga":
        return {
          ok: true,
          template: {
            kind: "bga",
            rows: need(count("rows"), "rows"),
            columns: need(count("columns"), "columns"),
            pitch: nm(need(number("pitch"), "pitch")),
            ball: nm(need(number("padWidth"), "padWidth")),
          },
        };
    }
  } catch (field) {
    return { ok: false, field: field as keyof TemplateForm };
  }
}

export function rowsFromPads(pads: PadDef[]): PadRow[] {
  return pads.map((pad) => ({
    number: pad.number,
    x: mmText(pad.at.x),
    y: mmText(pad.at.y),
    width: mmText(pad.size.x),
    height: mmText(pad.size.y),
    shape: pad.shape,
    drill: pad.drill === null ? "" : mmText(pad.drill),
  }));
}

/** The pads of the table, or the first row and field that are wrong. */
export function padsFromRows(rows: PadRow[]): { ok: true; pads: PadDef[] } | { ok: false; row: number; field: keyof PadRow } {
  const pads: PadDef[] = [];
  for (const [index, row] of rows.entries()) {
    const values: Partial<Record<keyof PadRow, number>> = {};
    for (const field of ["x", "y", "width", "height"] as const) {
      const value = readMm(row[field]);
      if (value === null || (field !== "x" && field !== "y" && value <= 0)) return { ok: false, row: index, field };
      values[field] = value;
    }
    let drill: number | null = null;
    if (row.drill.trim()) {
      const value = readMm(row.drill);
      if (value === null || value <= 0) return { ok: false, row: index, field: "drill" };
      drill = nm(value);
    }
    pads.push({
      number: row.number.trim(),
      at: { x: nm(values.x ?? 0), y: nm(values.y ?? 0) },
      size: { x: nm(values.width ?? 0), y: nm(values.height ?? 0) },
      shape: row.shape,
      drill,
      plated: true,
    });
  }
  return { ok: true, pads };
}

/** The next free pad number after the highest one in the table. */
export function nextPadNumber(rows: PadRow[]): string {
  const numbers = rows.map((row) => Number(row.number)).filter((value) => Number.isInteger(value));
  return String(numbers.length ? Math.max(...numbers) + 1 : 1);
}

/** Body colours offered, named for the translation. */
export const BODY_COLORS: Record<string, [number, number, number]> = {
  black: [32, 32, 36],
  beige: [186, 150, 96],
  blue: [36, 56, 120],
  red: [200, 40, 36],
  green: [40, 120, 60],
  silver: [190, 190, 196],
};

/** A footprint template as the backend describes it, lengths in nanometres. */
export type TemplateSpec =
  | { kind: "chip"; pitch: number; pad_width: number; pad_height: number }
  | { kind: "dual"; pins: number; pitch: number; span: number; pad_width: number; pad_height: number; drill: number | null }
  | { kind: "quad"; pins_per_side: number; pitch: number; span: number; pad_width: number; pad_height: number }
  | { kind: "header"; pins: number; rows: number; pitch: number; pad: number; drill: number }
  | { kind: "sot"; pins: number; pitch: number; span: number; pad_width: number; pad_height: number }
  | { kind: "tab"; pins: number; pitch: number; span: number; pad_width: number; pad_height: number; tab_width: number; tab_height: number }
  | { kind: "qfn"; pins_per_side: number; pitch: number; span: number; pad_width: number; pad_height: number; thermal: number }
  | { kind: "bga"; rows: number; columns: number; pitch: number; ball: number };

/** The template form filled from a template, as the user would have typed it. */
export function formFromTemplate(spec: TemplateSpec): TemplateForm {
  const base = TEMPLATE_DEFAULTS[spec.kind];
  switch (spec.kind) {
    case "chip":
      return { ...base, pitch: mmText(spec.pitch), padWidth: mmText(spec.pad_width), padHeight: mmText(spec.pad_height) };
    case "dual":
      return {
        ...base,
        pins: String(spec.pins),
        pitch: mmText(spec.pitch),
        span: mmText(spec.span),
        padWidth: mmText(spec.pad_width),
        padHeight: mmText(spec.pad_height),
        drill: spec.drill === null ? "" : mmText(spec.drill),
      };
    case "quad":
      return {
        ...base,
        pins: String(spec.pins_per_side * 4),
        pitch: mmText(spec.pitch),
        span: mmText(spec.span),
        padWidth: mmText(spec.pad_width),
        padHeight: mmText(spec.pad_height),
      };
    case "header":
      return {
        ...base,
        pins: String(spec.pins),
        rows: String(spec.rows),
        pitch: mmText(spec.pitch),
        padWidth: mmText(spec.pad),
        padHeight: mmText(spec.pad),
        drill: mmText(spec.drill),
      };
    case "sot":
      return { ...base, pins: String(spec.pins), pitch: mmText(spec.pitch), span: mmText(spec.span), padWidth: mmText(spec.pad_width), padHeight: mmText(spec.pad_height) };
    case "tab":
      return {
        ...base,
        pins: String(spec.pins),
        pitch: mmText(spec.pitch),
        span: mmText(spec.span),
        padWidth: mmText(spec.pad_width),
        padHeight: mmText(spec.pad_height),
        tabWidth: mmText(spec.tab_width),
        tabHeight: mmText(spec.tab_height),
      };
    case "qfn":
      return {
        ...base,
        pins: String(spec.pins_per_side * 4),
        pitch: mmText(spec.pitch),
        span: mmText(spec.span),
        padWidth: mmText(spec.pad_width),
        padHeight: mmText(spec.pad_height),
        thermal: mmText(spec.thermal),
      };
    case "bga":
      return { ...base, rows: String(spec.rows), columns: String(spec.columns), pitch: mmText(spec.pitch), padWidth: mmText(spec.ball) };
  }
}

/** Which fields a template kind uses, in the order of the form. */
export const TEMPLATE_FIELDS: Record<TemplateKind, (keyof TemplateForm)[]> = {
  chip: ["pitch", "padWidth", "padHeight"],
  dual: ["pins", "pitch", "span", "padWidth", "padHeight", "drill"],
  quad: ["pins", "pitch", "span", "padWidth", "padHeight"],
  header: ["pins", "rows", "pitch", "padWidth", "drill"],
  sot: ["pins", "pitch", "span", "padWidth", "padHeight"],
  tab: ["pins", "pitch", "span", "padWidth", "padHeight", "tabWidth", "tabHeight"],
  qfn: ["pins", "pitch", "span", "padWidth", "padHeight", "thermal"],
  bga: ["rows", "columns", "pitch", "padWidth"],
};

/**
 * The pin list as the designer's text field takes it: inputs and supplies
 * on the left, outputs on the right, the rest shared out.
 */
export function pinLines(pins: { number: string; name: string; kind: string }[]): string {
  let other = 0;
  return pins
    .map((pin) => {
      const name = pin.name.replace(/\s+/g, "_") || pin.number;
      let side: "left" | "right";
      if (pin.kind === "input" || pin.kind === "power_in") side = "left";
      else if (pin.kind === "output" || pin.kind === "power_out" || pin.kind === "open_collector" || pin.kind === "open_emitter") side = "right";
      else side = other++ % 2 === 0 ? "left" : "right";
      return `${pin.number} ${name} ${pin.kind} ${side}`;
    })
    .join("\n");
}

/** A page of a datasheet as the backend describes it. */
export interface PageInfo {
  number: number;
  chars: number;
  topic: "pins" | "package" | null;
  package: string | null;
}

/** The package families a datasheet draws, in the order of their pages. */
export function packageFamilies(pages: PageInfo[]): string[] {
  const families: string[] = [];
  for (const page of pages) {
    if (page.topic === "package" && page.package && !families.includes(page.package)) families.push(page.package);
  }
  return families;
}

/**
 * The pages to offer first: the first page, the pages on pins and, if the
 * datasheet draws only one package, its drawings; all within one request.
 * With several packages the user picks the drawings of theirs: a model given
 * all of them mixes up their dimensions.
 */
export function suggestPages(pages: PageInfo[], limit: number): number[] {
  const onePackage = packageFamilies(pages).length <= 1;
  const chosen: number[] = [];
  let total = 0;
  for (const page of pages) {
    const wanted = page.number === 1 || page.topic === "pins" || (page.topic === "package" && onePackage);
    if (wanted && total + page.chars <= limit) {
      chosen.push(page.number);
      total += page.chars;
    }
  }
  return chosen;
}

/** A datasheet given as a web address; it is kept as a link and not downloaded. */
export function isWebLink(value: string): boolean {
  return /^https?:\/\/\S+$/i.test(value.trim());
}
