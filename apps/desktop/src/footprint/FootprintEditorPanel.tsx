import { fitForm, fitSlot, PAD_KINDS, padLook, PadLook, slotLength, withLook, withSlot } from "../pcb/padShape";
import { useCallback, useEffect, useMemo, useState } from "react";
import { useTranslation } from "react-i18next";
import { icons } from "../components/icons";
import { backend, FootprintEntry, TightPads, WritableLibraries, WritableLibrary } from "../api/backend";
import { Modal } from "../components/dialogs";
import { errorMessage, hasCode } from "../components/format";
import { BODY_COLORS, PadDef, PadShape, readMm } from "../designer/model";
import { MM, convertPads, FootprintDrawing, FootprintItem, footprintProblem, nextPadNumber } from "./edit";
import { FootprintCanvas, LAYERS } from "./FootprintCanvas";
import { BodyPicture } from "./Pictures";
import { ScenePreview } from "../view3d/ScenePreview";
import { adoptNotice } from "../designer/adopt";
import type { BodySpec, FootprintGraphic, FootprintLayer, FootprintListEntry, FootprintScene, ModelPlacement, PackageGroup } from "./types";

const EMPTY: FootprintDrawing = { pads: [], graphics: [] };
type PadKind = "smd" | "tht" | "npth";

const mmText = (nm: number) => String(Math.round((nm / MM) * 10_000) / 10_000);

/** A length in millimetres, taken when the field is left. */
function MmField(props: { label: string; value: number; onCommit: (nm: number) => void; positive?: boolean; compact?: boolean }) {
  return (
    <label className={props.compact ? undefined : "field"}>
      {!props.compact && <span>{props.label}</span>}
      <input
        key={props.value}
        className={props.compact ? "short-input" : undefined}
        aria-label={props.compact ? props.label : undefined}
        inputMode="decimal"
        defaultValue={mmText(props.value)}
        onBlur={(event) => {
          const value = readMm(event.target.value);
          if (value === null || (props.positive && value <= 0)) {
            event.target.value = mmText(props.value);
            return;
          }
          const nm = Math.round(value * MM);
          if (nm !== props.value) props.onCommit(nm);
        }}
        onKeyDown={(event) => {
          if (event.key === "Enter") event.currentTarget.blur();
        }}
      />
    </label>
  );
}

type Triple = [string, string, string];

/** The model as typed: numbers stay text until they are read. */
export interface ModelFields {
  path: string;
  scale: string;
  zOffset: string;
  offset: Triple;
  rotate: Triple;
}

const ZEROS: Triple = ["0", "0", "0"];
const AXES = ["X", "Y", "Z"] as const;
const tripleText = (values: [number, number, number] | undefined): Triple =>
  values ? [String(values[0]), String(values[1]), String(values[2])] : [...ZEROS];

export const modelFields = (model: ModelPlacement): ModelFields => ({
  path: model.path,
  scale: String(model.scale),
  zOffset: String(model.zOffset),
  offset: tripleText(model.offset),
  rotate: tripleText(model.rotate),
});

/** The placement the fields give, or null if a number is not one. */
export function readPlacement(model: ModelFields): ModelPlacement | null {
  const scale = readMm(model.scale);
  const zOffset = readMm(model.zOffset);
  const offset = model.offset.map(readMm);
  const rotate = model.rotate.map(readMm);
  const all = [scale, zOffset, ...offset, ...rotate];
  if (scale === null || scale <= 0 || all.some((value) => value === null || Math.abs(value) > 1000)) return null;
  return {
    path: model.path,
    scale,
    zOffset: zOffset ?? 0,
    offset: offset as [number, number, number],
    rotate: rotate as [number, number, number],
  };
}

/** A quarter turn more about Z, kept within 0…360. */
export function turnedQuarter(model: ModelFields): ModelFields {
  const z = readMm(model.rotate[2]) ?? 0;
  const next = (((z + 90) % 360) + 360) % 360;
  return { ...model, rotate: [model.rotate[0], model.rotate[1], String(next)] };
}

const padKind = (pad: PadDef): PadKind => (pad.drill === null ? "smd" : pad.plated ? "tht" : "npth");

/**
 * The footprint editor: the user's footprints on the left,
 * grouped by package, the drawing in the middle, properties of the footprint
 * and of the selection, pad table, 3D body or model on the right.
 */
export function FootprintEditorPanel(props: {
  start?: string | null;
  /** The footprint the open project uses, opened as a copy: after saving, the project moves onto the copy. */
  adopt?: string | null;
  /** Called when parts of the open project moved onto the saved copy. */
  onAdopted?: () => void;
  onSaved: () => void;
}) {
  const { t } = useTranslation();
  const [list, setList] = useState<FootprintListEntry[]>([]);
  const [others, setOthers] = useState<FootprintEntry[]>([]);
  const [search, setSearch] = useState("");
  const [copyText, setCopyText] = useState("");
  const [loaded, setLoaded] = useState<{ id: string; library: string } | null>(null);
  const [name, setName] = useState("");
  const [mount, setMount] = useState<"smd" | "tht">("smd");
  const [drawing, setDrawing] = useState<FootprintDrawing>(EMPTY);
  const [history, setHistory] = useState<FootprintDrawing[]>([]);
  const [future, setFuture] = useState<FootprintDrawing[]>([]);
  const [selected, setSelected] = useState<FootprintItem | null>(null);
  const [body, setBody] = useState<BodySpec>({ width: 4 * MM, length: 4 * MM, height: MM, color: [32, 32, 36] });
  const [hasBody, setHasBody] = useState(false);
  const [keepBodyOf, setKeepBodyOf] = useState<string | null>(null);
  const [model, setModel] = useState<ModelFields | null>(null);
  const [preview, setPreview] = useState<FootprintScene | null>(null);
  const [group, setGroup] = useState<PackageGroup | null>(null);
  const [tight, setTight] = useState<TightPads[]>([]);
  const [dirty, setDirty] = useState(false);
  const [libraries, setLibraries] = useState<WritableLibraries | null>(null);
  const [target, setTarget] = useState("own");
  const [problem, setProblem] = useState<string | null>(null);
  const [notice, setNotice] = useState<string | null>(null);
  const [confirmReplace, setConfirmReplace] = useState(false);
  const [convert, setConvert] = useState<"smd" | "tht" | null>(null);
  const [leave, setLeave] = useState<(() => void) | null>(null);

  const change = useCallback(
    (next: FootprintDrawing, before: FootprintDrawing = drawing) => {
      setHistory((items) => [...items.slice(-99), before]);
      setFuture([]);
      setDrawing(next);
      setDirty(true);
    },
    [drawing],
  );
  const undo = () => {
    const last = history[history.length - 1];
    if (!last) return;
    setHistory(history.slice(0, -1));
    setFuture([drawing, ...future]);
    setSelected(null);
    setDrawing(last);
  };
  const redo = () => {
    const next = future[0];
    if (!next) return;
    setFuture(future.slice(1));
    setHistory([...history, drawing]);
    setSelected(null);
    setDrawing(next);
  };

  const guarded = (then: () => void) => {
    if (dirty) setLeave(() => then);
    else then();
  };

  const startNew = () => {
    setLoaded(null);
    setName("");
    setMount("smd");
    setDrawing(EMPTY);
    setHistory([]);
    setFuture([]);
    setSelected(null);
    setBody({ width: 4 * MM, length: 4 * MM, height: MM, color: [32, 32, 36] });
    setHasBody(false);
    setKeepBodyOf(null);
    setModel(null);
    setTight([]);
    setDirty(false);
    setProblem(null);
    setNotice(null);
  };

  const open = useCallback(
    async (id: string, asCopy: boolean) => {
      setProblem(null);
      try {
        const found = await backend.footprintEditor.load(id);
        if (!found) {
          setProblem(t("errors.designer.unknownFootprint", { id }));
          return;
        }
        const own = found.library !== null && !asCopy;
        setLoaded(own && found.library ? { id: found.id, library: found.library } : null);
        setName(own ? found.name : t("designer.copy.name", { name: found.name }));
        setMount(found.mount === "tht" ? "tht" : "smd");
        setDrawing({ pads: found.pads, graphics: found.graphics, openings: found.openings });
        setHistory([]);
        setFuture([]);
        setSelected(null);
        setBody(found.body);
        setHasBody(found.hasBody);
        setKeepBodyOf(found.shapedBody ? found.id : null);
        setModel(found.model ? modelFields(found.model) : null);
        setGroup(found.group);
        setTight([]);
        setDirty(!own);
        setNotice(own ? null : t("footprintEditor.copied", { name: found.name }));
      } catch (error) {
        setProblem(errorMessage(t, error));
      }
    },
    [t],
  );

  // The 3D preview follows the drawing, the body and the model, a moment
  // after the last change. Pads the backend refuses leave the last preview.
  useEffect(() => {
    const placement = model ? readPlacement(model) : null;
    if (model && !placement) return;
    let current = true;
    const timer = window.setTimeout(() => {
      backend.footprintEditor
        .preview({ name: name || "preview", pads: drawing.pads, graphics: drawing.graphics, openings: drawing.openings, body, outlineOnly: !hasBody, keepBodyOf: hasBody ? keepBodyOf : null, model: placement })
        .then((next) => {
          if (current && next) setPreview(next);
        })
        .catch(() => undefined);
    }, 300);
    return () => {
      current = false;
      window.clearTimeout(timer);
    };
  }, [drawing, body, hasBody, keepBodyOf, model, name]);

  useEffect(() => {
    backend.footprintEditor.list().then(setList).catch((error) => setProblem(errorMessage(t, error)));
    backend.schematic.footprints().then(setOthers).catch(() => setOthers([]));
    backend.libraries
      .writable()
      .then((found) => {
        setLibraries(found);
        setTarget(found.last);
      })
      .catch((error) => setProblem(errorMessage(t, error)));
  }, [t]);

  // A footprint asked for by the symbol editor or the project: one's own opens, another as a copy.
  useEffect(() => {
    if (props.start) void open(props.start, !props.start.startsWith("own:"));
  }, [props.start, open]);

  // The project's footprint this copy replaces once it is saved; only once.
  const [adoptFrom, setAdoptFrom] = useState<string | null>(props.adopt && !props.adopt.startsWith("own:") ? props.adopt : null);

  // The package group follows the pads, as the backend sees it.
  useEffect(() => {
    if (drawing.pads.length === 0) {
      setGroup(null);
      return;
    }
    let current = true;
    const timer = window.setTimeout(() => {
      backend.footprintEditor
        .group(drawing.pads)
        .then(([found]) => current && setGroup(found))
        .catch(() => current && setGroup(null));
    }, 250);
    return () => {
      current = false;
      window.clearTimeout(timer);
    };
  }, [drawing.pads]);

  const setPad = (index: number, patch: Partial<PadDef>) => change({ ...drawing, pads: drawing.pads.map((pad, i) => (i === index ? fitSlot(fitForm({ ...pad, ...patch })) : pad)) });
  const setGraphic = (index: number, next: FootprintGraphic) => change({ ...drawing, graphics: drawing.graphics.map((g, i) => (i === index ? next : g)) });
  const setPadKind = (index: number, kind: PadKind) => {
    const pad = drawing.pads[index];
    if (!pad) return;
    if (kind === "smd") setPad(index, { drill: null, plated: true });
    else setPad(index, { drill: pad.drill ?? Math.max(300_000, Math.round(Math.min(pad.size.x, pad.size.y) * 0.6)), plated: kind === "tht" });
  };

  const chooseMount = (next: "smd" | "tht") => {
    if (next === mount) return;
    const needs = drawing.pads.some((pad) => (next === "smd" ? pad.drill !== null : pad.drill === null));
    if (needs) setConvert(next);
    else setMount(next);
  };

  const chooseModel = async () => {
    try {
      const path = await backend.pickModelFile(t("fileFilter.model"));
      if (path) {
        setModel({ path, scale: "1", zOffset: "0", offset: [...ZEROS], rotate: [...ZEROS] });
        setDirty(true);
      }
    } catch (error) {
      setProblem(errorMessage(t, error));
    }
  };

  const libraryLabel = (library: WritableLibrary) => (library.own ? t("libraries.own.label") : library.name || library.path);
  const chosenLibrary = libraries?.libraries.find((library) => library.key === target) ?? null;

  const save = async (replace = false) => {
    setProblem(null);
    setNotice(null);
    const found = footprintProblem(drawing);
    if (found) {
      setProblem(t(`footprintEditor.problem.${found.code}`, { number: found.detail }));
      return;
    }
    const placement = model ? readPlacement(model) : null;
    if (model && !placement) {
      setProblem(t("designer.badModel"));
      return;
    }
    try {
      const saved = await backend.footprintEditor.save(
        {
          name,
          pads: drawing.pads,
          graphics: drawing.graphics,
          openings: drawing.openings,
          body,
          outlineOnly: !hasBody,
          keepBodyOf: hasBody ? keepBodyOf : null,
          model: placement,
        },
        target,
        replace,
      );
      setList(saved.footprints);
      setTight(saved.tight);
      setLoaded({ id: saved.id, library: target });
      setDirty(false);
      let notice = t("footprintEditor.saved", { name: name.trim(), library: chosenLibrary ? libraryLabel(chosenLibrary) : "" });
      if (adoptFrom && adoptFrom !== saved.id) {
        const report = await backend.adopt.footprint(adoptFrom, saved.id);
        setAdoptFrom(null);
        if (report.replaced.length > 0) props.onAdopted?.();
        notice = `${notice} ${adoptNotice(t, report, true)}`;
      }
      setNotice(notice);
      props.onSaved();
    } catch (error) {
      if (hasCode(error, "designer.footprintExists")) setConfirmReplace(true);
      else setProblem(errorMessage(t, error));
    }
  };

  const remove = async (entry: FootprintListEntry) => {
    setProblem(null);
    try {
      setList(await backend.footprintEditor.remove(entry.id, entry.library));
      if (loaded?.id === entry.id) startNew();
      props.onSaved();
    } catch (error) {
      setProblem(errorMessage(t, error));
    }
  };

  // The list grouped by package, each group sorted by name.
  const grouped = useMemo(() => {
    const query = search.trim().toLowerCase();
    const groups = new Map<PackageGroup, FootprintListEntry[]>();
    for (const entry of list) {
      if (query && !entry.name.toLowerCase().includes(query)) continue;
      groups.set(entry.group, [...(groups.get(entry.group) ?? []), entry]);
    }
    return [...groups].sort(([a], [b]) => t(`footprintEditor.groups.${a}`).localeCompare(t(`footprintEditor.groups.${b}`)));
  }, [list, search, t]);

  const copyOptions = useMemo(() => [...list.map((entry) => ({ id: entry.id, name: entry.name })), ...others.map((entry) => ({ id: entry.id, name: entry.name }))], [list, others]);

  const pad = selected?.kind === "pad" ? drawing.pads[selected.index] : undefined;
  const graphic = selected?.kind === "graphic" ? drawing.graphics[selected.index] : undefined;
  const colorName = Object.entries(BODY_COLORS).find(([, rgb]) => rgb.every((v, i) => v === body.color[i]))?.[0] ?? "";
  const changeBody = (patch: Partial<BodySpec>) => {
    setBody({ ...body, ...patch });
    setKeepBodyOf(null);
    setDirty(true);
  };
  const onLeave = useCallback(() => setLeave(null), []);

  return (
    <div className="editor-layout" data-testid="footprint-editor-panel">
      <aside className="editor-list" aria-label={t("footprintEditor.list")}>
        <h2>{t("footprintEditor.title")}</h2>
        <div className="editor-list-actions">
          <button type="button" onClick={() => guarded(startNew)}>
            {t("footprintEditor.new")}
          </button>
        </div>
        <details className="builtin-copy">
          <summary>{t("footprintEditor.copyTitle")}</summary>
          <p className="muted hint">{t("footprintEditor.copyHint")}</p>
          <label className="field">
            <span>{t("footprintEditor.copyId")}</span>
            <input list="footprint-copy-options" value={copyText} placeholder="chip:0805 / kicad:Bibliothek:Name" onChange={(event) => setCopyText(event.target.value)} />
            <datalist id="footprint-copy-options">
              {copyOptions.map((option) => (
                <option key={option.id} value={option.id}>
                  {option.name}
                </option>
              ))}
            </datalist>
          </label>
          <button type="button" disabled={!copyText.trim()} onClick={() => guarded(() => void open(copyText.trim(), true))}>
            {t("designer.copy.load")}
          </button>
        </details>
        <input className="editor-search" type="search" placeholder={t("designer.list.search")} aria-label={t("designer.list.search")} value={search} onChange={(event) => setSearch(event.target.value)} />
        {list.length === 0 && <p className="muted">{t("footprintEditor.none")}</p>}
        <div className="editor-items" data-testid="footprint-list">
          {grouped.map(([key, entries]) => (
            <section key={key}>
              <h4>{t(`footprintEditor.groups.${key}`)}</h4>
              <ul>
                {entries.map((entry) => (
                  <li key={`${entry.library}:${entry.id}`} className={loaded?.id === entry.id ? "active" : undefined}>
                    <button type="button" className="editor-item" title={entry.file} onClick={() => guarded(() => void open(entry.id, false))}>
                      <strong>{entry.name}</strong>
                      <span className="muted">{t("footprintEditor.facts", { pads: entry.pads, mount: t(`footprintEditor.mount.${entry.mount}`) })}</span>
                    </button>
                    <button type="button" className="icon-only" aria-label={t("designer.list.remove", { name: entry.name })} onClick={() => void remove(entry)}>
                      ×
                    </button>
                  </li>
                ))}
              </ul>
            </section>
          ))}
        </div>
      </aside>

      <section className="editor-main" aria-label={t("footprintEditor.canvas")}>
        <FootprintCanvas
          value={drawing}
          onChange={change}
          onLive={setDrawing}
          selected={selected}
          onSelect={setSelected}
          mount={mount}
          canUndo={history.length > 0}
          canRedo={future.length > 0}
          onUndo={undo}
          onRedo={redo}
        />
      </section>

      <aside className="editor-props" aria-label={t("designer.properties")}>
        <h3>{t("footprintEditor.properties")}</h3>
        <label className="field">
          <span>{t("footprintEditor.name")}</span>
          <input
            value={name}
            onChange={(event) => {
              setName(event.target.value);
              setDirty(true);
            }}
          />
        </label>
        <fieldset className="radio-row">
          <legend>{t("footprintEditor.mountLabel")}</legend>
          {(["smd", "tht"] as const).map((value) => (
            <label key={value} className="check-row">
              <input type="radio" name="footprint-mount" checked={mount === value} onChange={() => chooseMount(value)} />
              <span>{t(`footprintEditor.mount.${value}`)}</span>
            </label>
          ))}
        </fieldset>
        <p className="muted" data-testid="footprint-group">
          {t("footprintEditor.group")}: <strong>{group ? t(`footprintEditor.groups.${group}`) : "–"}</strong>
        </p>
        <p className="muted hint">{t("footprintEditor.groupHint")}</p>

        {pad && selected && (
          <fieldset className="track-settings" aria-label={t("footprintEditor.pad")}>
            <legend>{t("footprintEditor.pad")}</legend>
            <div className="field-pair">
              <label className="field">
                <span>{t("designer.pads.number")}</span>
                <input value={pad.number} maxLength={16} onChange={(event) => setPad(selected.index, { number: event.target.value })} />
              </label>
              <label className="field">
                <span>{t("footprintEditor.padKind")}</span>
                <select value={padKind(pad)} onChange={(event) => setPadKind(selected.index, event.target.value as PadKind)}>
                  {(["smd", "tht", "npth"] as const).map((kind) => (
                    <option key={kind} value={kind}>
                      {t(`footprintEditor.padKinds.${kind}`)}
                    </option>
                  ))}
                </select>
              </label>
              <label className="field">
                <span>{t("designer.pads.shape")}</span>
                <select data-testid="pad-look" value={padLook(pad)} onChange={(event) => setPad(selected.index, withLook(pad, event.target.value as PadLook))}>
                  {PAD_KINDS.map((shape) => (
                    <option key={shape} value={shape}>
                      {t(`designer.shapes.${shape}`)}
                    </option>
                  ))}
                </select>
              </label>
            </div>
            <div className="field-pair">
              <MmField label={t("designer.pads.x")} value={pad.at.x} onCommit={(x) => setPad(selected.index, { at: { ...pad.at, x } })} />
              <MmField label={t("designer.pads.y")} value={pad.at.y} onCommit={(y) => setPad(selected.index, { at: { ...pad.at, y } })} />
            </div>
            <div className="field-pair">
              <MmField label={t("designer.pads.width")} value={pad.size.x} positive onCommit={(x) => setPad(selected.index, { size: { ...pad.size, x } })} />
              <MmField label={t("designer.pads.height")} value={pad.size.y} positive onCommit={(y) => setPad(selected.index, { size: { ...pad.size, y } })} />
              {pad.drill !== null && <MmField label={t("designer.pads.drill")} value={pad.drill} positive onCommit={(drill) => setPad(selected.index, { drill })} />}
              {pad.drill !== null && <MmField label={t("designer.pads.slot")} value={slotLength(pad)} onCommit={(length) => setPad(selected.index, { slot: withSlot(pad, length).slot })} />}
            </div>
            {pad.shape !== "round" && (
              <div className="field-pair" data-testid="pad-form">
                <MmField label={t("designer.pads.angle")} value={(pad.angle ?? 0) * 1000} onCommit={(angle) => setPad(selected.index, { angle: Math.round(angle / 1000) })} />
                {pad.shape === "rect" && padLook(pad) !== "rect" && <MmField label={t("designer.pads.corner")} value={pad.corner ?? 0} onCommit={(corner) => setPad(selected.index, { corner })} />}
              </div>
            )}
            {padLook(pad) === "trapezoid" && (
              <div className="field-pair">
                <MmField label={t("designer.pads.taperX")} value={pad.taper_x ?? 0} onCommit={(taper_x) => setPad(selected.index, { taper_x })} />
                <MmField label={t("designer.pads.taperY")} value={pad.taper_y ?? 0} onCommit={(taper_y) => setPad(selected.index, { taper_y })} />
              </div>
            )}
          </fieldset>
        )}
        {graphic && selected && (
          <fieldset className="track-settings" aria-label={t("footprintEditor.graphic")}>
            <legend>{t(`footprintEditor.tool.${graphic.shape.type === "polygon" ? "polygon" : graphic.shape.type}`)}</legend>
            <div className="field-pair">
              <label className="field">
                <span>{t("footprintEditor.layer")}</span>
                <select value={graphic.layer} onChange={(event) => setGraphic(selected.index, { ...graphic, layer: event.target.value as FootprintLayer })}>
                  {LAYERS.map((item) => (
                    <option key={item} value={item}>
                      {t(`footprintEditor.layers.${item}`)}
                    </option>
                  ))}
                </select>
              </label>
              <MmField label={t("footprintEditor.width")} value={graphic.width} positive onCommit={(width) => setGraphic(selected.index, { ...graphic, width })} />
            </div>
            {(graphic.shape.type === "rect" || graphic.shape.type === "circle" || graphic.shape.type === "polygon") && (
              <label className="check-row">
                <input
                  type="checkbox"
                  checked={graphic.shape.filled}
                  onChange={(event) => setGraphic(selected.index, { ...graphic, shape: { ...graphic.shape, filled: event.target.checked } as typeof graphic.shape })}
                />
                <span>{t("designer.symbol.filled")}</span>
              </label>
            )}
            {graphic.shape.type === "circle" && (
              <MmField label={t("footprintEditor.radius")} value={graphic.shape.radius} positive onCommit={(radius) => graphic.shape.type === "circle" && setGraphic(selected.index, { ...graphic, shape: { ...graphic.shape, radius } })} />
            )}
            {graphic.shape.type === "text" && (
              <div className="field-pair">
                <label className="field">
                  <span>{t("designer.symbol.text")}</span>
                  <input
                    value={graphic.shape.text}
                    maxLength={100}
                    onChange={(event) => graphic.shape.type === "text" && setGraphic(selected.index, { ...graphic, shape: { ...graphic.shape, text: event.target.value } })}
                  />
                </label>
                <MmField
                  label={t("footprintEditor.textHeight")}
                  value={graphic.shape.height}
                  positive
                  onCommit={(height) => graphic.shape.type === "text" && setGraphic(selected.index, { ...graphic, shape: { ...graphic.shape, height } })}
                />
              </div>
            )}
          </fieldset>
        )}

        <details className="pad-table-details">
          <summary>{t("footprintEditor.padTable", { count: drawing.pads.length })}</summary>
          <table className="pad-table" aria-label={t("designer.pads.title")} data-testid="footprint-pad-table">
            <thead>
              <tr>
                {(["number", "x", "y", "width", "height", "drill"] as const).map((field) => (
                  <th key={field}>{t(`designer.pads.${field}`)}</th>
                ))}
                <th />
              </tr>
            </thead>
            <tbody>
              {drawing.pads.map((item, index) => (
                <tr
                  key={index}
                  className={selected?.kind === "pad" && selected.index === index ? "active" : undefined}
                  onFocus={(event) => {
                    // Working in a row selects its pad, so that shape and angle are at hand; not when its button removes it.
                    if (event.target instanceof HTMLInputElement) setSelected({ kind: "pad", index });
                  }}
                >
                  <td>
                    <input className="short-input" aria-label={`${t("designer.pads.number")} ${index + 1}`} value={item.number} onChange={(event) => setPad(index, { number: event.target.value })} />
                  </td>
                  <td>
                    <MmField compact label={`${t("designer.pads.x")} ${index + 1}`} value={item.at.x} onCommit={(x) => setPad(index, { at: { ...item.at, x } })} />
                  </td>
                  <td>
                    <MmField compact label={`${t("designer.pads.y")} ${index + 1}`} value={item.at.y} onCommit={(y) => setPad(index, { at: { ...item.at, y } })} />
                  </td>
                  <td>
                    <MmField compact positive label={`${t("designer.pads.width")} ${index + 1}`} value={item.size.x} onCommit={(x) => setPad(index, { size: { ...item.size, x } })} />
                  </td>
                  <td>
                    <MmField compact positive label={`${t("designer.pads.height")} ${index + 1}`} value={item.size.y} onCommit={(y) => setPad(index, { size: { ...item.size, y } })} />
                  </td>
                  <td>{item.drill !== null ? <MmField compact positive label={`${t("designer.pads.drill")} ${index + 1}`} value={item.drill} onCommit={(drill) => setPad(index, { drill })} /> : "–"}</td>
                  <td>
                    <button
                      type="button"
                      className="icon-only"
                      aria-label={t("designer.pads.remove", { number: item.number })}
                      onClick={() => {
                        change({ ...drawing, pads: drawing.pads.filter((_, i) => i !== index) });
                        setSelected(null);
                      }}
                    >
                      ×
                    </button>
                  </td>
                </tr>
              ))}
            </tbody>
          </table>
          <button
            type="button"
            onClick={() => {
              const last = drawing.pads[drawing.pads.length - 1];
              const at = last ? { x: last.at.x, y: last.at.y + Math.max(last.size.y, MM) + MM / 4 } : { x: 0, y: 0 };
              const base = last ?? { size: mount === "tht" ? { x: 1.7 * MM, y: 1.7 * MM } : { x: MM, y: 1.3 * MM }, shape: "rect" as PadShape, drill: mount === "tht" ? MM : null, plated: true };
              change({ ...drawing, pads: [...drawing.pads, { ...base, number: nextPadNumber(drawing.pads), at }] });
            }}
          >
            {t("designer.pads.add")}
          </button>
        </details>

        <h3>{t("designer.body.title")}</h3>
        <label className="check-row">
          <input
            type="checkbox"
            checked={hasBody}
            data-testid="footprint-has-body"
            onChange={(event) => {
              setHasBody(event.target.checked);
              setDirty(true);
            }}
          />
          {t("footprintEditor.hasBody")}
        </label>
        {!hasBody && <p className="muted hint">{t("footprintEditor.noBody")}</p>}
        {hasBody && keepBodyOf && <p className="muted hint">{t("footprintEditor.shapedBody")}</p>}
        {hasBody && <div className="designer-params">
          <MmField label={t("designer.body.width")} value={body.width} positive onCommit={(width) => changeBody({ width })} />
          <MmField label={t("designer.body.length")} value={body.length} positive onCommit={(length) => changeBody({ length })} />
          <MmField label={t("designer.body.height")} value={body.height} positive onCommit={(height) => changeBody({ height })} />
          <label className="field">
            <span>{t("designer.body.color")}</span>
            <select value={colorName} onChange={(event) => changeBody({ color: BODY_COLORS[event.target.value] ?? body.color })}>
              {!colorName && <option value="">{t("footprintEditor.ownColor")}</option>}
              {Object.keys(BODY_COLORS).map((color) => (
                <option key={color} value={color}>
                  {t(`designer.colors.${color}`)}
                </option>
              ))}
            </select>
          </label>
        </div>}
        <h3>{t("designer.model.title")}</h3>
        <label className="field">
          <span>{t("designer.pending.model")}</span>
          <input
            value={model?.path ?? ""}
            placeholder={t("designer.model.none")}
            data-testid="footprint-model-path"
            onChange={(event) => {
              setModel(
                event.target.value.trim()
                  ? { scale: "1", zOffset: "0", offset: [...ZEROS], rotate: [...ZEROS], ...model, path: event.target.value }
                  : null,
              );
              setDirty(true);
            }}
          />
        </label>
        <div className="sim-actions">
          <button type="button" onClick={() => void chooseModel()}>
            {t("newProject.chooseLocation")}
          </button>
          {model && (
            <button
              type="button"
              onClick={() => {
                setModel(null);
                setDirty(true);
              }}
            >
              {t("view3d.removeModel")}
            </button>
          )}
        </div>
        {model && (
          <div className="field-pair">
            <label className="field">
              <span>{t("designer.model.scale")}</span>
              <input inputMode="decimal" value={model.scale} onChange={(event) => setModel({ ...model, scale: event.target.value })} />
            </label>
            <label className="field">
              <span>{t("designer.model.zOffset")}</span>
              <input inputMode="decimal" value={model.zOffset} onChange={(event) => setModel({ ...model, zOffset: event.target.value })} />
            </label>
          </div>
        )}
        {model &&
          (["offset", "rotate"] as const).map((kind) => (
            <fieldset key={kind} className="model-axes" data-testid={`footprint-model-${kind}`}>
              <legend>{t(`designer.model.${kind}`)}</legend>
              {AXES.map((axis, index) => (
                <input
                  key={axis}
                  className="short-input"
                  inputMode="decimal"
                  aria-label={t(`designer.model.${kind}Axis`, { axis })}
                  value={model[kind][index]}
                  onChange={(event) => {
                    const values: Triple = [...model[kind]];
                    values[index] = event.target.value;
                    setModel({ ...model, [kind]: values });
                    setDirty(true);
                  }}
                />
              ))}
              {kind === "rotate" && (
                <button
                  type="button"
                  onClick={() => {
                    setModel(turnedQuarter(model));
                    setDirty(true);
                  }}
                >
                  {t("designer.model.turnZ")}
                </button>
              )}
            </fieldset>
          ))}
        <div className="editor-previews">
          <figure>
            {preview ? (
              <ScenePreview
                scene={preview.scene}
                board={preview.board}
                label={t("designer.preview3d")}
                fallback={hasBody ? <BodyPicture pads={drawing.pads} body={body} label={t("designer.preview3d")} /> : undefined}
              />
            ) : (
              hasBody && <BodyPicture pads={drawing.pads} body={body} label={t("designer.preview3d")} />
            )}
            <figcaption>{t("designer.preview3d")}</figcaption>
          </figure>
          {preview && <p className="muted hint">{t("designer.model.previewHint")}</p>}
          {preview?.modelFailed && (
            <p className="sim-warning" data-testid="footprint-model-failed">
              {t("designer.model.failed")}
            </p>
          )}
          {model && !readPlacement(model) && <p className="field-error">{t("designer.badModel")}</p>}
        </div>

        {tight.length > 0 && (
          <p className="sim-warning" data-testid="footprint-tight">
            {t("designer.tight", { pairs: tight.map((pair) => `${pair.a}–${pair.b}`).join(", ") })}
          </p>
        )}
        {problem && (
          <p className="field-error" role="alert">
            {problem}
          </p>
        )}
        {notice && (
          <p className="designer-notice" role="status">
            {notice}
          </p>
        )}
        {adoptFrom && (
          <p className="designer-notice" data-testid="adopt-hint">
            {t("adopt.hint", { id: adoptFrom })}
          </p>
        )}
        <h3>{t("designer.library.title")}</h3>
        <label className="field">
          <span>{t("designer.library.label")}</span>
          <select value={target} onChange={(event) => setTarget(event.target.value)} data-testid="footprint-library">
            {libraries?.libraries.map((library) => (
              <option key={library.key} value={library.key}>
                {libraryLabel(library)}
              </option>
            ))}
          </select>
        </label>
        {chosenLibrary && <p className="muted hint selectable">{chosenLibrary.path}</p>}
        <div className="sim-actions">
          <button type="button" className="primary" disabled={!name.trim() || drawing.pads.length === 0} onClick={() => void save()}>
            {icons.save}
            {t("footprintEditor.save")}
          </button>
        </div>
      </aside>

      {convert && (
        <Modal title={t("footprintEditor.convert.title")} onEscape={() => setConvert(null)}>
          <p>{t(`footprintEditor.convert.${convert}`)}</p>
          <div className="modal-actions">
            <button type="button" onClick={() => setConvert(null)}>
              {t("common.cancel")}
            </button>
            <button
              type="button"
              onClick={() => {
                setMount(convert);
                setConvert(null);
              }}
            >
              {t("footprintEditor.convert.keep")}
            </button>
            <button
              type="button"
              className="primary"
              onClick={() => {
                change({ ...drawing, pads: convertPads(drawing.pads, convert) });
                setMount(convert);
                setConvert(null);
              }}
            >
              {t("footprintEditor.convert.confirm")}
            </button>
          </div>
        </Modal>
      )}
      {confirmReplace && (
        <Modal title={t("designer.replace.title")} onEscape={() => setConfirmReplace(false)}>
          <p>{t("designer.replace.footprint", { name: name.trim(), library: chosenLibrary ? libraryLabel(chosenLibrary) : "" })}</p>
          <div className="modal-actions">
            <button type="button" onClick={() => setConfirmReplace(false)}>
              {t("common.cancel")}
            </button>
            <button
              type="button"
              className="primary"
              onClick={() => {
                setConfirmReplace(false);
                void save(true);
              }}
            >
              {t("designer.replace.confirm")}
            </button>
          </div>
        </Modal>
      )}
      {leave && (
        <Modal title={t("designer.leave.title")} onEscape={onLeave}>
          <p>{t("designer.leave.text")}</p>
          <div className="modal-actions">
            <button type="button" onClick={onLeave}>
              {t("common.cancel")}
            </button>
            <button
              type="button"
              className="primary"
              onClick={() => {
                const then = leave;
                setLeave(null);
                setDirty(false);
                then();
              }}
            >
              {t("designer.leave.discard")}
            </button>
          </div>
        </Modal>
      )}
    </div>
  );
}

