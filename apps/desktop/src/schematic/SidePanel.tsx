import { useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import { backend } from "../api/backend";
import { errorMessage } from "../components/format";
import { DatasheetOffer } from "./DatasheetOffer";
import { partName } from "./LibraryPanel";
import { formatLength } from "../components/grid";
import { Component, EditCommand, Label, NetHighlight, PartUnits, SchematicView, SymbolDef, UnitSlot, Violation } from "./types";
import { freeSlots, sameSlot, slotsFor, unitReference } from "./units";

/** Lengths come as `…_nm` and read as millimetres in the language's format. */
export function ercParams(params: Record<string, string>, language: string): Record<string, string> {
  const out: Record<string, string> = {};
  for (const [key, value] of Object.entries(params)) {
    if (key.endsWith("_nm") && /^-?\d+$/.test(value)) out[key.slice(0, -3)] = formatLength(Number(value), "mm", language);
    else out[key] = value;
  }
  return out;
}

type Tab = "properties" | "erc" | "netlist";

/** Which unit of which part this is, its second form, and what of the part is still missing. */
function UnitProperties(props: {
  component: Component;
  symbol: SymbolDef;
  sheet: number;
  parts: PartUnits[];
  onCommand: (command: EditCommand) => void;
  onPlaceUnit?: (symbol: string, slot: UnitSlot) => void;
}) {
  const { t } = useTranslation();
  const { component, symbol, sheet, parts } = props;
  const unit = symbol.units?.find((entry) => entry.name === component.unit);
  if (!component.unit || !unit) return null;
  const slots = slotsFor(parts, symbol, component.unit);
  const here = slots.findIndex((slot) => sameSlot(slot, { reference: component.reference, unit: component.unit ?? "" }));
  const missing = freeSlots(parts, symbol).filter((slot) => slot.reference === component.reference);
  return (
    <div className="unit-properties" data-testid="unit-properties">
      <label className="field">
        <span>{t("schematic.units.unit")}</span>
        <select
          value={here}
          onChange={(event) => {
            const index = Number(event.target.value);
            const slot = slots[index];
            props.onCommand({
              type: "set_unit",
              sheet,
              id: component.id,
              slot: slot ? { reference: slot.reference, unit: slot.unit } : { reference: "", unit: component.unit ?? "" },
            });
          }}
        >
          {slots.map((slot, index) => (
            <option key={index} value={index}>
              {slot.taken && index !== here ? t("schematic.units.swapWith", { reference: unitReference(slot.reference, slot.unit) }) : unitReference(slot.reference, slot.unit)}
            </option>
          ))}
          <option value={slots.length}>{t("schematic.units.newPart", { unit: component.unit })}</option>
        </select>
      </label>
      {unit.alternate && (
        <label className="check-row">
          <input
            type="checkbox"
            checked={component.alternate ?? false}
            onChange={(event) => props.onCommand({ type: "set_alternate", sheet, id: component.id, alternate: event.target.checked })}
          />
          <span>{t("schematic.units.alternate")}</span>
        </label>
      )}
      {missing.length > 0 && props.onPlaceUnit && (
        <div className="unit-missing">
          <span className="muted">{t("schematic.units.missing")}</span>
          {missing.map((slot) => (
            <button key={slot.unit} type="button" title={t("schematic.units.place", { reference: unitReference(slot.reference, slot.unit) })} onClick={() => props.onPlaceUnit?.(symbol.id, slot)}>
              {unitReference(slot.reference, slot.unit)}
            </button>
          ))}
        </div>
      )}
      <p className="muted hint">{t("schematic.units.shared", { reference: component.reference })}</p>
    </div>
  );
}

/** The editable properties of a placed part; also shown in the board editor. */
export function ComponentProperties(props: {
  component: Component;
  symbol: SymbolDef | undefined;
  sheet: number;
  /** The parts drawn in units; without them the unit is only named. */
  parts?: PartUnits[];
  onCommand: (command: EditCommand) => void;
  onPlaceUnit?: (symbol: string, slot: UnitSlot) => void;
}) {
  const { t } = useTranslation();
  const { component, symbol, sheet } = props;
  const [reference, setReference] = useState(component.reference);
  const [value, setValue] = useState(component.value);
  const [datasheet, setDatasheet] = useState(component.datasheet ?? "");
  const [datasheetProblem, setDatasheetProblem] = useState<string | null>(null);
  useEffect(() => {
    setReference(component.reference);
    setValue(component.value);
  }, [component.reference, component.value]);
  useEffect(() => {
    setDatasheet(component.datasheet ?? "");
    setDatasheetProblem(null);
  }, [component.datasheet, component.id]);

  const commitDatasheet = (link: string) => {
    if (link.trim() !== (component.datasheet ?? "")) {
      props.onCommand({ type: "set_datasheet", sheet, id: component.id, datasheet: link.trim() || null });
    }
  };
  // The part's own link, or else the one of its symbol.
  const effectiveDatasheet = component.datasheet ?? symbol?.part.datasheet ?? null;
  const openDatasheet = async () => {
    if (!effectiveDatasheet) return;
    setDatasheetProblem(null);
    try {
      await backend.schematic.openDatasheet(effectiveDatasheet);
    } catch (error) {
      setDatasheetProblem(errorMessage(t, error));
    }
  };
  const chooseDatasheetFile = async () => {
    try {
      const path = await backend.pickOpenFile(t("schematic.properties.datasheetFilter"), "pdf");
      if (path) {
        setDatasheet(path);
        commitDatasheet(path);
      }
    } catch (error) {
      setDatasheetProblem(errorMessage(t, error));
    }
  };

  const commit = () => {
    if (reference !== component.reference || value !== component.value) {
      props.onCommand({ type: "set_component", sheet, id: component.id, reference, value });
    }
  };
  const missing = t("schematic.properties.notAssigned");
  return (
    <>
      <label className="field">
        <span>{t("schematic.properties.reference")}</span>
        <input
          value={reference}
          onChange={(event) => setReference(event.target.value)}
          onBlur={commit}
          onKeyDown={(event) => {
            if (event.key === "Enter") commit();
          }}
        />
      </label>
      <label className="field">
        <span>{t("schematic.properties.value")}</span>
        <input
          value={value}
          onChange={(event) => setValue(event.target.value)}
          onBlur={commit}
          onKeyDown={(event) => {
            if (event.key === "Enter") commit();
          }}
        />
      </label>
      {props.parts && symbol && component.unit && (
        <UnitProperties component={component} symbol={symbol} sheet={sheet} parts={props.parts} onCommand={props.onCommand} onPlaceUnit={props.onPlaceUnit} />
      )}
      {(component.reference_at || component.value_at) && (
        <button
          type="button"
          onClick={() => {
            if (component.reference_at) props.onCommand({ type: "move_text", sheet, id: component.id, field: "reference", offset: null });
            if (component.value_at) props.onCommand({ type: "move_text", sheet, id: component.id, field: "value", offset: null });
          }}
        >
          {t("schematic.properties.resetTexts")}
        </button>
      )}
      {symbol && symbol.kind !== "supply_port" && (
        <div className="field">
          <span>{t("schematic.properties.datasheet")}</span>
          <input
            aria-label={t("schematic.properties.datasheet")}
            value={datasheet}
            placeholder={symbol.part.datasheet ?? t("schematic.properties.datasheetPlaceholder")}
            onChange={(event) => setDatasheet(event.target.value)}
            onBlur={() => commitDatasheet(datasheet)}
            onKeyDown={(event) => {
              if (event.key === "Enter") commitDatasheet(datasheet);
            }}
          />
          <div className="datasheet-actions">
            <button type="button" onClick={() => void chooseDatasheetFile()}>
              {t("schematic.properties.datasheetFile")}
            </button>
            <button type="button" disabled={!effectiveDatasheet} onClick={() => void openDatasheet()}>
              {t("schematic.properties.datasheetOpen")}
            </button>
          </div>
          {(!effectiveDatasheet || effectiveDatasheet.includes("://")) && (
            <DatasheetOffer
              names={[component.value, symbol.name, symbol.default_value, symbol.part.part_number ?? ""]}
              onChoose={(path) => {
                setDatasheet(path);
                commitDatasheet(path);
              }}
            />
          )}
          {datasheetProblem && (
            <p className="field-error" role="alert">
              {datasheetProblem}
            </p>
          )}
        </div>
      )}
      {symbol && (
        <dl className="facts facts-narrow">
          <dt>{t("schematic.properties.symbol")}</dt>
          <dd>{partName(t, symbol)}</dd>
          <dt>{t("schematic.properties.pins")}</dt>
          <dd>
            <details className="pin-list" data-testid="pin-list">
              <summary>{symbol.pins.length}</summary>
              <table>
                <tbody>
                  {[...symbol.pins]
                    .sort((a, b) => a.number.localeCompare(b.number, undefined, { numeric: true }))
                    .map((pin) => (
                      <tr key={pin.number}>
                        <td className="mono">{pin.number}</td>
                        <td>{pin.name}</td>
                      </tr>
                    ))}
                </tbody>
              </table>
            </details>
          </dd>
          <dt>{t("schematic.properties.model3d")}</dt>
          <dd>{symbol.part.model_3d ?? missing}</dd>
          <dt>{t("schematic.properties.manufacturer")}</dt>
          <dd>{symbol.part.manufacturer ?? missing}</dd>
          <dt>{t("schematic.properties.partNumber")}</dt>
          <dd>{symbol.part.part_number ?? missing}</dd>
          <dt>{t("schematic.properties.source")}</dt>
          <dd>{symbol.provenance.source}</dd>
          <dt>{t("schematic.properties.license")}</dt>
          <dd>{symbol.provenance.license}</dd>
          {symbol.provenance.author && (
            <>
              <dt>{t("schematic.properties.author")}</dt>
              <dd data-testid="part-author">{symbol.provenance.author}</dd>
            </>
          )}
        </dl>
      )}
      {symbol?.provenance.changes && symbol.provenance.changes.length > 0 && (
        <div className="changes-note" data-testid="part-changes">
          <strong>{t("schematic.properties.changes")}</strong>
          <ul>
            {symbol.provenance.changes.map((change) => (
              <li key={change}>{t(`sources.changes.${change}`, { defaultValue: change })}</li>
            ))}
          </ul>
        </div>
      )}
      {symbol && !symbol.provenance.reviewed && (
        <p className="review-note">{t("schematic.properties.notReviewed")}</p>
      )}
    </>
  );
}

function LabelProperties(props: { label: Label; sheet: number; onCommand: (command: EditCommand) => void }) {
  const { t } = useTranslation();
  const { label, sheet } = props;
  const [name, setName] = useState(label.name);
  useEffect(() => setName(label.name), [label.name]);
  const commit = () => {
    if (name !== label.name) props.onCommand({ type: "set_label", sheet, id: label.id, name });
  };
  return (
    <>
      <label className="field">
        <span>{t("schematic.labelName")}</span>
        <input
          value={name}
          onChange={(event) => setName(event.target.value)}
          onBlur={commit}
          onKeyDown={(event) => {
            if (event.key === "Enter") commit();
          }}
        />
      </label>
      <p className="muted">{t(`schematic.labelKinds.${label.kind}`)}</p>
    </>
  );
}

function Properties(props: {
  view: SchematicView;
  selection: ReadonlySet<number>;
  highlight: NetHighlight | null;
  onCommand: (command: EditCommand) => void;
  onPlaceUnit?: (symbol: string, slot: UnitSlot) => void;
}) {
  const { t } = useTranslation();
  const { view, selection } = props;
  const only = selection.size === 1 ? [...selection][0] : undefined;
  const component = view.sheet.components.find((item) => item.id === only);
  const label = view.sheet.labels.find((item) => item.id === only);
  return (
    <>
      {selection.size === 0 && <p className="muted">{t("schematic.properties.none")}</p>}
      {selection.size > 1 && <p className="muted">{t("schematic.properties.many", { count: selection.size })}</p>}
      {component && (
        <ComponentProperties
          key={component.id}
          component={component}
          symbol={view.symbols[component.symbol]}
          sheet={view.sheet.id}
          parts={view.parts}
          onCommand={props.onCommand}
          onPlaceUnit={props.onPlaceUnit}
        />
      )}
      {label && <LabelProperties key={label.id} label={label} sheet={view.sheet.id} onCommand={props.onCommand} />}
      {props.highlight && (
        <p className="net-name">
          {t("schematic.properties.net")}: <strong className="selectable">{props.highlight.name}</strong>
        </p>
      )}
    </>
  );
}

function ErcResults(props: {
  violations: Violation[] | null;
  stale: boolean;
  sheets: SchematicView["sheets"];
  onRun: () => void;
  onViolation: (violation: Violation) => void;
}) {
  const { t, i18n } = useTranslation();
  const { violations } = props;
  if (!violations) {
    return (
      <>
        <p className="muted">{t("schematic.erc.notRun")}</p>
        <button type="button" onClick={props.onRun}>
          {t("schematic.runErc")}
        </button>
      </>
    );
  }
  const errors = violations.filter((violation) => violation.severity === "error").length;
  const notes = violations.filter((violation) => violation.severity === "note").length;
  const warnings = violations.length - errors - notes;
  return (
    <>
      <p className="erc-summary" role="status" aria-label={t("schematic.erc.summaryLabel")}>
        {violations.length === 0
          ? t("schematic.erc.clean")
          : t("schematic.erc.summary", { errors, warnings })}
        {notes > 0 && `, ${t("schematic.erc.notes", { notes })}`}
      </p>
      {props.stale && <p className="review-note">{t("schematic.erc.stale")}</p>}
      <ul className="erc-list">
        {violations.map((violation, index) => (
          <li key={`${violation.code}-${violation.at.x}-${violation.at.y}-${index}`}>
            <button
              type="button"
              className={`erc-item erc-${violation.severity}`}
              onClick={() => props.onViolation(violation)}
            >
              <strong>{t(`schematic.erc.severity.${violation.severity}`)}</strong>
              <span>{t(`erc.${violation.code}`, ercParams(violation.params, i18n.language))}</span>
              <small>{props.sheets.find((sheet) => sheet.id === violation.sheet)?.name}</small>
            </button>
          </li>
        ))}
      </ul>
    </>
  );
}

function NetlistView(props: { revision: number; onError: (error: unknown) => void }) {
  const { t } = useTranslation();
  const [text, setText] = useState<string>("");
  const { onError } = props;
  useEffect(() => {
    backend.schematic
      .netlist()
      .then((result) => setText(result.text))
      .catch(onError);
  }, [props.revision, onError]);
  const exportFile = async () => {
    try {
      const path = await backend.pickSaveFile(t("fileFilter.netlist"), "net");
      if (path) await backend.schematic.exportNetlist(path);
    } catch (error) {
      onError(error);
    }
  };
  return (
    <>
      <button type="button" onClick={() => void exportFile()}>
        {t("schematic.exportNetlist")}
      </button>
      <pre className="netlist selectable" aria-label={t("schematic.tabs.netlist")}>
        {text}
      </pre>
    </>
  );
}

export function SidePanel(props: {
  tab: Tab;
  onTab: (tab: Tab) => void;
  view: SchematicView;
  selection: ReadonlySet<number>;
  highlight: NetHighlight | null;
  violations: Violation[] | null;
  ercStale: boolean;
  netlistRevision: number;
  onRunErc: () => void;
  onViolation: (violation: Violation) => void;
  onCommand: (command: EditCommand) => void;
  onPlaceUnit?: (symbol: string, slot: UnitSlot) => void;
  onError: (error: unknown) => void;
}) {
  const { t } = useTranslation();
  const tabs: Tab[] = ["properties", "erc", "netlist"];
  return (
    <aside className="side-panel">
      <div className="side-tabs" role="tablist">
        {tabs.map((tab) => (
          <button
            key={tab}
            type="button"
            role="tab"
            aria-selected={props.tab === tab}
            className={props.tab === tab ? "side-tab side-tab-active" : "side-tab"}
            onClick={() => props.onTab(tab)}
          >
            {t(`schematic.tabs.${tab}`)}
          </button>
        ))}
      </div>
      <div className="side-content">
        {props.tab === "properties" && (
          <Properties view={props.view} selection={props.selection} highlight={props.highlight} onCommand={props.onCommand} onPlaceUnit={props.onPlaceUnit} />
        )}
        {props.tab === "erc" && (
          <ErcResults
            violations={props.violations}
            stale={props.ercStale}
            sheets={props.view.sheets}
            onRun={props.onRunErc}
            onViolation={props.onViolation}
          />
        )}
        {props.tab === "netlist" && <NetlistView revision={props.netlistRevision} onError={props.onError} />}
      </div>
    </aside>
  );
}
