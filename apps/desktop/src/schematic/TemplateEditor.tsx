// The graphical editor for title block templates (stage B of
// docs/specs/drawing-frame.md): lines, texts with placeholders and the logo
// area in a block, saved with the project or as a file of its own.
import { useEffect, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import { backend } from "../api/backend";
import { errorMessage } from "../components/format";
import type { TemplateText, TitleBlockTemplate } from "./frame";
import { hit, MM, moveSelected, PLACEHOLDERS, removeSelected, resize, Selection, snap, straighten, TEXT_HEIGHTS, textBox } from "./templateEdit";
import type { Point } from "./types";

type Tool = "select" | "line" | "text" | "logo";
const TOOLS: Tool[] = ["select", "line", "text", "logo"];
const WIDTH = 640;
const HEIGHT = 220;
const MARGIN = 12;

const mmText = (nm: number) => String(Math.round(nm / 10_000) / 100);
const parseMm = (text: string) => {
  const value = Number(text.replace(",", "."));
  return Number.isFinite(value) && value > 0 && value <= 1000 ? Math.round(value * MM) : null;
};

export function TemplateEditor(props: { template: TitleBlockTemplate; onDone: (template: TitleBlockTemplate) => void; onCancel: () => void }) {
  const { t } = useTranslation();
  const [template, setTemplate] = useState(props.template);
  const [tool, setTool] = useState<Tool>("select");
  const [selection, setSelection] = useState<Selection>(null);
  const [problem, setProblem] = useState<string | null>(null);
  const [notice, setNotice] = useState<string | null>(null);
  const drag = useRef<{ start: Point; last: Point; mode: Tool; selection: Selection } | null>(null);
  const [rubber, setRubber] = useState<[Point, Point] | null>(null);
  const canvas = useRef<HTMLCanvasElement | null>(null);

  const scale = Math.min((WIDTH - 2 * MARGIN) / template.size.x, (HEIGHT - 2 * MARGIN) / template.size.y);
  const toScreen = (p: Point) => ({ x: MARGIN + p.x * scale, y: MARGIN + p.y * scale });
  const toBlock = (x: number, y: number): Point => snap({ x: (x - MARGIN) / scale, y: (y - MARGIN) / scale }, template.size);

  useEffect(() => {
    const element = canvas.current;
    const ctx = element?.getContext("2d");
    if (!element || !ctx) return;
    const ratio = window.devicePixelRatio || 1;
    element.width = WIDTH * ratio;
    element.height = HEIGHT * ratio;
    ctx.setTransform(ratio, 0, 0, ratio, 0, 0);
    ctx.fillStyle = "#ffffff";
    ctx.fillRect(0, 0, WIDTH, HEIGHT);
    const corner = toScreen({ x: 0, y: 0 });
    ctx.strokeStyle = "#9aa7ab";
    ctx.setLineDash([4, 3]);
    ctx.strokeRect(corner.x, corner.y, template.size.x * scale, template.size.y * scale);
    ctx.setLineDash([]);
    const selected = (kind: string, index?: number) => selection?.kind === kind && (index === undefined || ("index" in selection && selection.index === index));
    template.lines.forEach(([a, b], index) => {
      const [p, q] = [toScreen(a), toScreen(b)];
      ctx.strokeStyle = selected("line", index) ? "#d97706" : "#000000";
      ctx.lineWidth = selected("line", index) ? 2.5 : 1.2;
      ctx.beginPath();
      ctx.moveTo(p.x, p.y);
      ctx.lineTo(q.x, q.y);
      ctx.stroke();
    });
    template.texts.forEach((text, index) => {
      const p = toScreen(text.at);
      ctx.fillStyle = selected("text", index) ? "#d97706" : text.text.includes("{label.") ? "#556066" : "#1f4fbf";
      ctx.font = `${text.bold ? "bold " : ""}${(text.height / 0.714) * scale}px "Segoe UI", sans-serif`;
      ctx.textAlign = text.align === "middle" ? "center" : text.align === "end" ? "right" : "left";
      ctx.textBaseline = "alphabetic";
      ctx.fillText(text.text, p.x, p.y);
    });
    if (template.logo) {
      const [a, b] = template.logo.map(toScreen) as [Point, Point];
      ctx.strokeStyle = selected("logo") ? "#d97706" : "#2f855a";
      ctx.setLineDash([3, 3]);
      ctx.strokeRect(a.x, a.y, b.x - a.x, b.y - a.y);
      ctx.setLineDash([]);
      ctx.fillStyle = "#2f855a";
      ctx.font = '11px "Segoe UI", sans-serif';
      ctx.textAlign = "center";
      ctx.fillText(t("frame.editor.logoArea"), (a.x + b.x) / 2, (a.y + b.y) / 2);
    }
    if (rubber) {
      const [a, b] = rubber.map(toScreen) as [Point, Point];
      ctx.strokeStyle = "#d97706";
      ctx.lineWidth = 1;
      ctx.beginPath();
      if (tool === "logo") ctx.rect(a.x, a.y, b.x - a.x, b.y - a.y);
      else {
        ctx.moveTo(a.x, a.y);
        ctx.lineTo(b.x, b.y);
      }
      ctx.stroke();
    }
  });

  const position = (event: React.PointerEvent<HTMLCanvasElement>) => {
    const box = event.currentTarget.getBoundingClientRect();
    return toBlock(event.clientX - box.left, event.clientY - box.top);
  };

  const onDown = (event: React.PointerEvent<HTMLCanvasElement>) => {
    const p = position(event);
    event.currentTarget.setPointerCapture?.(event.pointerId);
    if (tool === "select") {
      const found = hit(template, p, 1.5 * MM);
      setSelection(found);
      drag.current = found ? { start: p, last: p, mode: "select", selection: found } : null;
    } else if (tool === "text") {
      const text: TemplateText = { at: p, height: 2.5 * MM, text: "{title}", align: "start", bold: false };
      setTemplate({ ...template, texts: [...template.texts, text] });
      setSelection({ kind: "text", index: template.texts.length });
      setTool("select");
    } else {
      drag.current = { start: p, last: p, mode: tool, selection: null };
    }
  };

  const onMove = (event: React.PointerEvent<HTMLCanvasElement>) => {
    const current = drag.current;
    if (!current) return;
    const p = position(event);
    if (current.mode === "select") {
      const delta = { x: p.x - current.last.x, y: p.y - current.last.y };
      if (delta.x !== 0 || delta.y !== 0) setTemplate((before) => moveSelected(before, current.selection, delta));
      current.last = p;
    } else {
      setRubber([current.start, current.mode === "line" ? straighten(current.start, p) : p]);
    }
  };

  const onUp = () => {
    const current = drag.current;
    drag.current = null;
    if (!current || !rubber) {
      setRubber(null);
      return;
    }
    const [a, b] = rubber;
    setRubber(null);
    if (a.x === b.x && a.y === b.y) return;
    if (current.mode === "line") {
      setTemplate({ ...template, lines: [...template.lines, [a, b]] });
      setSelection({ kind: "line", index: template.lines.length });
    } else if (current.mode === "logo") {
      const min = { x: Math.min(a.x, b.x), y: Math.min(a.y, b.y) };
      const max = { x: Math.max(a.x, b.x), y: Math.max(a.y, b.y) };
      setTemplate({ ...template, logo: [min, max] });
      setSelection({ kind: "logo" });
    }
    setTool("select");
  };

  useEffect(() => {
    const onKey = (event: KeyboardEvent) => {
      if ((event.key === "Delete" || event.key === "Backspace") && selection && !(event.target instanceof HTMLInputElement)) {
        event.preventDefault();
        setTemplate((before) => removeSelected(before, selection));
        setSelection(null);
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [selection]);

  const selectedText = selection?.kind === "text" ? template.texts[selection.index] : undefined;
  const changeText = (patch: Partial<TemplateText>) => {
    if (selection?.kind !== "text") return;
    setTemplate({ ...template, texts: template.texts.map((text, i) => (i === selection.index ? { ...text, ...patch } : text)) });
  };

  const saveFile = async () => {
    setProblem(null);
    try {
      const path = await backend.pickSaveFile(t("frame.editor.fileFilter"), "tronicframe", `${template.name || "title-block"}.tronicframe`);
      if (!path) return;
      await backend.frame.saveTemplate(path, template);
      setNotice(t("frame.editor.saved", { path }));
    } catch (error) {
      setProblem(errorMessage(t, error));
    }
  };

  const loadFile = async () => {
    setProblem(null);
    try {
      const path = await backend.pickOpenFile(t("frame.editor.fileFilter"), "tronicframe");
      if (!path) return;
      setTemplate(await backend.frame.loadTemplate(path));
      setSelection(null);
      setNotice(t("frame.editor.loaded"));
    } catch (error) {
      setProblem(errorMessage(t, error));
    }
  };

  return (
    <section className="template-editor" aria-label={t("frame.editor.title")} data-testid="template-editor">
      <h3>{t("frame.editor.title")}</h3>
      <p className="muted hint">{t("frame.editor.hint")}</p>
      <div className="template-toolbar" role="toolbar" aria-label={t("frame.editor.tools")}>
        {TOOLS.map((name) => (
          <button key={name} type="button" aria-pressed={tool === name} className={tool === name ? "primary" : undefined} onClick={() => setTool(name)}>
            {t(`frame.editor.tool.${name}`)}
          </button>
        ))}
        <button type="button" disabled={!selection} onClick={() => (setTemplate(removeSelected(template, selection)), setSelection(null))}>
          {t("frame.editor.remove")}
        </button>
      </div>
      <canvas
        ref={canvas}
        className="template-canvas"
        style={{ width: WIDTH, height: HEIGHT }}
        role="img"
        aria-label={t("frame.editor.canvas")}
        data-testid="template-canvas"
        onPointerDown={onDown}
        onPointerMove={onMove}
        onPointerUp={onUp}
      />
      <div className="template-fields">
        <label className="field">
          <span>{t("frame.editor.name")}</span>
          <input value={template.name} maxLength={80} onChange={(event) => setTemplate({ ...template, name: event.target.value })} />
        </label>
        <label className="field">
          <span>{t("frame.editor.width")}</span>
          <input
            defaultValue={mmText(template.size.x)}
            inputMode="decimal"
            onBlur={(event) => {
              const value = parseMm(event.target.value);
              if (value) setTemplate(resize(template, { x: value, y: template.size.y }));
            }}
          />
        </label>
        <label className="field">
          <span>{t("frame.editor.height")}</span>
          <input
            defaultValue={mmText(template.size.y)}
            inputMode="decimal"
            onBlur={(event) => {
              const value = parseMm(event.target.value);
              if (value) setTemplate(resize(template, { x: template.size.x, y: value }));
            }}
          />
        </label>
      </div>
      {selectedText && (
        <div className="template-fields" data-testid="template-text">
          <label className="field">
            <span>{t("frame.editor.text")}</span>
            <input value={selectedText.text} maxLength={200} onChange={(event) => changeText({ text: event.target.value })} />
          </label>
          <label className="field">
            <span>{t("frame.editor.placeholder")}</span>
            <select value="" onChange={(event) => event.target.value && changeText({ text: event.target.value })}>
              <option value="">–</option>
              {PLACEHOLDERS.map((placeholder) => (
                <option key={placeholder} value={placeholder}>
                  {placeholder}
                </option>
              ))}
            </select>
          </label>
          <label className="field">
            <span>{t("frame.editor.textHeight")}</span>
            <select value={String(selectedText.height / MM)} onChange={(event) => changeText({ height: Math.round(Number(event.target.value) * MM) })}>
              {TEXT_HEIGHTS.map((height) => (
                <option key={height} value={String(height)}>
                  {height} mm
                </option>
              ))}
            </select>
          </label>
          <label className="field">
            <span>{t("frame.editor.align")}</span>
            <select value={selectedText.align} onChange={(event) => changeText({ align: event.target.value as TemplateText["align"] })}>
              {(["start", "middle", "end"] as const).map((align) => (
                <option key={align} value={align}>
                  {t(`frame.editor.aligns.${align}`)}
                </option>
              ))}
            </select>
          </label>
          <label className="check-row">
            <input type="checkbox" checked={selectedText.bold} onChange={(event) => changeText({ bold: event.target.checked })} />
            <span>{t("frame.editor.bold")}</span>
          </label>
          <p className="muted hint">{t("frame.editor.textBox", { width: mmText(textBox(selectedText).max.x - textBox(selectedText).min.x) })}</p>
        </div>
      )}
      {notice && <p className="muted hint" role="status">{notice}</p>}
      {problem && (
        <p className="field-error" role="alert">
          {problem}
        </p>
      )}
      <div className="modal-actions">
        <button type="button" onClick={() => void loadFile()}>
          {t("frame.editor.load")}
        </button>
        <button type="button" onClick={() => void saveFile()}>
          {t("frame.editor.save")}
        </button>
        <button type="button" onClick={props.onCancel}>
          {t("frame.cancel")}
        </button>
        <button type="button" className="primary" onClick={() => props.onDone(template)}>
          {t("frame.editor.done")}
        </button>
      </div>
    </section>
  );
}
