// Drawing frame and title block as the backend describes them
// (docs/specs/drawing-frame.md), and the names of the title block fields in
// the interface's language. Pure data and helpers.
import type { TFunction } from "i18next";
import type { Point } from "./types";

export type PaperSize =
  | "a4"
  | "a3"
  | "a2"
  | "a1"
  | "a0"
  | "ansi_a"
  | "ansi_b"
  | "ansi_c"
  | "ansi_d"
  | "ansi_e"
  | "arch_a"
  | "arch_b"
  | "arch_c"
  | "arch_d"
  | "arch_e"
  | "arch_e1";

export const PAPER_SIZES: PaperSize[] = [
  "a4",
  "a3",
  "a2",
  "a1",
  "a0",
  "ansi_a",
  "ansi_b",
  "ansi_c",
  "ansi_d",
  "ansi_e",
  "arch_a",
  "arch_b",
  "arch_c",
  "arch_d",
  "arch_e",
  "arch_e1",
];

export type Orientation = "landscape" | "portrait";

export interface PaperFormat {
  size: PaperSize;
  orientation: Orientation;
}

export type TextAlign = "start" | "middle" | "end";

export interface TemplateText {
  at: Point;
  height: number;
  text: string;
  align: TextAlign;
  bold: boolean;
}

export interface TitleBlockTemplate {
  name: string;
  size: Point;
  lines: [Point, Point][];
  texts: TemplateText[];
  logo?: [Point, Point] | null;
}

export interface Logo {
  mime: string;
  data: string;
}

export interface DrawingFrame {
  format: PaperFormat;
  template: TitleBlockTemplate;
  values: Record<string, string>;
  logo?: Logo | null;
}

export interface FrameLine {
  a: Point;
  b: Point;
  width: number;
}

export interface FrameText {
  at: Point;
  height: number;
  text: string;
  align: TextAlign;
  bold: boolean;
  centered: boolean;
}

export interface FrameDrawing {
  paper: Point;
  inside: [Point, Point];
  lines: FrameLine[];
  texts: FrameText[];
  logo: [Point, Point] | null;
}

export interface SheetFrame {
  drawing: FrameDrawing;
  format: PaperFormat;
}

/** The fields of the built-in title blocks, in the order the dialog shows them. */
export const FIELDS = [
  "title",
  "subtitle",
  "number",
  "revision",
  "date",
  "owner",
  "department",
  "creator",
  "approved",
  "document_type",
  "status",
  "language",
] as const;

/** Fields ISO 7200 requires; the dialog asks for them but does not insist. */
export const REQUIRED = new Set(["owner", "number", "date", "title", "approved", "creator", "document_type"]);

/** Keys the program fills itself. */
const AUTOMATIC = new Set(["sheet", "sheets", "sheet_name"]);

/** Every field name a template's texts use as `{label.key}`, plus the automatic ones. */
const LABEL_KEYS = [...FIELDS, "sheet", "of", "sheet_name", "created_with"];

/** Fields filled from the user's details and the date when a project starts (not stored with the default frame). */
export const FROM_PROFILE = new Set(["creator", "department", "owner", "title", "date"]);

/** Variables a value may hold; the program fills them when drawing. */
export const VARIABLES = ["{project}", "{program}", "{sheet}", "{sheets}", "{sheet_name}"];

/** The names of the title block fields in the interface's language, for the backend. */
export function frameLabels(t: TFunction): Record<string, string> {
  return Object.fromEntries(LABEL_KEYS.map((key) => [key, t(`frame.fields.${key}`)]));
}

/** The value placeholders a template uses, such as `title` for `{title}`, in the order of FIELDS first. */
export function templateFields(template: TitleBlockTemplate): string[] {
  const found = new Set<string>();
  for (const text of template.texts) {
    for (const match of text.text.matchAll(/\{([a-z0-9_]+)\}/g)) {
      const key = match[1]!;
      if (!AUTOMATIC.has(key)) found.add(key);
    }
  }
  const ordered: string[] = FIELDS.filter((field) => found.has(field));
  return [...ordered, ...[...found].filter((key) => !ordered.includes(key)).sort()];
}

/** Today as ISO 8601 (YYYY-MM-DD), the date format ISO 7200 asks for. */
export function today(now = new Date()): string {
  const pad = (n: number) => String(n).padStart(2, "0");
  return `${now.getFullYear()}-${pad(now.getMonth() + 1)}-${pad(now.getDate())}`;
}
