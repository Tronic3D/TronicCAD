// Editing a title block template (stage B of docs/specs/drawing-frame.md):
// snapping, hitting and moving lines, texts and the logo area. Pure
// functions on the template; lengths in nanometres like the backend.
import type { Point } from "./types";
import type { TemplateText, TitleBlockTemplate } from "./frame";

export const MM = 1_000_000;
/** Points snap to half millimetres. */
export const SNAP = MM / 2;
/** Text heights of ISO 3098, in millimetres. */
export const TEXT_HEIGHTS = [1.8, 2.5, 3.5, 5, 7];

export type Selection = { kind: "line"; index: number } | { kind: "text"; index: number } | { kind: "logo" } | null;

export function snap(p: Point, size: Point): Point {
  const one = (v: number, max: number) => Math.min(max, Math.max(0, Math.round(v / SNAP) * SNAP));
  return { x: one(p.x, size.x), y: one(p.y, size.y) };
}

/** A line from `a` towards `b`, made level or upright when it nearly is. */
export function straighten(a: Point, b: Point): Point {
  const dx = Math.abs(b.x - a.x);
  const dy = Math.abs(b.y - a.y);
  if (dy <= dx * 0.2) return { x: b.x, y: a.y };
  if (dx <= dy * 0.2) return { x: a.x, y: b.y };
  return b;
}

function distanceToSegment(p: Point, a: Point, b: Point): number {
  const dx = b.x - a.x;
  const dy = b.y - a.y;
  const length = dx * dx + dy * dy;
  const t = length === 0 ? 0 : Math.max(0, Math.min(1, ((p.x - a.x) * dx + (p.y - a.y) * dy) / length));
  return Math.hypot(p.x - (a.x + t * dx), p.y - (a.y + t * dy));
}

/** The box a text takes, roughly: 0.6 of its height per character. */
export function textBox(text: TemplateText): { min: Point; max: Point } {
  const width = Math.max(1, text.text.length) * text.height * 0.6;
  const left = text.align === "middle" ? text.at.x - width / 2 : text.align === "end" ? text.at.x - width : text.at.x;
  return { min: { x: left, y: text.at.y - text.height * 1.2 }, max: { x: left + width, y: text.at.y + text.height * 0.3 } };
}

/** What lies under the pointer: texts before lines before the logo area. */
export function hit(template: TitleBlockTemplate, p: Point, tolerance: number): Selection {
  for (let i = template.texts.length - 1; i >= 0; i--) {
    const box = textBox(template.texts[i]!);
    if (p.x >= box.min.x && p.x <= box.max.x && p.y >= box.min.y && p.y <= box.max.y) return { kind: "text", index: i };
  }
  let best: { index: number; distance: number } | null = null;
  template.lines.forEach(([a, b], index) => {
    const distance = distanceToSegment(p, a, b);
    if (distance <= tolerance && (!best || distance < best.distance)) best = { index, distance };
  });
  if (best) return { kind: "line", index: (best as { index: number }).index };
  const logo = template.logo;
  if (logo && p.x >= logo[0].x && p.x <= logo[1].x && p.y >= logo[0].y && p.y <= logo[1].y) return { kind: "logo" };
  return null;
}

const clampMove = (points: Point[], delta: Point, size: Point): Point => {
  const xs = points.map((q) => q.x);
  const ys = points.map((q) => q.y);
  return {
    x: Math.max(-Math.min(...xs), Math.min(size.x - Math.max(...xs), delta.x)),
    y: Math.max(-Math.min(...ys), Math.min(size.y - Math.max(...ys), delta.y)),
  };
};

/** The template with the selected item moved, kept inside the block. */
export function moveSelected(template: TitleBlockTemplate, selection: Selection, delta: Point): TitleBlockTemplate {
  const add = (q: Point, d: Point) => ({ x: q.x + d.x, y: q.y + d.y });
  if (!selection) return template;
  if (selection.kind === "line") {
    const line = template.lines[selection.index];
    if (!line) return template;
    const d = clampMove(line, delta, template.size);
    return { ...template, lines: template.lines.map((l, i) => (i === selection.index ? [add(l[0], d), add(l[1], d)] : l)) };
  }
  if (selection.kind === "text") {
    const text = template.texts[selection.index];
    if (!text) return template;
    const d = clampMove([text.at], delta, template.size);
    return { ...template, texts: template.texts.map((t, i) => (i === selection.index ? { ...t, at: add(t.at, d) } : t)) };
  }
  if (!template.logo) return template;
  const d = clampMove(template.logo, delta, template.size);
  return { ...template, logo: [add(template.logo[0], d), add(template.logo[1], d)] };
}

/** The template without the selected item. */
export function removeSelected(template: TitleBlockTemplate, selection: Selection): TitleBlockTemplate {
  if (!selection) return template;
  if (selection.kind === "line") return { ...template, lines: template.lines.filter((_, i) => i !== selection.index) };
  if (selection.kind === "text") return { ...template, texts: template.texts.filter((_, i) => i !== selection.index) };
  return { ...template, logo: null };
}

/** A new block size: everything outside it is pulled in to its edge. */
export function resize(template: TitleBlockTemplate, size: Point): TitleBlockTemplate {
  const inside = (q: Point) => ({ x: Math.min(q.x, size.x), y: Math.min(q.y, size.y) });
  return {
    ...template,
    size,
    lines: template.lines.map(([a, b]) => [inside(a), inside(b)]),
    texts: template.texts.map((t) => ({ ...t, at: inside(t.at) })),
    logo: template.logo ? [inside(template.logo[0]), inside(template.logo[1])] : template.logo,
  };
}

/** Placeholders a text may use, as offered in the editor. */
export const PLACEHOLDERS = [
  "{title}",
  "{subtitle}",
  "{number}",
  "{revision}",
  "{date}",
  "{owner}",
  "{department}",
  "{creator}",
  "{approved}",
  "{document_type}",
  "{status}",
  "{language}",
  "{sheet}",
  "{sheets}",
  "{sheet_name}",
];
