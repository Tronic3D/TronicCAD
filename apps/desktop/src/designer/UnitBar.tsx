import { useTranslation } from "react-i18next";
import { SymbolUnit } from "../schematic/types";
import { Sheet } from "./units";

/**
 * The units of the symbol as tabs over the drawing area: choose, add, copy,
 * rename and remove one, and switch between its normal and its second form.
 */
export function UnitBar(props: {
  units: SymbolUnit[];
  sheet: Sheet;
  onSheet: (sheet: Sheet) => void;
  onAdd: () => void;
  onCopy: () => void;
  onRemove: () => void;
  onRename: (name: string) => void;
  onAlternate: (present: boolean) => void;
}) {
  const { t } = useTranslation();
  const { units, sheet } = props;
  const unit = units[sheet.unit];
  if (!unit) {
    return (
      <div className="unit-bar" data-testid="unit-bar">
        <button type="button" title={t("designer.units.splitHint")} onClick={props.onAdd}>
          {t("designer.units.split")}
        </button>
      </div>
    );
  }
  return (
    <div className="unit-bar" data-testid="unit-bar">
      <div role="tablist" aria-label={t("designer.units.tabs")} className="unit-tabs">
        {units.map((entry, index) => (
          <button
            key={index}
            type="button"
            role="tab"
            aria-selected={index === sheet.unit}
            className={index === sheet.unit ? "unit-tab unit-tab-active" : "unit-tab"}
            onClick={() => props.onSheet({ unit: index, alternate: false })}
          >
            {entry.name || "?"}
          </button>
        ))}
      </div>
      <button type="button" onClick={props.onAdd}>
        {t("designer.units.add")}
      </button>
      <button type="button" title={t("designer.units.copyHint")} onClick={props.onCopy}>
        {t("designer.units.copy")}
      </button>
      <button type="button" onClick={props.onRemove}>
        {t("designer.units.remove", { unit: unit.name })}
      </button>
      <label className="unit-name">
        <span>{t("designer.units.name")}</span>
        <input value={unit.name} maxLength={8} size={4} onChange={(event) => props.onRename(event.target.value)} />
      </label>
      <span className="tool-separator" aria-hidden="true" />
      {unit.alternate ? (
        <>
          <label className="check-row">
            <input type="checkbox" checked={sheet.alternate} onChange={(event) => props.onSheet({ unit: sheet.unit, alternate: event.target.checked })} />
            <span>{t("designer.units.showAlternate")}</span>
          </label>
          <button type="button" onClick={() => props.onAlternate(false)}>
            {t("designer.units.removeAlternate")}
          </button>
        </>
      ) : (
        <button type="button" title={t("designer.units.addAlternateHint")} onClick={() => props.onAlternate(true)}>
          {t("designer.units.addAlternate")}
        </button>
      )}
    </div>
  );
}
