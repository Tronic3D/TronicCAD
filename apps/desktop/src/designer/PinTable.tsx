import { useState } from "react";
import { useTranslation } from "react-i18next";
import { Modal } from "../components/dialogs";
import { PinDef, PinDirection, PinKind, PinStyle } from "../schematic/types";
import { DIRECTIONS, nextPinNumber, PIN_GRID, PIN_LENGTHS } from "./symbol";

export const PIN_KINDS: PinKind[] = ["input", "output", "bidirectional", "tri_state", "passive", "power_in", "power_out", "open_collector", "open_emitter", "not_connected"];
export const PIN_STYLES: PinStyle[] = ["line", "inverted", "clock", "inverted_clock", "input_low", "output_low", "falling_edge", "non_logic"];

const mm = (nm: number) => String(Math.round((nm / 1_000_000) * 1000) / 1000);

/** Reads a coordinate in millimetres and puts it on the pin grid; null if it is no number. */
export function pinCoordinate(text: string): number | null {
  const value = Number(text.trim().replace(",", "."));
  if (!Number.isFinite(value) || text.trim() === "") return null;
  return Math.round((value * 1_000_000) / PIN_GRID) * PIN_GRID;
}

/** Pins of the same name together, in the order they first appear. */
export function pinGroups(pins: PinDef[]): { name: string; indexes: number[] }[] {
  const groups = new Map<string, number[]>();
  pins.forEach((pin, index) => groups.set(pin.name, [...(groups.get(pin.name) ?? []), index]));
  return [...groups].map(([name, indexes]) => ({ name, indexes }));
}

/**
 * All pins of a symbol as a table, like KiCad's pin table: number, name,
 * electrical type, graphic style, position, direction and length can be
 * changed for many pins at once. Changes apply only with "Übernehmen".
 */
export function PinTable(props: { pins: PinDef[]; onApply: (pins: PinDef[]) => void; onClose: () => void }) {
  const { t } = useTranslation();
  const [rows, setRows] = useState<PinDef[]>(() => structuredClone(props.pins));
  const [positions, setPositions] = useState(() => props.pins.map((pin) => ({ x: mm(pin.at.x), y: mm(pin.at.y) })));
  const [grouped, setGrouped] = useState(false);
  const set = (index: number, patch: Partial<PinDef>) => setRows((list) => list.map((pin, i) => (i === index ? { ...pin, ...patch } : pin)));
  /** A change of a group row applies to every pin of that name. */
  const setGroup = (name: string, patch: Partial<PinDef>) => setRows((list) => list.map((pin) => (pin.name === name ? { ...pin, ...patch } : pin)));
  const groups = pinGroups(rows);
  const numbers = rows.map((pin) => pin.number.trim());
  const duplicate = numbers.find((number, index) => number !== "" && numbers.indexOf(number) !== index);
  const badPosition = positions.findIndex((p) => pinCoordinate(p.x) === null || pinCoordinate(p.y) === null);
  const empty = numbers.findIndex((number) => number === "");
  const problem =
    duplicate !== undefined
      ? t("designer.symbol.problem.duplicate", { number: duplicate })
      : empty >= 0
        ? t("designer.pinTable.noNumber", { row: empty + 1 })
        : badPosition >= 0
          ? t("designer.pinTable.badPosition", { row: badPosition + 1 })
          : null;
  const apply = () => {
    if (problem) return;
    props.onApply(
      rows.map((pin, index) => ({
        ...pin,
        number: pin.number.trim(),
        at: { x: pinCoordinate(positions[index]?.x ?? "0") ?? 0, y: pinCoordinate(positions[index]?.y ?? "0") ?? 0 },
      })),
    );
  };
  const add = () => {
    const number = nextPinNumber(rows);
    const lowest = Math.max(0, ...rows.map((pin) => pin.at.y)) + PIN_GRID * 2;
    setRows([...rows, { number, name: number, kind: "passive", at: { x: -6 * PIN_GRID, y: rows.length ? lowest : 0 }, direction: "right", length: 3 * PIN_GRID, hide_name: false, hide_number: false }]);
    setPositions([...positions, { x: mm(-6 * PIN_GRID), y: mm(rows.length ? lowest : 0) }]);
  };
  const remove = (index: number) => {
    setRows(rows.filter((_, i) => i !== index));
    setPositions(positions.filter((_, i) => i !== index));
  };
  return (
    <Modal title={t("designer.pinTable.title")} onEscape={props.onClose} wide>
      <p className="muted hint">{t("designer.pinTable.hint")}</p>
      <label className="check-row">
        <input type="checkbox" checked={grouped} onChange={(event) => setGrouped(event.target.checked)} />
        <span>{t("designer.pinTable.grouped")}</span>
      </label>
      {grouped ? (
        <div className="pin-table-scroll">
          <table className="pad-table pin-table" aria-label={t("designer.pinTable.groups")} data-testid="pin-groups">
            <thead>
              <tr>
                <th>{t("designer.symbol.pinName")}</th>
                <th>{t("designer.pinTable.numbers")}</th>
                <th>{t("designer.symbol.pinKind")}</th>
                <th>{t("designer.symbol.pinStyle")}</th>
                <th>{t("designer.pinTable.nameShown")}</th>
                <th>{t("designer.pinTable.numberShown")}</th>
              </tr>
            </thead>
            <tbody>
              {groups.map((group) => {
                const first = rows[group.indexes[0] ?? 0] as PinDef;
                const same = <K extends keyof PinDef>(key: K) => group.indexes.every((i) => rows[i]?.[key] === first[key]);
                return (
                  <tr key={group.name}>
                    <td>{group.name}</td>
                    <td>{group.indexes.map((i) => rows[i]?.number).join(", ")}</td>
                    <td>
                      <select aria-label={`${t("designer.symbol.pinKind")} ${group.name}`} value={same("kind") ? first.kind : ""} onChange={(event) => setGroup(group.name, { kind: event.target.value as PinKind })}>
                        {!same("kind") && <option value="">{t("designer.pinTable.mixed")}</option>}
                        {PIN_KINDS.map((kind) => (
                          <option key={kind} value={kind}>
                            {t(`designer.symbol.kinds.${kind}`)}
                          </option>
                        ))}
                      </select>
                    </td>
                    <td>
                      <select
                        aria-label={`${t("designer.symbol.pinStyle")} ${group.name}`}
                        value={group.indexes.every((i) => (rows[i]?.style ?? "line") === (first.style ?? "line")) ? (first.style ?? "line") : ""}
                        onChange={(event) => setGroup(group.name, { style: event.target.value as PinStyle })}
                      >
                        {PIN_STYLES.map((style) => (
                          <option key={style} value={style}>
                            {t(`designer.symbol.styles.${style}`)}
                          </option>
                        ))}
                      </select>
                    </td>
                    <td>
                      <input type="checkbox" aria-label={`${t("designer.pinTable.nameShown")} ${group.name}`} checked={!first.hide_name} onChange={(event) => setGroup(group.name, { hide_name: !event.target.checked })} />
                    </td>
                    <td>
                      <input type="checkbox" aria-label={`${t("designer.pinTable.numberShown")} ${group.name}`} checked={!first.hide_number} onChange={(event) => setGroup(group.name, { hide_number: !event.target.checked })} />
                    </td>
                  </tr>
                );
              })}
            </tbody>
          </table>
        </div>
      ) : (
      <div className="pin-table-scroll">
        <table className="pad-table pin-table" aria-label={t("designer.pinTable.title")} data-testid="pin-table">
          <thead>
            <tr>
              <th>{t("designer.symbol.pinNumber")}</th>
              <th>{t("designer.symbol.pinName")}</th>
              <th>{t("designer.symbol.pinKind")}</th>
              <th>{t("designer.symbol.pinStyle")}</th>
              <th>{t("designer.pinTable.x")}</th>
              <th>{t("designer.pinTable.y")}</th>
              <th>{t("designer.symbol.pinDirection")}</th>
              <th>{t("designer.symbol.pinLength")}</th>
              <th>{t("designer.pinTable.nameShown")}</th>
              <th>{t("designer.pinTable.numberShown")}</th>
              <th />
            </tr>
          </thead>
          <tbody>
            {rows.map((pin, index) => (
              <tr key={index}>
                <td>
                  <input aria-label={`${t("designer.symbol.pinNumber")} ${index + 1}`} value={pin.number} maxLength={16} onChange={(event) => set(index, { number: event.target.value })} />
                </td>
                <td>
                  <input aria-label={`${t("designer.symbol.pinName")} ${index + 1}`} value={pin.name} maxLength={40} onChange={(event) => set(index, { name: event.target.value })} />
                </td>
                <td>
                  <select aria-label={`${t("designer.symbol.pinKind")} ${index + 1}`} value={pin.kind} onChange={(event) => set(index, { kind: event.target.value as PinKind })}>
                    {PIN_KINDS.map((kind) => (
                      <option key={kind} value={kind}>
                        {t(`designer.symbol.kinds.${kind}`)}
                      </option>
                    ))}
                  </select>
                </td>
                <td>
                  <select aria-label={`${t("designer.symbol.pinStyle")} ${index + 1}`} value={pin.style ?? "line"} onChange={(event) => set(index, { style: event.target.value as PinStyle })}>
                    {PIN_STYLES.map((style) => (
                      <option key={style} value={style}>
                        {t(`designer.symbol.styles.${style}`)}
                      </option>
                    ))}
                  </select>
                </td>
                {(["x", "y"] as const).map((axis) => (
                  <td key={axis}>
                    <input
                      className="short-input"
                      inputMode="decimal"
                      aria-label={`${t(`designer.pinTable.${axis}`)} ${index + 1}`}
                      aria-invalid={pinCoordinate(positions[index]?.[axis] ?? "") === null}
                      value={positions[index]?.[axis] ?? ""}
                      onChange={(event) => setPositions(positions.map((p, i) => (i === index ? { ...p, [axis]: event.target.value } : p)))}
                    />
                  </td>
                ))}
                <td>
                  <select aria-label={`${t("designer.symbol.pinDirection")} ${index + 1}`} value={pin.direction} onChange={(event) => set(index, { direction: event.target.value as PinDirection })}>
                    {DIRECTIONS.map((direction) => (
                      <option key={direction} value={direction}>
                        {t(`designer.symbol.directions.${direction}`)}
                      </option>
                    ))}
                  </select>
                </td>
                <td>
                  <select aria-label={`${t("designer.symbol.pinLength")} ${index + 1}`} value={pin.length} onChange={(event) => set(index, { length: Number(event.target.value) })}>
                    {[...new Set([...PIN_LENGTHS, pin.length])].map((length) => (
                      <option key={length} value={length}>
                        {mm(length)} mm
                      </option>
                    ))}
                  </select>
                </td>
                <td>
                  <input type="checkbox" aria-label={`${t("designer.pinTable.nameShown")} ${index + 1}`} checked={!pin.hide_name} onChange={(event) => set(index, { hide_name: !event.target.checked })} />
                </td>
                <td>
                  <input type="checkbox" aria-label={`${t("designer.pinTable.numberShown")} ${index + 1}`} checked={!pin.hide_number} onChange={(event) => set(index, { hide_number: !event.target.checked })} />
                </td>
                <td>
                  <button type="button" className="icon-only" aria-label={t("designer.pinTable.remove", { number: pin.number })} onClick={() => remove(index)}>
                    ×
                  </button>
                </td>
              </tr>
            ))}
          </tbody>
        </table>
      </div>
      )}
      <p className="muted">{t("designer.pinTable.count", { count: rows.length })}</p>
      {problem && (
        <p className="field-error" role="alert">
          {problem}
        </p>
      )}
      <div className="modal-actions">
        <button type="button" onClick={add}>
          {t("designer.pinTable.add")}
        </button>
        <button type="button" onClick={props.onClose}>
          {t("common.cancel")}
        </button>
        <button type="button" className="primary" disabled={problem !== null} onClick={apply}>
          {t("designer.pinTable.apply")}
        </button>
      </div>
    </Modal>
  );
}
