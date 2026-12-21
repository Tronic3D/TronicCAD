// Settings of the schematic and the board editor: grid unit and size, the
// crosshair, and for the schematic the frame new projects start with.
import { useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import { backend, Crosshair, EditorView, GridUnit, SettingKey } from "../api/backend";
import { errorMessage } from "../components/format";
import { FrameDialog } from "../schematic/FrameDialog";
import type { DrawingFrame, TitleBlockTemplate } from "../schematic/frame";
import { formatGrid, GRID_CHOICES, pinsOnGrid } from "../components/grid";

type Editor = "schematic" | "pcb";

/** The frame chosen for new projects, as the entry of the list. */
function frameChoice(frame: DrawingFrame | null, builtins: TitleBlockTemplate[]): string {
  if (!frame) return "none";
  const index = builtins.findIndex((template) => template.name === frame.template.name);
  return index >= 0 ? `builtin:${index}` : "own";
}

function DefaultFrame(props: { onFailure: (message: string | null) => void }) {
  const { t } = useTranslation();
  const { onFailure } = props;
  const [frame, setFrame] = useState<DrawingFrame | null | undefined>(undefined);
  const [builtins, setBuiltins] = useState<TitleBlockTemplate[]>([]);
  const [editing, setEditing] = useState(false);

  useEffect(() => {
    Promise.all([backend.frame.defaultFrame(), backend.frame.templates()])
      .then(([found, templates]) => {
        setFrame(found);
        setBuiltins(templates);
      })
      .catch((error: unknown) => onFailure(errorMessage(t, error)));
  }, [onFailure, t]);

  const store = async (next: DrawingFrame | null) => {
    onFailure(null);
    try {
      setFrame(await backend.frame.setDefaultFrame(next));
    } catch (error) {
      onFailure(errorMessage(t, error));
    }
  };

  const choose = async (value: string) => {
    if (value === "none") return store(null);
    const template = builtins[Number(value.replace("builtin:", ""))];
    if (!template) return;
    // The paper stays if it fits the series of the block, else the smallest of it.
    const iso = template.name === builtins[0]?.name;
    const keep = frame && (frame.format.size.length === 2) === iso;
    const format = keep ? frame.format : { size: iso ? "a4" : "ansi_a", orientation: "landscape" as const };
    const created = await backend.frame.create(format as DrawingFrame["format"]);
    await store({ ...created, template, logo: frame?.logo ?? null, values: frame?.values ?? {} });
  };

  if (frame === undefined) return <p className="muted">{t("frame.loading")}</p>;
  return (
    <>
      <div className="field-row">
        <label className="field">
          <span>{t("settings.editor.frame")}</span>
          <select value={frameChoice(frame, builtins)} onChange={(event) => void choose(event.target.value)}>
            <option value="none">{t("settings.editor.noFrame")}</option>
            {builtins.map((template, index) => (
              <option key={template.name} value={`builtin:${index}`}>
                {t("frame.builtinTemplate", { name: template.name })}
              </option>
            ))}
            {frameChoice(frame, builtins) === "own" && <option value="own">{frame?.template.name || t("frame.ownTemplate")}</option>}
          </select>
        </label>
        <button type="button" onClick={() => setEditing(true)}>
          {t("settings.editor.editFrame")}
        </button>
      </div>
      <p className="muted hint">
        {frame ? t("settings.editor.frameHint", { size: t(`frame.sizes.${frame.format.size}`) }) : t("settings.editor.noFrameHint")}
      </p>
      {editing && <FrameDialog forDefault onApply={(next) => store(next)} onClose={() => setEditing(false)} />}
    </>
  );
}

export function EditorSection(props: { editor: Editor; view: EditorView; onChanged: () => void; onFailure: (message: string | null) => void }) {
  const { t, i18n } = useTranslation();
  const { editor } = props;
  // The controls follow a click at once and go back if saving fails.
  const [view, setView] = useState(props.view);
  useEffect(() => setView(props.view), [props.view]);

  const change = async (name: "grid_unit" | "grid" | "crosshair" | "crosshair_always", value: string) => {
    props.onFailure(null);
    const before = view;
    setView((current) => ({
      ...current,
      ...(name === "grid_unit" ? { gridUnit: value as GridUnit } : {}),
      ...(name === "grid" ? { grid: Number(value) } : {}),
      ...(name === "crosshair" ? { crosshair: value as Crosshair } : {}),
      ...(name === "crosshair_always" ? { crosshairAlways: value === "true" } : {}),
    }));
    try {
      await backend.setSetting(`${editor}_${name}` as SettingKey, value);
      props.onChanged();
    } catch (error) {
      setView(before);
      props.onFailure(errorMessage(t, error));
    }
  };

  const changeUnit = async (unit: GridUnit) => {
    // The grid follows the unit: the size of the new unit nearest the old one. Both are
    // set and sent at once, so that a size chosen right after is not overwritten later.
    const choices = GRID_CHOICES[editor][unit];
    const grid = choices.includes(view.grid)
      ? view.grid
      : choices.reduce((best, size) => (Math.abs(size - view.grid) < Math.abs(best - view.grid) ? size : best));
    props.onFailure(null);
    const before = view;
    setView((current) => ({ ...current, gridUnit: unit, grid }));
    try {
      const saved = [backend.setSetting(`${editor}_grid_unit` as SettingKey, unit)];
      if (grid !== view.grid) saved.push(backend.setSetting(`${editor}_grid` as SettingKey, String(grid)));
      await Promise.all(saved);
      props.onChanged();
    } catch (error) {
      setView(before);
      props.onFailure(errorMessage(t, error));
    }
  };

  return (
    <div className="editor-section" data-testid={`${editor}-settings`}>
      {editor === "schematic" && (
        <fieldset>
          <legend>{t("settings.editor.frameTitle")}</legend>
          <DefaultFrame onFailure={props.onFailure} />
        </fieldset>
      )}
      <fieldset>
        <legend>{t("settings.editor.grid")}</legend>
        <div className="segmented" role="radiogroup" aria-label={t("settings.editor.unit")}>
          {(["mil", "mm"] as GridUnit[]).map((unit) => (
            <label key={unit} className="check-row">
              <input type="radio" name={`${editor}-unit`} checked={view.gridUnit === unit} onChange={() => void changeUnit(unit)} />
              <span>{t(`settings.editor.units.${unit}`)}</span>
            </label>
          ))}
        </div>
        <label className="field">
          <span>{t("settings.editor.size")}</span>
          <select value={view.grid} onChange={(event) => void change("grid", event.target.value)}>
            {GRID_CHOICES[editor][view.gridUnit].map((grid) => (
              <option key={grid} value={grid}>
                {formatGrid(grid, view.gridUnit, i18n.language)}
              </option>
            ))}
          </select>
        </label>
        {editor === "schematic" && !pinsOnGrid(view.grid) && (
          <p className="sim-warning" role="status">
            {t("settings.editor.offGrid")}
          </p>
        )}
      </fieldset>
      <fieldset>
        <legend>{t("settings.editor.crosshair")}</legend>
        {(["small", "full"] as Crosshair[]).map((kind) => (
          <label key={kind} className="check-row">
            <input type="radio" name={`${editor}-crosshair`} checked={view.crosshair === kind} onChange={() => void change("crosshair", kind)} />
            <span>{t(`settings.editor.crosshairs.${kind}`)}</span>
          </label>
        ))}
        <label className="check-row">
          <input type="checkbox" checked={view.crosshairAlways} onChange={(event) => void change("crosshair_always", String(event.target.checked))} />
          <span>{t("settings.editor.crosshairAlways")}</span>
        </label>
        <p className="muted hint">{t("settings.editor.crosshairHint")}</p>
      </fieldset>
    </div>
  );
}
