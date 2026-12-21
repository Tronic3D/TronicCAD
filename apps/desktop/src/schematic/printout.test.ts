import { describe, expect, it, vi } from "vitest";
import { frameLabels, templateFields, today, TitleBlockTemplate } from "./frame";
import { itemBounds, loosePage, pageSvg, parseColor, PdfItem, printCss, printPages, RecordingContext, spillsOver } from "./printout";
import { drawScene, Overlay } from "./render";
import { hit, moveSelected, removeSelected, resize, snap, straighten } from "./templateEdit";
import { SchematicView } from "./types";

const MM = 1_000_000;

describe("the recording context", () => {
  it("records lines, shapes and text in page units through the transform", () => {
    const ctx = new RecordingContext();
    ctx.setTransform(2, 0, 0, 2, 10, 20);
    ctx.strokeStyle = "#ff0000";
    ctx.lineWidth = 0.5;
    ctx.beginPath();
    ctx.moveTo(0, 0);
    ctx.lineTo(5, 0);
    ctx.stroke();
    ctx.fillStyle = "rgb(0 128 0 / 50%)";
    ctx.globalAlpha = 0.5;
    ctx.fillRect(0, 0, 1, 1);
    ctx.globalAlpha = 1;
    ctx.font = "bold 3px sans-serif";
    ctx.textAlign = "center";
    ctx.textBaseline = "middle";
    ctx.save();
    ctx.translate(1, 1);
    ctx.rotate(-Math.PI / 2);
    ctx.fillText("R1", 0, 0);
    ctx.restore();
    ctx.fillText("   ", 0, 0);
    const [line, square, text] = ctx.items as [PdfItem, PdfItem, PdfItem];
    expect(ctx.items).toHaveLength(3);
    expect(line).toEqual({ kind: "path", points: [[10, 20], [20, 20]], closed: false, stroke: [1, [255, 0, 0]], fill: null, dash: [] });
    // Half transparent green on white paper.
    expect(square.kind === "path" && square.fill).toEqual([128, 192, 128]);
    expect(text.kind === "text" && [text.at, text.size, text.bold, text.align, text.baseline]).toEqual([[12, 22], 6, true, "center", "middle"]);
    expect(text.kind === "text" && text.angle).toBeCloseTo(-Math.PI / 2);
  });

  it("turns arcs into lines and keeps a full circle closed in shape", () => {
    const ctx = new RecordingContext();
    ctx.beginPath();
    ctx.arc(0, 0, 1, 0, Math.PI * 2);
    ctx.fill();
    const circle = ctx.items[0]!;
    expect(circle.kind).toBe("path");
    if (circle.kind !== "path") return;
    expect(circle.points.length).toBeGreaterThan(30);
    for (const [x, y] of circle.points) expect(Math.hypot(x, y)).toBeCloseTo(1);
  });

  it("reads the colours the drawing code uses", () => {
    expect(parseColor("#0f1a1f")).toEqual([15, 26, 31]);
    expect(parseColor("#fff")).toEqual([255, 255, 255]);
    expect(parseColor("rgb(53 198 168 / 12%)")).toEqual([53, 198, 168]);
    expect(parseColor("rgba(1, 2, 3, 0.5)")).toEqual([1, 2, 3]);
    expect(parseColor("nonsense")).toEqual([0, 0, 0]);
  });
});

const sheet = (components = 0): SchematicView => ({
  sheets: [{ id: 1, name: "1", parent: null, depth: 0 }],
  sheet: { id: 1, name: "1", parent: null, components: [], wires: Array.from({ length: components }, (_, i) => ({ id: i + 10, a: { x: 0, y: i * 2_540_000 }, b: { x: 25_400_000, y: i * 2_540_000 } })), buses: [], labels: [], no_connects: [], junctions: [], instances: [] },
  junctions: [],
  cross_references: [],
  symbols: {},
  parts: [],
  can_undo: false,
  can_redo: false,
  dirty: false,
});

const NOTHING: Overlay = { selection: new Set(), highlight: null, violations: [], moveDelta: null, routing: null, ghost: null, box: null, cursor: null, textDrag: null };

describe("a sheet on paper", () => {
  it("is drawn in millimetres with its frame, in dark colours and without the grid", () => {
    const ctx = new RecordingContext();
    const frame = {
      paper: { x: 297 * MM, y: 210 * MM },
      inside: [{ x: 20 * MM, y: 10 * MM }, { x: 287 * MM, y: 200 * MM }] as [{ x: number; y: number }, { x: number; y: number }],
      lines: [{ a: { x: 20 * MM, y: 10 * MM }, b: { x: 287 * MM, y: 10 * MM }, width: 700_000 }],
      texts: [{ at: { x: 200 * MM, y: 190 * MM }, height: 3_500_000, text: "Netzteil", align: "start" as const, bold: true, centered: false }],
      logo: null,
    };
    drawScene(ctx as unknown as CanvasRenderingContext2D, 297, 210, 1, { scale: 1.27, ox: 0, oy: 0 }, sheet(1), NOTHING, { paper: true, frame });
    const frameLine = ctx.items.find((item) => item.kind === "path" && item.points[1]?.[0] === 287);
    expect(frameLine?.kind === "path" && frameLine.points).toEqual([[20, 10], [287, 10]]);
    expect(frameLine?.kind === "path" && frameLine.stroke?.[0]).toBeCloseTo(0.7);
    expect(frameLine?.kind === "path" && frameLine.stroke?.[1]).toEqual([0, 0, 0]);
    const title = ctx.items.find((item) => item.kind === "text" && item.text === "Netzteil");
    // 3.5 mm capitals: a font of 3.5 / 0.714 mm.
    expect(title).toMatchObject({ at: [200, 190], bold: true });
    expect(title?.kind === "text" && title.size).toBeCloseTo(3.5 / 0.714);
    // The wire in its paper colour, 25.4 mm long; no grid dots, no background.
    const wire = ctx.items.find((item) => item.kind === "path" && item.stroke?.[1].join() === "0,102,79");
    expect(wire).toMatchObject({ points: [[0, 0], [25.4, 0]] });
    expect(ctx.items.filter((item) => item.kind === "path" && item.fill !== null)).toHaveLength(0);
  });

  it("without a frame goes on the smallest ISO sheet it fits, centred", () => {
    const items: PdfItem[] = [{ kind: "path", points: [[0, 0], [380, 250]], closed: false, stroke: [0.2, [0, 0, 0]], fill: null, dash: [] }];
    const page = loosePage(items);
    // 380 × 250 mm and 10 mm on each side fit A3.
    expect([page.width, page.height]).toEqual([420, 297]);
    expect(itemBounds(page.items)).toEqual({ min: [20, 23.5], max: [400, 273.5] });
    // Too large even for A0: made smaller.
    const huge = loosePage([{ ...items[0]!, points: [[0, 0], [2000, 100]] } as PdfItem]);
    expect([huge.width, huge.height]).toEqual([1189, 841]);
    expect(itemBounds(huge.items)!.max[0] - itemBounds(huge.items)!.min[0]).toBeCloseTo(1169);
    expect(spillsOver(huge)).toBe(false);
    expect(spillsOver({ width: 100, height: 100, items })).toBe(true);
  });

  it("becomes SVG for printing and goes to the print dialog", () => {
    const page = {
      width: 297,
      height: 210,
      items: [
        { kind: "text", at: [10, 20], size: 5, text: "<R1>", bold: false, color: [0, 0, 0], align: "center", baseline: "middle", angle: 0 },
        { kind: "path", points: [[0, 0], [10, 0]], closed: false, stroke: [0.35, [0, 0, 0]], fill: null, dash: [1, 1] },
      ] as PdfItem[],
    };
    const svg = pageSvg(page);
    expect(svg).toContain('viewBox="0 0 297 210"');
    expect(svg).toContain("&lt;R1&gt;");
    expect(svg).toContain('text-anchor="middle"');
    expect(svg).toContain('stroke-dasharray="1 1"');
    const print = vi.fn(() => {
      expect(document.querySelectorAll("#troniccad-print .print-page")).toHaveLength(2);
    });
    const css = printCss({ title: "Plan", pages: [page, { ...page, width: 420, height: 297 }], bookmarks: [] });
    expect(css).toContain("@page tronic0 { size: 297mm 210mm; margin: 0; }");
    expect(css).toContain("@page tronic1 { size: 420mm 297mm; margin: 0; }");
    printPages({ title: "Plan", pages: [page, page], bookmarks: [] }, print);
    expect(print).toHaveBeenCalled();
    window.dispatchEvent(new Event("afterprint"));
    expect(document.getElementById("troniccad-print")).toBeNull();
  });
});

const block = (): TitleBlockTemplate => ({
  name: "Test",
  size: { x: 100 * MM, y: 30 * MM },
  lines: [[{ x: 0, y: 10 * MM }, { x: 100 * MM, y: 10 * MM }]],
  texts: [{ at: { x: 2 * MM, y: 20 * MM }, height: 2.5 * MM, text: "{title} {label.title} {sheet}", align: "start", bold: false }],
  logo: [{ x: 60 * MM, y: 12 * MM }, { x: 98 * MM, y: 28 * MM }],
});

describe("the title block editor", () => {
  it("snaps to half millimetres inside the block and straightens nearly level lines", () => {
    expect(snap({ x: 1_240_000, y: -5 }, { x: 10 * MM, y: 10 * MM })).toEqual({ x: 1_000_000, y: 0 });
    expect(snap({ x: 20 * MM, y: 3 * MM }, { x: 10 * MM, y: 10 * MM })).toEqual({ x: 10 * MM, y: 3 * MM });
    expect(straighten({ x: 0, y: 0 }, { x: 10, y: 1 })).toEqual({ x: 10, y: 0 });
    expect(straighten({ x: 0, y: 0 }, { x: 1, y: 10 })).toEqual({ x: 0, y: 10 });
    expect(straighten({ x: 0, y: 0 }, { x: 10, y: 10 })).toEqual({ x: 10, y: 10 });
  });

  it("hits texts, lines and the logo area, moves them inside the block and removes them", () => {
    const template = block();
    expect(hit(template, { x: 50 * MM, y: 10.5 * MM }, MM)).toEqual({ kind: "line", index: 0 });
    expect(hit(template, { x: 3 * MM, y: 19 * MM }, MM)).toEqual({ kind: "text", index: 0 });
    expect(hit(template, { x: 80 * MM, y: 20 * MM }, MM)).toEqual({ kind: "logo" });
    expect(hit(template, { x: 40 * MM, y: 28 * MM }, MM)).toBeNull();
    // Moved down by 50 mm, the line stops at the bottom edge.
    const moved = moveSelected(template, { kind: "line", index: 0 }, { x: 0, y: 50 * MM });
    expect(moved.lines[0]![0].y).toBe(30 * MM);
    expect(removeSelected(template, { kind: "text", index: 0 }).texts).toHaveLength(0);
    expect(removeSelected(template, { kind: "logo" }).logo).toBeNull();
    const smaller = resize(template, { x: 50 * MM, y: 30 * MM });
    expect(smaller.lines[0]![1].x).toBe(50 * MM);
    expect(smaller.logo![1].x).toBe(50 * MM);
  });

  it("finds the fields a template asks for, without the automatic ones", () => {
    const template = block();
    template.texts.push({ at: { x: 0, y: 0 }, height: MM, text: "{owner}{custom_field}", align: "start", bold: false });
    expect(templateFields(template)).toEqual(["title", "owner", "custom_field"]);
    expect(today(new Date(2026, 10, 30))).toBe("2026-11-30");
    const labels = frameLabels(((key: string) => `t:${key}`) as never);
    expect(labels.title).toBe("t:frame.fields.title");
    expect(labels.of).toBe("t:frame.fields.of");
  });
});
