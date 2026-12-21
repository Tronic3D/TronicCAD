import { FabExport, FabPackage } from "../api/backend";
import { FormEvent, useState } from "react";
import { useTranslation } from "react-i18next";
import { Modal } from "../components/dialogs";
import { MM } from "./geometry";
import { Point, SyncReport } from "./types";

/** Reads a length in millimetres, also negative, with a comma or a point; null if it is not one. */
function readMm(text: string): number | null {
  const value = Number(text.trim().replace(",", "."));
  return text.trim() !== "" && Number.isFinite(value) ? value : null;
}

const MAX_SIZE_MM = 2000;

/** A rectangular board outline with width and height typed in millimetres. */
export function OutlineDialog(props: {
  outline: Point[];
  onCancel: () => void;
  onConfirm: (points: Point[]) => void;
}) {
  const { t, i18n } = useTranslation();
  const format = new Intl.NumberFormat(i18n.language, { maximumFractionDigits: 3, useGrouping: false });
  const xs = props.outline.map((p) => p.x);
  const ys = props.outline.map((p) => p.y);
  const has = props.outline.length >= 3;
  const start = has
    ? { x: Math.min(...xs), y: Math.min(...ys), w: Math.max(...xs) - Math.min(...xs), h: Math.max(...ys) - Math.min(...ys) }
    : { x: 0, y: 0, w: 100 * MM, h: 80 * MM };
  const [fields, setFields] = useState({
    width: format.format(start.w / MM),
    height: format.format(start.h / MM),
    x: format.format(start.x / MM),
    y: format.format(start.y / MM),
  });
  const width = readMm(fields.width);
  const height = readMm(fields.height);
  const x = readMm(fields.x);
  const y = readMm(fields.y);
  const sizeValid = (value: number | null) => value !== null && value > 0 && value <= MAX_SIZE_MM;
  const placeValid = (value: number | null) => value !== null && Math.abs(value) <= MAX_SIZE_MM;
  const valid = sizeValid(width) && sizeValid(height) && placeValid(x) && placeValid(y);

  const submit = (event: FormEvent) => {
    event.preventDefault();
    if (!valid || width === null || height === null || x === null || y === null) return;
    const nm = (value: number) => Math.round(value * MM);
    const [x0, y0, x1, y1] = [nm(x), nm(y), nm(x + width), nm(y + height)];
    props.onConfirm([
      { x: x0, y: y0 },
      { x: x1, y: y0 },
      { x: x1, y: y1 },
      { x: x0, y: y1 },
    ]);
  };
  const field = (key: keyof typeof fields, label: string, ok: boolean) => (
    <label className="field">
      <span>{label}</span>
      <input
        inputMode="decimal"
        value={fields[key]}
        aria-invalid={!ok}
        onChange={(event) => setFields({ ...fields, [key]: event.target.value })}
      />
    </label>
  );
  return (
    <Modal title={t("pcb.outlineSize.title")} onEscape={props.onCancel}>
      <form onSubmit={submit}>
        <div className="field-pair">
          {field("width", t("pcb.outlineSize.width"), sizeValid(width))}
          {field("height", t("pcb.outlineSize.height"), sizeValid(height))}
        </div>
        <div className="field-pair">
          {field("x", t("pcb.outlineSize.x"), placeValid(x))}
          {field("y", t("pcb.outlineSize.y"), placeValid(y))}
        </div>
        <p className={valid ? "muted" : "field-error"}>{t("pcb.outlineSize.hint", { max: MAX_SIZE_MM })}</p>
        <div className="modal-actions">
          <button type="button" onClick={props.onCancel}>
            {t("common.cancel")}
          </button>
          <button type="submit" className="primary" disabled={!valid}>
            {t("common.ok")}
          </button>
        </div>
      </form>
    </Modal>
  );
}

export function SyncDialog(props: { report: SyncReport; onClose: () => void; onOutlineAround?: () => void }) {
  const { t } = useTranslation();
  const { report } = props;
  const problems = [
    ...report.no_footprint.map((reference) => t("pcb.syncResult.noFootprint", { reference })),
    ...report.unknown_footprint.map(([reference, footprint]) =>
      t("pcb.syncResult.unknownFootprint", { reference, footprint }),
    ),
    ...report.missing_pads.map(([reference, pin]) => t("pcb.syncResult.missingPad", { reference, pin })),
  ];
  const changes = [
    ["added", report.added],
    ["updated", report.updated],
    ["removed", report.removed],
  ] as const;
  const refreshed = report.refreshed ?? [];
  const nothing = problems.length === 0 && refreshed.length === 0 && changes.every(([, list]) => list.length === 0);
  return (
    <Modal title={t("pcb.syncResult.title")} onEscape={props.onClose}>
      {nothing && <p>{t("pcb.syncResult.nothing")}</p>}
      {changes.map(
        ([key, list]) =>
          list.length > 0 && (
            <p key={key}>
              <strong>{t(`pcb.syncResult.${key}`)}</strong>: {list.join(", ")}
            </p>
          ),
      )}
      {refreshed.length > 0 && <p>{t("pcb.syncResult.refreshed", { count: refreshed.length })}</p>}
      {problems.length > 0 && (
        <>
          <p className="field-error">{t("pcb.syncResult.problems")}</p>
          <ul className="problem-list">
            {problems.map((problem) => (
              <li key={problem}>{problem}</li>
            ))}
          </ul>
        </>
      )}
      {props.onOutlineAround && <p className="review-note">{t("pcb.syncResult.noOutline")}</p>}
      <div className="modal-actions">
        {props.onOutlineAround && (
          <button type="button" onClick={props.onOutlineAround}>
            {t("pcb.syncResult.outlineAround")}
          </button>
        )}
        <button type="button" className="primary" autoFocus onClick={props.onClose}>
          {t("common.close")}
        </button>
      </div>
    </Modal>
  );
}

export function ZoneDialog(props: {
  nets: string[];
  layerName: string;
  onCancel: () => void;
  onConfirm: (net: string) => void;
}) {
  const { t } = useTranslation();
  const [net, setNet] = useState(props.nets.find((name) => name === "GND") ?? props.nets[0] ?? "");
  const submit = (event: FormEvent) => {
    event.preventDefault();
    if (net) props.onConfirm(net);
  };
  return (
    <Modal title={t("pcb.zone.title")} onEscape={props.onCancel}>
      <form onSubmit={submit}>
        <label className="field">
          <span>{t("pcb.zone.net")}</span>
          <select autoFocus value={net} onChange={(event) => setNet(event.target.value)}>
            {props.nets.map((name) => (
              <option key={name} value={name}>
                {name}
              </option>
            ))}
          </select>
        </label>
        <p className="muted">{t("pcb.zone.layer", { layer: props.layerName })}</p>
        <div className="modal-actions">
          <button type="button" onClick={props.onCancel}>
            {t("common.cancel")}
          </button>
          <button type="submit" className="primary" disabled={!net}>
            {t("common.ok")}
          </button>
        </div>
      </form>
    </Modal>
  );
}

/** Text heights offered for text on the board, in nanometres. */
export const TEXT_HEIGHTS = [500_000, 800_000, 1_000_000, 1_500_000, 2_000_000, 3_000_000];

export function TextDialog(props: {
  layerName: string;
  heightText: (height: number) => string;
  /** Text in copper: offer to open the solder mask over it. */
  copper?: boolean;
  /** A placed text being changed. */
  initial?: { text: string; height: number; maskOpen: boolean };
  onCancel: () => void;
  onConfirm: (text: string, height: number, maskOpen: boolean) => void;
}) {
  const { t } = useTranslation();
  const [maskOpen, setMaskOpen] = useState(props.initial?.maskOpen ?? false);
  const [text, setText] = useState(props.initial?.text ?? "");
  const [height, setHeight] = useState(props.initial?.height ?? 1_000_000);
  // A height set elsewhere stays selectable.
  const heights = TEXT_HEIGHTS.includes(height) ? TEXT_HEIGHTS : [...TEXT_HEIGHTS, height].sort((a, b) => a - b);
  const valid = text.trim() !== "" && text.trim().length <= 200;
  const submit = (event: FormEvent) => {
    event.preventDefault();
    if (valid) props.onConfirm(text.trim(), height, props.copper === true && maskOpen);
  };
  return (
    <Modal title={t(props.initial ? "pcb.draw.textEditTitle" : "pcb.draw.textTitle")} onEscape={props.onCancel}>
      <form onSubmit={submit}>
        <label className="field">
          <span>{t("pcb.draw.text")}</span>
          <input autoFocus value={text} maxLength={200} onChange={(event) => setText(event.target.value)} />
        </label>
        <label className="field">
          <span>{t("pcb.draw.textHeight")}</span>
          <select value={height} onChange={(event) => setHeight(Number(event.target.value))}>
            {heights.map((value) => (
              <option key={value} value={value}>
                {props.heightText(value)}
              </option>
            ))}
          </select>
        </label>
        <p className="muted">{t("pcb.zone.layer", { layer: props.layerName })}</p>
        {props.copper && <MaskOpenField checked={maskOpen} onChange={setMaskOpen} />}
        <div className="modal-actions">
          <button type="button" onClick={props.onCancel}>
            {t("common.cancel")}
          </button>
          <button type="submit" className="primary" disabled={!valid}>
            {t("common.ok")}
          </button>
        </div>
      </form>
    </Modal>
  );
}

/** Copper text and graphics: covered by solder mask unless opened here. */
function MaskOpenField(props: { checked: boolean; onChange: (checked: boolean) => void }) {
  const { t } = useTranslation();
  return (
    <>
      <label className="check-row">
        <input type="checkbox" checked={props.checked} onChange={(event) => props.onChange(event.target.checked)} />
        <span>{t("pcb.draw.maskOpen")}</span>
      </label>
      <p className="muted hint">{t("pcb.draw.copperHint")}</p>
    </>
  );
}

/** Layers a graphic may go on. */
export type GraphicLayer = "silk_top" | "silk_bottom" | "copper_top" | "copper_bottom";

/** Width of a graphic in millimetres, as the backend accepts it. */
export const GRAPHIC_WIDTH_MM = { min: 0.5, max: 300 };

/** Choosing an SVG file, its side and its width before placing it on the board. */
export function GraphicDialog(props: {
  bottomAllowed: boolean;
  pickFile: () => Promise<string | null>;
  onCancel: () => void;
  onConfirm: (path: string, layer: GraphicLayer, width: number, maskOpen: boolean) => void;
}) {
  const { t } = useTranslation();
  const [path, setPath] = useState<string | null>(null);
  const [layer, setLayer] = useState<GraphicLayer>("silk_top");
  const [maskOpen, setMaskOpen] = useState(false);
  const copper = layer === "copper_top" || layer === "copper_bottom";
  const [width, setWidth] = useState("20");
  const mm = readMm(width);
  const widthValid = mm !== null && mm >= GRAPHIC_WIDTH_MM.min && mm <= GRAPHIC_WIDTH_MM.max;
  const submit = (event: FormEvent) => {
    event.preventDefault();
    if (path && widthValid) props.onConfirm(path, layer, Math.round(mm * MM), copper && maskOpen);
  };
  const name = path?.split(/[\/]/).pop();
  return (
    <Modal title={t("pcb.graphic.title")} onEscape={props.onCancel}>
      <form onSubmit={submit}>
        <div className="field">
          <span>{t("pcb.graphic.file")}</span>
          <div className="graphic-file">
            <span className={name ? "selectable" : "muted"}>{name ?? t("pcb.graphic.noFile")}</span>
            <button type="button" onClick={() => void props.pickFile().then((picked) => picked && setPath(picked))}>
              {t("pcb.graphic.choose")}
            </button>
          </div>
        </div>
        <label className="field">
          <span>{t("pcb.graphic.layer")}</span>
          <select value={layer} onChange={(event) => setLayer(event.target.value as GraphicLayer)}>
            <option value="silk_top">{t("pcb.draw.layer.silk_top")}</option>
            {props.bottomAllowed && <option value="silk_bottom">{t("pcb.draw.layer.silk_bottom")}</option>}
            <option value="copper_top">{t("pcb.draw.layer.copper_top")}</option>
            {props.bottomAllowed && <option value="copper_bottom">{t("pcb.draw.layer.copper_bottom")}</option>}
          </select>
        </label>
        {copper && <MaskOpenField checked={maskOpen} onChange={setMaskOpen} />}
        <label className="field">
          <span>{t("pcb.graphic.width")}</span>
          <input inputMode="decimal" value={width} aria-invalid={!widthValid} onChange={(event) => setWidth(event.target.value)} />
        </label>
        {!widthValid && <p className="field-error">{t("pcb.graphic.widthRange", GRAPHIC_WIDTH_MM)}</p>}
        <p className="muted hint">{t("pcb.graphic.hint")}</p>
        <div className="modal-actions">
          <button type="button" onClick={props.onCancel}>
            {t("common.cancel")}
          </button>
          <button type="submit" className="primary" disabled={!path || !widthValid}>
            {t("pcb.graphic.place")}
          </button>
        </div>
      </form>
    </Modal>
  );
}

const PACKAGE_KEY = "troniccad.fabPackage";

/** tar.gz is offered where it is usual: on macOS and Linux. */
export function packagesHere(platform = navigator.userAgent): FabPackage[] {
  return /Windows/i.test(platform) ? ["zip", "files"] : ["zip", "tar-gz", "files"];
}

/** The format chosen last time, if it is offered here; else ZIP. */
export function rememberedPackage(platform = navigator.userAgent): FabPackage {
  let stored: string | null = null;
  try {
    stored = window.localStorage.getItem(PACKAGE_KEY);
  } catch {
    // Without storage, ZIP.
  }
  return packagesHere(platform).find((pack) => pack === stored) ?? "zip";
}

export function rememberPackage(pack: FabPackage) {
  try {
    window.localStorage.setItem(PACKAGE_KEY, pack);
  } catch {
    // Not kept; the next export starts with ZIP.
  }
}

function PackageChoice(props: { onExport: (pack: FabPackage) => void; onPreview?: () => void; onClose: () => void }) {
  const { t } = useTranslation();
  const [pack, setPack] = useState<FabPackage>(() => rememberedPackage());
  return (
    <Modal title={t("pcb.exportDialog.formatTitle")} onEscape={props.onClose}>
      <form
        onSubmit={(event) => {
          event.preventDefault();
          props.onExport(pack);
        }}
      >
        <fieldset className="choice-list">
          <legend>{t("pcb.exportDialog.format")}</legend>
          {packagesHere().map((option) => (
            <label key={option}>
              <input type="radio" name="fab-package" value={option} checked={pack === option} onChange={() => setPack(option)} />
              <span>
                <strong>{t(`pcb.exportDialog.package.${option}`)}</strong>
                <br />
                <span className="muted">{t(`pcb.exportDialog.packageHint.${option}`)}</span>
              </span>
            </label>
          ))}
        </fieldset>
        <div className="modal-actions">
          {props.onPreview && (
            <button type="button" onClick={props.onPreview}>
              {t("gerberView.open")}
            </button>
          )}
          <button type="button" onClick={props.onClose}>
            {t("common.cancel")}
          </button>
          <button type="submit" className="primary" autoFocus>
            {t("pcb.exportDialog.chooseFolder")}
          </button>
        </div>
      </form>
    </Modal>
  );
}

export function ExportDialog(props: {
  state: "format" | FabExport;
  onExport: (pack: FabPackage) => void;
  onPreview?: () => void;
  onClose: () => void;
}) {
  const { t } = useTranslation();
  if (props.state === "format") return <PackageChoice onExport={props.onExport} onPreview={props.onPreview} onClose={props.onClose} />;
  return (
    <Modal title={t("pcb.exportDialog.doneTitle")} onEscape={props.onClose}>
      <p>
        {props.state.archive
          ? t("pcb.exportDialog.packed", { name: props.state.archive, count: props.state.files.length })
          : t("pcb.exportDialog.done", { count: props.state.files.length })}
      </p>
      <p className="review-note">{t("pcb.exportDialog.check")}</p>
      <ul className="problem-list mono">
        {props.state.files.map((name) => (
          <li key={name}>{name}</li>
        ))}
      </ul>
      <div className="modal-actions">
        <button type="button" className="primary" autoFocus onClick={props.onClose}>
          {t("common.close")}
        </button>
      </div>
    </Modal>
  );
}

export function RouterProgressDialog(props: { done: number; total: number; onCancel: () => void }) {
  const { t } = useTranslation();
  return (
    <Modal title={t("pcb.router.running")} onEscape={props.onCancel}>
      <p role="status">{t("pcb.router.progress", { done: props.done, total: props.total })}</p>
      <progress className="router-progress" max={Math.max(props.total, 1)} value={props.done} />
      <div className="modal-actions">
        <button type="button" onClick={props.onCancel}>
          {t("common.cancel")}
        </button>
      </div>
    </Modal>
  );
}
