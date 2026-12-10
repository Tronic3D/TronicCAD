// The dialog for the drawing frame (stage A of docs/specs/drawing-frame.md):
// paper, title block template and its values, logo, a format of its own for
// one sheet, with a preview. The template editor opens from here (stage B).
import { useEffect, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import { backend } from "../api/backend";
import { Modal } from "../components/dialogs";
import { errorMessage } from "../components/format";
import { DrawingFrame, FIELDS, FROM_PROFILE, FrameDrawing, frameLabels, Orientation, PAPER_SIZES, PaperFormat, PaperSize, REQUIRED, templateFields, TitleBlockTemplate, today, VARIABLES } from "./frame";
import { FrameLogo } from "./render";
import { logoOf } from "./sheetPages";
import { TemplateEditor } from "./TemplateEditor";

const PREVIEW_WIDTH = 360;
const PREVIEW_HEIGHT = 255;
const isIso = (size: PaperSize) => size.length === 2;

/** The frame drawn small, on white paper. */
function FramePreview(props: { drawing: FrameDrawing | null; logo: FrameLogo | null; label: string }) {
  const draw = (element: HTMLCanvasElement | null) => {
    const ctx = element?.getContext("2d");
    if (!element || !ctx) return;
    const ratio = window.devicePixelRatio || 1;
    element.width = PREVIEW_WIDTH * ratio;
    element.height = PREVIEW_HEIGHT * ratio;
    ctx.setTransform(ratio, 0, 0, ratio, 0, 0);
    ctx.fillStyle = "#2b3a40";
    ctx.fillRect(0, 0, PREVIEW_WIDTH, PREVIEW_HEIGHT);
    const drawing = props.drawing;
    if (!drawing) return;
    const scale = Math.min((PREVIEW_WIDTH - 16) / drawing.paper.x, (PREVIEW_HEIGHT - 16) / drawing.paper.y);
    const ox = (PREVIEW_WIDTH - drawing.paper.x * scale) / 2;
    const oy = (PREVIEW_HEIGHT - drawing.paper.y * scale) / 2;
    const x = (v: number) => ox + v * scale;
    const y = (v: number) => oy + v * scale;
    ctx.fillStyle = "#ffffff";
    ctx.fillRect(ox, oy, drawing.paper.x * scale, drawing.paper.y * scale);
    ctx.strokeStyle = "#000000";
    for (const line of drawing.lines) {
      ctx.lineWidth = Math.max(0.5, line.width * scale);
      ctx.beginPath();
      ctx.moveTo(x(line.a.x), y(line.a.y));
      ctx.lineTo(x(line.b.x), y(line.b.y));
      ctx.stroke();
    }
    ctx.fillStyle = "#000000";
    for (const text of drawing.texts) {
      const size = (text.height / 0.714) * scale;
      if (size < 2) continue;
      ctx.font = `${text.bold ? "bold " : ""}${size}px "Segoe UI", sans-serif`;
      ctx.textAlign = text.align === "middle" ? "center" : text.align === "end" ? "right" : "left";
      ctx.textBaseline = text.centered ? "middle" : "alphabetic";
      ctx.fillText(text.text, x(text.at.x), y(text.at.y));
    }
    const logo = props.logo;
    if (drawing.logo && logo?.image && logo.width > 0) {
      const [a, b] = drawing.logo;
      const w = (b.x - a.x) * scale;
      const h = (b.y - a.y) * scale;
      const factor = Math.min(w / logo.width, h / logo.height);
      ctx.drawImage(logo.image, x(a.x) + (w - logo.width * factor) / 2, y(a.y) + (h - logo.height * factor) / 2, logo.width * factor, logo.height * factor);
    }
  };
  return <canvas ref={draw} className="frame-preview" style={{ width: PREVIEW_WIDTH, height: PREVIEW_HEIGHT }} role="img" aria-label={props.label} data-testid="frame-preview" />;
}

function FormatFields(props: { format: PaperFormat; onChange: (format: PaperFormat) => void; prefix: string }) {
  const { t } = useTranslation();
  return (
    <div className="frame-format">
      <label className="field">
        <span>{t("frame.size")}</span>
        <select aria-label={`${props.prefix}${t("frame.size")}`} value={props.format.size} onChange={(event) => props.onChange({ ...props.format, size: event.target.value as PaperSize })}>
          {(["iso", "ansi", "arch"] as const).map((series) => (
            <optgroup key={series} label={t(`frame.series.${series}`)}>
              {PAPER_SIZES.filter((size) => (series === "iso" ? isIso(size) : size.startsWith(series))).map((size) => (
                <option key={size} value={size}>
                  {t(`frame.sizes.${size}`)}
                </option>
              ))}
            </optgroup>
          ))}
        </select>
      </label>
      <label className="field">
        <span>{t("frame.orientation")}</span>
        <select
          aria-label={`${props.prefix}${t("frame.orientation")}`}
          value={props.format.orientation}
          onChange={(event) => props.onChange({ ...props.format, orientation: event.target.value as Orientation })}
        >
          <option value="landscape">{t("frame.landscape")}</option>
          <option value="portrait">{t("frame.portrait")}</option>
        </select>
      </label>
    </div>
  );
}

/**
 * The frame of the open project, or with `forDefault` the frame new projects
 * start with (Settings > Schematic editor); there the values from the user's
 * details are left out, as they are filled for each project.
 */
export function FrameDialog(props: {
  sheet?: { id: number; name: string; format: PaperFormat | null };
  forDefault?: boolean;
  onApply: (frame: DrawingFrame | null, sheetFormat: PaperFormat | null) => Promise<void>;
  onClose: () => void;
}) {
  const forDefault = props.forDefault === true;
  const { t } = useTranslation();
  const [frame, setFrame] = useState<DrawingFrame | null>(null);
  const [existing, setExisting] = useState(false);
  const [templates, setTemplates] = useState<TitleBlockTemplate[]>([]);
  const [own, setOwn] = useState<PaperFormat | null>(props.sheet?.format ?? null);
  const [drawing, setDrawing] = useState<FrameDrawing | null>(null);
  const [logo, setLogo] = useState<FrameLogo | null>(null);
  const [problem, setProblem] = useState<string | null>(null);
  const [editing, setEditing] = useState(false);
  const [busy, setBusy] = useState(false);
  // Errors while loading are shown in the language of the moment.
  const translate = useRef(t);
  translate.current = t;

  useEffect(() => {
    let live = true;
    (async () => {
      const [stored, fallback, builtins] = await Promise.all([
        forDefault ? Promise.resolve(null) : backend.schematic.frameSettings(),
        backend.frame.defaultFrame(),
        backend.frame.templates(),
      ]);
      if (!live) return;
      setTemplates(builtins);
      if (stored) {
        setFrame(stored);
        setExisting(true);
      } else if (forDefault) {
        setExisting(fallback !== null);
        setFrame(fallback ?? (await backend.frame.create({ size: "a4", orientation: "landscape" })));
      } else {
        // A project without a frame starts from the one of the settings.
        const values = await backend.frame.profileValues();
        const base = fallback ?? (await backend.frame.create({ size: "a3", orientation: "landscape" }));
        if (live) setFrame({ ...base, values: { ...base.values, ...values, date: today() } });
      }
    })().catch((error: unknown) => setProblem(errorMessage(translate.current, error)));
    return () => {
      live = false;
    };
    // Loaded once when the dialog opens: a change of language keeps what was typed.
  }, []);

  useEffect(() => {
    if (!frame) return;
    let live = true;
    backend.frame
      .preview(frame, frameLabels(t))
      .then((found) => {
        if (live) {
          setDrawing(found);
          setProblem(null);
        }
      })
      .catch((error: unknown) => live && setProblem(errorMessage(t, error)));
    void logoOf(frame.logo).then((found) => live && setLogo(found));
    return () => {
      live = false;
    };
  }, [frame, t]);

  if (editing && frame) {
    return (
      <Modal title={t("frame.editor.title")} onEscape={() => setEditing(false)}>
        <TemplateEditor
          template={frame.template}
          onCancel={() => setEditing(false)}
          onDone={(template) => {
            setFrame({ ...frame, template });
            setEditing(false);
          }}
        />
      </Modal>
    );
  }

  const changeFormat = (format: PaperFormat) => {
    if (!frame) return;
    // A built-in block follows the series of the paper.
    const builtin = templates.find((template) => template.name === frame.template.name);
    const wanted = templates[isIso(format.size) ? 0 : 1];
    setFrame({ ...frame, format, template: builtin && wanted ? wanted : frame.template });
  };

  const chooseLogo = async () => {
    try {
      const path = await backend.pickOpenFile(t("frame.logo.filter"), ["png", "jpg", "jpeg"]);
      if (!path || !frame) return;
      setFrame({ ...frame, logo: await backend.frame.loadLogo(path) });
    } catch (error) {
      setProblem(errorMessage(t, error));
    }
  };

  const apply = async (next: DrawingFrame | null) => {
    setBusy(true);
    setProblem(null);
    try {
      await props.onApply(next, next ? own : null);
      props.onClose();
    } catch (error) {
      setProblem(errorMessage(t, error));
    } finally {
      setBusy(false);
    }
  };

  const refill = async () => {
    try {
      const values = await backend.frame.profileValues();
      if (frame) setFrame({ ...frame, values: { ...frame.values, ...values } });
    } catch (error) {
      setProblem(errorMessage(t, error));
    }
  };

  const fields = frame ? templateFields(frame.template).filter((key) => !forDefault || !FROM_PROFILE.has(key)) : [];
  const missing = frame ? fields.filter((key) => REQUIRED.has(key) && !(frame.values[key] ?? "").trim()) : [];

  return (
    <Modal title={t(forDefault ? "frame.defaultTitle" : "frame.title")} onEscape={props.onClose}>
      <div className="frame-dialog" data-testid="frame-dialog">
        {!frame ? (
          <p className="muted">{t("frame.loading")}</p>
        ) : (
          <>
            <div className="frame-columns">
              <div className="frame-settings">
                <FormatFields format={frame.format} onChange={changeFormat} prefix="" />
                <label className="field">
                  <span>{t("frame.template")}</span>
                  <select
                    value={templates.findIndex((template) => template.name === frame.template.name)}
                    onChange={(event) => {
                      const chosen = templates[Number(event.target.value)];
                      if (chosen) setFrame({ ...frame, template: chosen });
                    }}
                  >
                    {templates.map((template, index) => (
                      <option key={template.name} value={index}>
                        {t("frame.builtinTemplate", { name: template.name })}
                      </option>
                    ))}
                    {!templates.some((template) => template.name === frame.template.name) && <option value={-1}>{frame.template.name || t("frame.ownTemplate")}</option>}
                  </select>
                </label>
                <button type="button" onClick={() => setEditing(true)}>
                  {t("frame.editTemplate")}
                </button>
                {props.sheet && (
                  <>
                    <label className="check-row">
                      <input type="checkbox" checked={own !== null} onChange={(event) => setOwn(event.target.checked ? { ...frame.format } : null)} />
                      <span>{t("frame.ownFormat", { name: props.sheet.name })}</span>
                    </label>
                    {own && <FormatFields format={own} onChange={setOwn} prefix={`${props.sheet.name}: `} />}
                  </>
                )}
              </div>
              <FramePreview drawing={drawing} logo={logo} label={t("frame.preview")} />
            </div>
            <fieldset className="frame-values">
              <legend>{t("frame.values")}</legend>
              {fields.map((key) => (
                <label key={key} className="field">
                  <span>
                    {(FIELDS as readonly string[]).includes(key) ? t(`frame.fields.${key}`) : key}
                    {REQUIRED.has(key) && " *"}
                  </span>
                  <input
                    value={frame.values[key] ?? ""}
                    maxLength={200}
                    onChange={(event) => setFrame({ ...frame, values: { ...frame.values, [key]: event.target.value } })}
                  />
                </label>
              ))}
              {missing.length > 0 && !forDefault && <p className="muted hint">{t("frame.required", { fields: missing.map((key) => t(`frame.fields.${key}`)).join(", ") })}</p>}
              <p className="muted hint">{t(forDefault ? "frame.fromProfileDefault" : "frame.fromProfile")}</p>
              <p className="muted hint">{t("frame.variables", { list: VARIABLES.join(", ") })}</p>
              {!forDefault && (
                <button type="button" onClick={() => void refill()}>
                  {t("frame.refill")}
                </button>
              )}
            </fieldset>
            <div className="frame-logo">
              <span>{t("frame.logo.title")}</span>
              <button type="button" onClick={() => void chooseLogo()}>
                {t("frame.logo.choose")}
              </button>
              {frame.logo && (
                <button type="button" onClick={() => setFrame({ ...frame, logo: null })}>
                  {t("frame.logo.remove")}
                </button>
              )}
              <span className="muted hint">{t("frame.logo.hint")}</span>
            </div>
          </>
        )}
        {problem && (
          <p className="field-error" role="alert">
            {problem}
          </p>
        )}
        <div className="modal-actions">
          {existing && (
            <button type="button" disabled={busy} onClick={() => void apply(null)}>
              {t(forDefault ? "frame.noDefault" : "frame.remove")}
            </button>
          )}
          <button type="button" onClick={props.onClose}>
            {t("frame.cancel")}
          </button>
          <button type="button" className="primary" disabled={!frame || busy} onClick={() => frame && void apply(frame)}>
            {t("frame.apply")}
          </button>
        </div>
      </div>
    </Modal>
  );
}
