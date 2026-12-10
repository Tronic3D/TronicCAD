import { useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import { backend, FootprintEntry, FootprintPreview as FootprintShape, SourceFootprint } from "../api/backend";
import { errorMessage } from "../components/format";
import { FootprintPreview } from "../components/Preview";
import { FootprintChooser, pinCount } from "./FootprintChooser";
import { partName } from "./LibraryPanel";
import { formatLength } from "../components/grid";
import { Component, EditCommand, Label, NetHighlight, SchematicView, SymbolDef, Violation } from "./types";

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

/** A picture of the chosen footprint under its choice. */
function FootprintPicture(props: { id: string }) {
  const { t } = useTranslation();
  const [shape, setShape] = useState<FootprintShape | null>(null);
  useEffect(() => {
    let current = true;
    setShape(null);
    backend.sources
      .footprintPreview(props.id)
      .then((found) => {
        if (current) setShape(found);
      })
      .catch(() => undefined);
    return () => {
      current = false;
    };
  }, [props.id]);
  if (!shape) return null;
  return (
    <div className="footprint-preview">
      <FootprintPreview footprint={shape} label={t("schematic.properties.footprintPreview", { name: shape.name })} width={220} height={120} />
    </div>
  );
}

/** The editable properties of a placed part; also shown in the board editor. */
export function ComponentProperties(props: {
  component: Component;
  symbol: SymbolDef | undefined;
  sheet: number;
  onCommand: (command: EditCommand) => void;
  /** The board editor has its own footprint swap. */
  hideFootprintChooser?: boolean;
}) {
  const { t } = useTranslation();
  const { component, symbol, sheet } = props;
  const [reference, setReference] = useState(component.reference);
  const [value, setValue] = useState(component.value);
  const [footprints, setFootprints] = useState<FootprintEntry[]>([]);
  const [fitting, setFitting] = useState<SourceFootprint[]>([]);
  const [previewed, setPreviewed] = useState<string | null>(null);
  const [datasheet, setDatasheet] = useState(component.datasheet ?? "");
  const [datasheetProblem, setDatasheetProblem] = useState<string | null>(null);
  useEffect(() => {
    backend.schematic
      .footprints()
      .then(setFootprints)
      .catch(() => setFootprints([]));
  }, []);
  // A part from a library source: the footprints its library names as fitting.
  const symbolId = symbol?.id;
  useEffect(() => {
    if (!symbolId?.startsWith("kicad:")) {
      setFitting([]);
      return;
    }
    let current = true;
    backend.sources
      .footprints(symbolId)
      .then((found) => {
        if (current) setFitting(found);
      })
      .catch(() => {
        if (current) setFitting([]);
      });
    return () => {
      current = false;
    };
  }, [symbolId]);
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
      {symbol && symbol.kind !== "supply_port" && !props.hideFootprintChooser && (
        <FootprintChooser
          current={component.footprint ?? symbol.part.footprint ?? null}
          pins={pinCount(symbol.pins)}
          builtin={footprints}
          fitting={fitting}
          onPreview={setPreviewed}
          onChoose={(footprint) => props.onCommand({ type: "set_footprint", sheet, id: component.id, footprint })}
        />
      )}
      {symbol && symbol.kind !== "supply_port" && !props.hideFootprintChooser && (previewed ?? component.footprint ?? symbol.part.footprint) && (
        <FootprintPicture id={(previewed ?? component.footprint ?? symbol.part.footprint) as string} />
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
          onCommand={props.onCommand}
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
  const warnings = violations.length - errors;
  return (
    <>
      <p className="erc-summary" role="status" aria-label={t("schematic.erc.summaryLabel")}>
        {violations.length === 0
          ? t("schematic.erc.clean")
          : t("schematic.erc.summary", { errors, warnings })}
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
          <Properties view={props.view} selection={props.selection} highlight={props.highlight} onCommand={props.onCommand} />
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
