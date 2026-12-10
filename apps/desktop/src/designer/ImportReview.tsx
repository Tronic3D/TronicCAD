import { useEffect, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import { backend, ColoredMesh, Density, PackagePreview } from "../api/backend";
import { errorMessage } from "../components/format";
import { FootprintPreview, SymbolPreview } from "../components/Preview";
import { SymbolDef } from "../schematic/types";
import { PadDef, templateRequest } from "./model";
import { pinoutSymbol } from "./pinouts";
import { PRESETS } from "./presets";
import { CandidateDimensions, complete, dimensionsFor, disorderedRows, familyOf, OPTIONAL, parseMm, toMm } from "./dimensions";
import { projectMeshes } from "./packageView";
import { bodyFor, Candidate, checkedCount, footprintShape, withoutEntries } from "./review";

const PAD = "#d4b45a";
const BODY_TOP = "#3a4146";
const BODY_LEFT = "#24292d";
const BODY_RIGHT = "#2e3439";

/** The pads of an entry's footprint, made from its package preset. */
export async function padsOf(candidate: Candidate): Promise<PadDef[] | null> {
  const preset = PRESETS.find((entry) => entry.name === candidate.preset);
  if (!preset) return null;
  const request = templateRequest(preset.template);
  if (!request.ok) return null;
  return backend.designer.template(request.template);
}

/** The footprint and body an entry's dimension table gives, or why it gives none. */
export async function previewOf(candidate: Candidate): Promise<PackagePreview> {
  const dimensions = candidate.dimensions;
  if (!dimensions) throw new Error("no dimensions");
  return backend.designer.packagePreview(familyOf(candidate.pinout), candidate.pinout.pins.length, dimensions.rows, dimensions.density);
}

/** The package as the backend builds it, turned by dragging. */
function PackagePicture(props: { meshes: ColoredMesh[]; label: string }) {
  const width = 150;
  const height = 110;
  const [turn, setTurn] = useState({ yaw: -0.6, pitch: 0.95 });
  const drag = useRef<{ x: number; y: number; yaw: number; pitch: number } | null>(null);
  const draw = (element: HTMLCanvasElement | null) => {
    const ctx = element?.getContext("2d");
    if (!element || !ctx) return;
    const ratio = window.devicePixelRatio || 1;
    element.width = width * ratio;
    element.height = height * ratio;
    ctx.setTransform(ratio, 0, 0, ratio, 0, 0);
    ctx.fillStyle = "#16181d";
    ctx.fillRect(0, 0, width, height);
    for (const face of projectMeshes(props.meshes, turn.yaw, turn.pitch, width, height)) {
      ctx.fillStyle = face.color;
      ctx.strokeStyle = face.color;
      ctx.lineWidth = 0.5;
      ctx.beginPath();
      face.points.forEach(([x, y], i) => (i === 0 ? ctx.moveTo(x, y) : ctx.lineTo(x, y)));
      ctx.closePath();
      ctx.fill();
      ctx.stroke();
    }
  };
  return (
    <canvas
      ref={draw}
      className="part-preview package-picture"
      style={{ width, height }}
      role="img"
      aria-label={props.label}
      data-testid="package-3d"
      onPointerDown={(event) => {
        drag.current = { x: event.clientX, y: event.clientY, ...turn };
        event.currentTarget.setPointerCapture?.(event.pointerId);
      }}
      onPointerMove={(event) => {
        const start = drag.current;
        if (!start) return;
        setTurn({
          yaw: start.yaw + (event.clientX - start.x) * 0.02,
          pitch: Math.min(Math.PI / 2, Math.max(0, start.pitch + (event.clientY - start.y) * 0.02)),
        });
      }}
      onPointerUp={() => (drag.current = null)}
    />
  );
}

const DENSITIES: Density[] = ["most", "nominal", "least"];

/** The dimension table of an entry: values in millimetres, editable, with the room for the pads. */
function DimensionsEditor(props: { candidate: Candidate; error: string | null; onChange: (dimensions: CandidateDimensions) => void }) {
  const { t } = useTranslation();
  const dimensions = props.candidate.dimensions!;
  const [texts, setTexts] = useState<Record<string, string>>({});
  const wrong = new Set(disorderedRows(dimensions.rows));
  const missing = new Set(
    dimensions.rows.filter((row) => !OPTIONAL.has(row.symbol) && row.min === null && row.nom === null && row.max === null).map((row) => row.symbol),
  );
  const set = (symbol: string, column: "min" | "nom" | "max", text: string) => {
    const key = `${symbol}.${column}`;
    setTexts((known) => ({ ...known, [key]: text }));
    const value = parseMm(text);
    if (value === "invalid") return;
    props.onChange({ ...dimensions, rows: dimensions.rows.map((row) => (row.symbol === symbol ? { ...row, [column]: value } : row)) });
  };
  const source = dimensions.source;
  return (
    <details className="review-dimensions" open data-testid="review-dimensions">
      <summary>{t("designer.dimensions.title")}</summary>
      <p className="muted hint">
        {source
          ? t("designer.dimensions.source", { page: source.page, title: source.title || "–", interpolation: { escapeValue: false } })
          : t("designer.dimensions.typed")}
        {source?.inches && <> · {t("designer.dimensions.inches")}</>}
      </p>
      {source?.unitAssumed && <p className="sim-warning">{t("designer.dimensions.unitAssumed")}</p>}
      <table className="dimension-table">
        <thead>
          <tr>
            <th scope="col">{t("designer.dimensions.symbol")}</th>
            <th scope="col">{t("designer.dimensions.min")}</th>
            <th scope="col">{t("designer.dimensions.nom")}</th>
            <th scope="col">{t("designer.dimensions.max")}</th>
          </tr>
        </thead>
        <tbody>
          {dimensions.rows.map((row) => (
            <tr key={row.symbol} className={wrong.has(row.symbol) || missing.has(row.symbol) ? "dimension-wrong" : undefined}>
              <th scope="row" title={t(`designer.dimensions.meaning.${row.symbol}`)}>
                {row.symbol}
              </th>
              {(["min", "nom", "max"] as const).map((column) => {
                const key = `${row.symbol}.${column}`;
                const text = texts[key] ?? toMm(row[column]);
                return (
                  <td key={column}>
                    <input
                      value={text}
                      inputMode="decimal"
                      maxLength={10}
                      aria-label={t("designer.dimensions.cell", { symbol: row.symbol, column: t(`designer.dimensions.${column}`) })}
                      aria-invalid={parseMm(text) === "invalid" || wrong.has(row.symbol) || missing.has(row.symbol)}
                      onChange={(event) => set(row.symbol, column, event.target.value)}
                    />
                  </td>
                );
              })}
            </tr>
          ))}
        </tbody>
      </table>
      <label className="field">
        <span>{t("designer.dimensions.density")}</span>
        <select value={dimensions.density} onChange={(event) => props.onChange({ ...dimensions, density: event.target.value as Density })}>
          {DENSITIES.map((density) => (
            <option key={density} value={density}>
              {t(`designer.dimensions.densities.${density}`)}
            </option>
          ))}
        </select>
      </label>
      {props.error && (
        <p className="field-error" role="alert">
          {props.error}
        </p>
      )}
      <p className="muted hint">{t("designer.dimensions.hint")}</p>
    </details>
  );
}

/** A small 3D picture of the part: the body over its pads, seen from above at an angle. */
function BodyPicture(props: { pads: PadDef[]; candidate: Candidate; label: string }) {
  const width = 150;
  const height = 110;
  const draw = (element: HTMLCanvasElement | null) => {
    const ctx = element?.getContext("2d");
    if (!element || !ctx) return;
    const ratio = window.devicePixelRatio || 1;
    element.width = width * ratio;
    element.height = height * ratio;
    ctx.setTransform(ratio, 0, 0, ratio, 0, 0);
    ctx.fillStyle = "#16181d";
    ctx.fillRect(0, 0, width, height);
    const body = bodyFor(props.pads, props.candidate.pinout.arrangement);
    const xs = props.pads.flatMap((pad) => [Math.abs(pad.at.x) + pad.size.x / 2]);
    const ys = props.pads.flatMap((pad) => [Math.abs(pad.at.y) + pad.size.y / 2]);
    const reach = Math.max(...xs, ...ys, body.width / 2, body.length / 2, 1);
    const scale = (Math.min(width, height) * 0.42) / reach;
    // Isometric: x to the lower right, y to the lower left, z up.
    const p = (x: number, y: number, z: number) => [width / 2 + (x - y) * 0.87 * scale, height / 2 + 8 + (x + y) * 0.5 * scale - z * scale];
    const face = (points: number[][], color: string) => {
      ctx.fillStyle = color;
      ctx.beginPath();
      points.forEach(([x, y], i) => (i === 0 ? ctx.moveTo(x!, y!) : ctx.lineTo(x!, y!)));
      ctx.closePath();
      ctx.fill();
    };
    for (const pad of props.pads) {
      const [x0, x1, y0, y1] = [pad.at.x - pad.size.x / 2, pad.at.x + pad.size.x / 2, pad.at.y - pad.size.y / 2, pad.at.y + pad.size.y / 2];
      face([p(x0, y0, 0), p(x1, y0, 0), p(x1, y1, 0), p(x0, y1, 0)], PAD);
    }
    const [w, l, h] = [body.width / 2, body.length / 2, body.height];
    face([p(-w, l, 0), p(w, l, 0), p(w, l, h), p(-w, l, h)], BODY_LEFT);
    face([p(w, -l, 0), p(w, l, 0), p(w, l, h), p(w, -l, h)], BODY_RIGHT);
    face([p(-w, -l, h), p(w, -l, h), p(w, l, h), p(-w, l, h)], BODY_TOP);
    // Pin 1 as a dot on top, at its corner.
    const first = props.pads.find((pad) => pad.number === "1" || pad.number === "A1");
    if (first) {
      const [cx, cy] = p(Math.sign(first.at.x || -1) * w * 0.7, Math.sign(first.at.y || -1) * l * 0.7, h);
      ctx.fillStyle = "#c8cdd0";
      ctx.beginPath();
      ctx.arc(cx!, cy!, 2.2, 0, Math.PI * 2);
      ctx.fill();
    }
  };
  return <canvas ref={draw} className="part-preview" style={{ width, height }} role="img" aria-label={props.label} data-testid="body-preview" />;
}

/**
 * The parts read from a datasheet, to check one by one: each with its symbol,
 * footprint and body as small pictures. Only checked parts go into the
 * library; an entry can be loaded into the designer to change it first.
 */
export function ImportReview(props: {
  list: Candidate[];
  busy: boolean;
  onChange: (list: Candidate[] | null) => void;
  onEdit: (candidate: Candidate) => void;
  onSave: (checked: Candidate[]) => void;
  onDiscard: () => void;
}) {
  const { t } = useTranslation();
  const [pads, setPads] = useState<Record<string, PadDef[] | null>>({});
  useEffect(() => {
    for (const candidate of props.list) {
      if (candidate.key in pads) continue;
      padsOf(candidate)
        .then((found) => setPads((known) => ({ ...known, [candidate.key]: found })))
        .catch(() => setPads((known) => ({ ...known, [candidate.key]: null })));
    }
  }, [props.list, pads]);

  // Footprint and body from each entry's table, made again when the table changes.
  const [previews, setPreviews] = useState<Record<string, { rows: string; preview: PackagePreview | null; error: string | null }>>({});
  useEffect(() => {
    for (const candidate of props.list) {
      const dimensions = candidate.dimensions;
      if (!dimensions) continue;
      const rows = JSON.stringify([dimensions.rows, dimensions.density]);
      if (previews[candidate.key]?.rows === rows) continue;
      if (!complete(dimensions) || disorderedRows(dimensions.rows).length > 0) {
        setPreviews((known) => ({ ...known, [candidate.key]: { rows, preview: null, error: t("designer.dimensions.incomplete") } }));
        continue;
      }
      setPreviews((known) => ({ ...known, [candidate.key]: { rows, preview: known[candidate.key]?.preview ?? null, error: null } }));
      previewOf(candidate)
        .then((preview) => setPreviews((known) => (known[candidate.key]?.rows === rows ? { ...known, [candidate.key]: { rows, preview, error: null } } : known)))
        .catch((error: unknown) =>
          setPreviews((known) =>
            known[candidate.key]?.rows === rows ? { ...known, [candidate.key]: { rows, preview: null, error: errorMessage(t, error) } } : known,
          ),
        );
    }
  }, [props.list, previews, t]);

  const update = (key: string, patch: Partial<Candidate>) => props.onChange(props.list.map((entry) => (entry.key === key ? { ...entry, ...patch } : entry)));
  const checked = checkedCount(props.list);

  return (
    <section className="import-review" aria-label={t("designer.review.title")} data-testid="import-review">
      <h3>{t("designer.review.title")}</h3>
      <p className="muted hint">{t("designer.review.hint")}</p>
      <ol className="review-list">
        {props.list.map((candidate) => {
          const symbol = { ...pinoutSymbol(candidate.pinout), id: candidate.key, name: candidate.name } as unknown as SymbolDef;
          const preview = candidate.dimensions ? previews[candidate.key] : undefined;
          const found = preview?.preview ? preview.preview.pattern.pads : pads[candidate.key];
          // With a table, its footprint is taken, and only once it works.
          const usable = candidate.dimensions ? Boolean(preview?.preview) : Boolean(candidate.preset);
          return (
            <li key={candidate.key} className={`review-entry review-${candidate.status}`} data-testid="review-entry">
              <div className="review-head">
                <label className="field review-name">
                  <span>{t("designer.review.name")}</span>
                  <input
                    value={candidate.name}
                    maxLength={80}
                    onChange={(event) => update(candidate.key, { name: event.target.value, status: candidate.status === "checked" ? "open" : candidate.status })}
                  />
                </label>
                <span className={`review-status status-${candidate.status}`}>{t(`designer.review.status.${candidate.status}`)}</span>
              </div>
              <p className="muted hint">
                {t("designer.review.packages", { titles: candidate.titles.join(" · "), pages: candidate.pages.join(", ") })} ·{" "}
                {candidate.preset ? t("designer.pinouts.footprint", { name: candidate.preset }) : t("designer.pinouts.noFootprint")}
                {candidate.titles.length > 1 && <> · {t("designer.review.merged", { count: candidate.titles.length })}</>}
              </p>
              <div className="review-pictures">
                <SymbolPreview symbol={symbol} label={t("designer.review.symbolOf", { name: candidate.name })} width={150} height={110} />
                {found ? (
                  <>
                    <FootprintPreview footprint={footprintShape(candidate.name, found)} label={t("designer.review.footprintOf", { name: candidate.name })} width={150} height={110} />
                    {preview?.preview ? (
                      <PackagePicture meshes={preview.preview.meshes} label={t("designer.review.bodyOf", { name: candidate.name })} />
                    ) : (
                      <BodyPicture pads={found} candidate={candidate} label={t("designer.review.bodyOf", { name: candidate.name })} />
                    )}
                  </>
                ) : (
                  <p className="muted review-missing">{found === null ? t("designer.pinouts.noFootprint") : t("designer.review.loading")}</p>
                )}
              </div>
              {candidate.dimensions ? (
                <DimensionsEditor
                  candidate={candidate}
                  error={preview?.error ?? null}
                  onChange={(dimensions) => update(candidate.key, { dimensions, status: "open" })}
                />
              ) : (
                <p className="muted hint">
                  {t("designer.dimensions.none")}{" "}
                  <button type="button" className="link-button" onClick={() => update(candidate.key, { dimensions: dimensionsFor(candidate.pinout, null), status: "open" })}>
                    {t("designer.dimensions.enter")}
                  </button>
                </p>
              )}
              <details>
                <summary>{t("designer.review.pins", { count: candidate.pinout.pins.length })}</summary>
                <p className="muted hint pinout-pins">{candidate.pinout.pins.map((pin) => `${pin.number} ${pin.name}`).join(" · ")}</p>
              </details>
              <div className="review-actions">
                  <label className="check-row">
                    <input
                      type="checkbox"
                      checked={candidate.status === "checked"}
                      disabled={!usable || candidate.name.trim() === ""}
                      onChange={(event) => update(candidate.key, { status: event.target.checked ? "checked" : "open" })}
                    />
                    <span>{t("designer.review.checked")}</span>
                  </label>
                  <button type="button" onClick={() => props.onEdit(candidate)}>
                    {t("designer.review.edit")}
                  </button>
                  <button type="button" onClick={() => props.onChange(withoutEntries(props.list, [candidate.key]))}>
                    {t("designer.review.remove")}
                  </button>
                </div>
            </li>
          );
        })}
      </ol>
      <p className="muted hint">{t("designer.pinouts.check")}</p>
      <div className="modal-actions">
        <button type="button" onClick={props.onDiscard}>
          {t("designer.review.discard")}
        </button>
        <button type="button" className="primary" disabled={checked === 0 || props.busy} onClick={() => props.onSave(props.list.filter((entry) => entry.status === "checked"))}>
          {t("designer.review.save", { count: checked })}
        </button>
      </div>
    </section>
  );
}
