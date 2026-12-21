import { FormEvent, useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import { backend, FootprintEntry, PartEdit, PartView } from "../api/backend";
import { ComponentProperties } from "../schematic/SidePanel";
import { EditCommand } from "../schematic/types";
import { ElementKind, ELEMENT_KINDS, fromMm, kindOf, MM, parseMm, toMm } from "./geometry";
import { BoardView, DesignRules, DrcViolation, PcbCommand, PcbView } from "./types";
import { ProfileDialog } from "../profiles/ProfileDialog";
import type { ProfileStatus } from "../profiles/types";

type Tab = "properties" | "drc" | "rules";

const RULE_KEYS = [
  "min_clearance",
  "min_track_width",
  "track_width",
  "via_drill",
  "via_diameter",
  "min_drill",
  "max_drill",
  "min_annular_ring",
  "min_via_drill",
  "min_via_annular_ring",
  "min_hole_spacing",
  "edge_clearance",
  "mask_margin",
] as const;

type RuleKey = (typeof RULE_KEYS)[number];

/** Empty means: vias follow the general rule. */
const OPTIONAL: ReadonlySet<RuleKey> = new Set(["min_via_drill", "min_via_annular_ring"]);

/** The board's manufacturer profile, and the way to choose one. */
function ProfileLine(props: { board: BoardView; onView: (view: PcbView) => void; onError: (error: unknown) => void }) {
  const { t } = useTranslation();
  const { onError } = props;
  const [status, setStatus] = useState<ProfileStatus | null>(null);
  const [open, setOpen] = useState(false);
  useEffect(() => {
    let active = true;
    backend.profiles
      .list()
      .then((list) => active && setStatus(list.status))
      .catch(() => active && setStatus(null));
    return () => {
      active = false;
    };
  }, [props.board.rules, props.board.copper_layers]);
  return (
    <section className="profile-line" aria-label={t("profiles.current")}>
      <p>
        <strong>{t("profiles.current")}:</strong>{" "}
        {status ? `${status.applied.name} (${status.applied.retrieved})` : t("profiles.none")}
      </p>
      {status?.changed && <p className="review-note">{t("profiles.changed")}</p>}
      {status?.update !== null && status?.update !== undefined && (
        <p className="review-note">{t("profiles.update", { revision: status.update })}</p>
      )}
      {status?.missing && <p className="review-note">{t("profiles.missing")}</p>}
      {status && !status.applied.reviewed && <p className="muted">{t("profiles.notReviewedShort")}</p>}
      <button type="button" onClick={() => setOpen(true)}>
        {t("profiles.open")}
      </button>
      {open && <ProfileDialog onView={props.onView} onError={onError} onClose={() => setOpen(false)} />}
    </section>
  );
}

/** Another package for a placed part: only those with a pad for each pin.
 * `current` is the name of the footprint the part has now. */
function FootprintSwap(props: { reference: string; current: string; onSwap: (footprint: string) => void }) {
  const { t } = useTranslation();
  const [choices, setChoices] = useState<FootprintEntry[] | null>(null);
  useEffect(() => {
    let active = true;
    backend.pcb
      .footprintAlternatives(props.reference)
      .then((found) => active && setChoices(found))
      .catch(() => active && setChoices([]));
    return () => {
      active = false;
    };
  }, [props.reference, props.current]);
  if (!choices || choices.length < 2) return null;
  const mounts: FootprintEntry["mount"][] = ["smd", "tht", "mechanical"];
  return (
    <label className="field">
      <span>{t("pcb.properties.swap")}</span>
      <select
        value={choices.find((choice) => choice.name === props.current)?.id ?? ""}
        onChange={(event) => props.onSwap(event.target.value)}
      >
        {mounts.map((mount) => {
          const group = choices.filter((choice) => choice.mount === mount);
          return group.length ? (
            <optgroup key={mount} label={t(`library.mount.${mount}`)}>
              {group.map((choice) => (
                <option key={choice.id} value={choice.id}>
                  {choice.name}
                </option>
              ))}
            </optgroup>
          ) : null;
        })}
      </select>
    </label>
  );
}

/** A signed length in millimetres, with comma or dot; null if unusable. */
export function parseSignedMm(text: string): number | null {
  const value = Number(text.trim().replace(",", "."));
  if (text.trim() === "" || !Number.isFinite(value) || Math.abs(value) > 10_000) return null;
  return fromMm(value);
}

/** What the schematic properties panel sends, as a change made from the board. */
export function partEditOf(command: EditCommand): PartEdit | null {
  switch (command.type) {
    case "set_component":
      return { type: "component", reference: command.reference, value: command.value };
    case "set_footprint":
      return { type: "footprint", footprint: command.footprint };
    case "set_datasheet":
      return { type: "datasheet", datasheet: command.datasheet };
    case "move_text":
      return command.offset === null ? { type: "reset_text", field: command.field } : null;
    default:
      return null;
  }
}

/** X or Y of a part, typed in millimetres; moves the part when confirmed. */
function CoordinateField(props: { label: string; value: number; disabled: boolean; onMove: (delta: number) => void }) {
  const { i18n } = useTranslation();
  const shown = new Intl.NumberFormat(i18n.language, { maximumFractionDigits: 3, useGrouping: false }).format(toMm(props.value));
  const [text, setText] = useState(shown);
  useEffect(() => setText(shown), [shown]);
  const commit = () => {
    const parsed = parseSignedMm(text);
    if (parsed === null) setText(shown);
    else if (parsed !== props.value) props.onMove(parsed - props.value);
  };
  return (
    <label className="field">
      <span>{props.label}</span>
      <input
        value={text}
        inputMode="decimal"
        disabled={props.disabled}
        onChange={(event) => setText(event.target.value)}
        onBlur={commit}
        onKeyDown={(event) => {
          if (event.key === "Enter") commit();
        }}
      />
    </label>
  );
}

/** Reference, value, datasheet and the other data of a part, edited in the schematic behind it. */
function PartFromSchematic(props: { reference: string; revision: unknown; onEdit: (reference: string, edit: PartEdit) => void }) {
  const [part, setPart] = useState<PartView | null>(null);
  useEffect(() => {
    let current = true;
    backend.pcb
      .part(props.reference)
      .then((found) => {
        if (current) setPart(found);
      })
      .catch(() => {
        if (current) setPart(null);
      });
    return () => {
      current = false;
    };
  }, [props.reference, props.revision]);
  if (!part || part.component.reference !== props.reference) return null;
  return (
    <ComponentProperties
      key={part.component.id}
      component={part.component}
      symbol={part.symbol}
      sheet={part.sheet}
      onCommand={(command) => {
        const edit = partEditOf(command);
        if (edit) props.onEdit(props.reference, edit);
      }}
    />
  );
}

/**
 * Under "n Elemente ausgewählt": which kinds a selection box takes, with how
 * many of each are selected. Copper zones are off until ticked (14.12.2026).
 */
export function SelectionKinds(props: {
  board: BoardView;
  selection: ReadonlySet<number>;
  kinds: ReadonlySet<ElementKind>;
  onKinds: (kinds: ReadonlySet<ElementKind>) => void;
}) {
  const { t } = useTranslation();
  const counts = new Map<ElementKind, number>();
  for (const id of props.selection) {
    const kind = kindOf(props.board, id);
    if (kind) counts.set(kind, (counts.get(kind) ?? 0) + 1);
  }
  return (
    <fieldset className="selection-kinds" data-testid="selection-kinds">
      <legend>{t("pcb.selectKinds.legend")}</legend>
      {ELEMENT_KINDS.map((kind) => (
        <label key={kind}>
          <input
            type="checkbox"
            checked={props.kinds.has(kind)}
            onChange={(event) => {
              const next = new Set(props.kinds);
              if (event.target.checked) next.add(kind);
              else next.delete(kind);
              props.onKinds(next);
            }}
          />{" "}
          {t(`pcb.selectKinds.${kind}`, { count: counts.get(kind) ?? 0 })}
        </label>
      ))}
    </fieldset>
  );
}

function Properties(props: {
  board: BoardView;
  selection: ReadonlySet<number>;
  boxKinds: ReadonlySet<ElementKind>;
  boxed: boolean;
  onBoxKinds: (kinds: ReadonlySet<ElementKind>) => void;
  layerName: (layer: number) => string;
  onSwap: (reference: string, footprint: string) => void;
  onEditPart: (reference: string, edit: PartEdit) => void;
  onCommand: (command: PcbCommand) => void;
  /** Opens a footprint in the footprint editor as one's own copy the project then uses. */
  onEditOwn?: (footprint: string) => void;
}) {
  const { t, i18n } = useTranslation();
  const { board, selection } = props;
  const only = selection.size === 1 ? [...selection][0] : undefined;
  const format = new Intl.NumberFormat(i18n.language, { maximumFractionDigits: 3 });
  const mm = (nm: number) => t("pcb.mmValue", { value: format.format(nm / MM) });
  const footprint = board.footprints.find((item) => item.id === only);
  const track = board.tracks.find((item) => item.id === only);
  const via = board.vias.find((item) => item.id === only);
  const zone = board.zones.find((item) => item.id === only);
  const net = track?.net ?? via?.net ?? zone?.net;
  return (
    <>
      {selection.size === 0 && <p className="muted">{t("schematic.properties.none")}</p>}
      {selection.size > 1 && <p className="muted">{t("schematic.properties.many", { count: selection.size })}</p>}
      {(selection.size > 1 || props.boxed) && (
        <SelectionKinds board={board} selection={selection} kinds={props.boxKinds} onKinds={props.onBoxKinds} />
      )}
      {footprint && <PartFromSchematic reference={footprint.reference} revision={footprint} onEdit={props.onEditPart} />}
      {footprint && (
        <dl className="facts facts-narrow">
          <dt>{t("schematic.properties.footprint")}</dt>
          <dd>{footprint.footprint}</dd>
          <dt>{t("pcb.properties.rotation")}</dt>
          <dd>{footprint.rotation}°</dd>
          <dt>{t("pcb.properties.side")}</dt>
          <dd>{footprint.bottom ? t("pcb.layers.bottom") : t("pcb.layers.top")}</dd>
        </dl>
      )}
      {footprint && (
        <div className="part-place">
          <CoordinateField
            label={t("pcb.properties.x")}
            value={footprint.at.x}
            disabled={footprint.locked}
            onMove={(dx) => props.onCommand({ type: "move", ids: [footprint.id], delta: { x: dx, y: 0 } })}
          />
          <CoordinateField
            label={t("pcb.properties.y")}
            value={footprint.at.y}
            disabled={footprint.locked}
            onMove={(dy) => props.onCommand({ type: "move", ids: [footprint.id], delta: { x: 0, y: dy } })}
          />
          <div className="part-place-actions">
            <button type="button" disabled={footprint.locked} onClick={() => props.onCommand({ type: "rotate", ids: [footprint.id] })}>
              {t("pcb.rotate")}
            </button>
            <button type="button" disabled={footprint.locked || board.copper_layers < 2} onClick={() => props.onCommand({ type: "flip", ids: [footprint.id] })}>
              {t("pcb.flip")}
            </button>
          </div>
        </div>
      )}
      {footprint && (
        <label className="check-row" title={t("pcb.properties.lockedHint")}>
          <input
            type="checkbox"
            checked={footprint.locked}
            onChange={(event) => props.onCommand({ type: "set_locked", ids: [footprint.id], locked: event.target.checked })}
          />
          <span>{t("pcb.properties.locked")}</span>
        </label>
      )}
      {footprint?.reference_at && (
        <button type="button" onClick={() => props.onCommand({ type: "move_reference", id: footprint.id, offset: null })}>
          {t("pcb.properties.resetReference")}
        </button>
      )}
      {footprint && !footprint.locked && (
        <FootprintSwap
          reference={footprint.reference}
          current={footprint.footprint}
          onSwap={(id) => props.onSwap(footprint.reference, id)}
        />
      )}
      {footprint && props.onEditOwn && (
        <button type="button" data-testid="edit-own-footprint" onClick={() => props.onEditOwn?.(footprint.footprint_id)}>
          {t(footprint.footprint_id.startsWith("own:") ? "adopt.editFootprint" : "adopt.ownFootprint")}
        </button>
      )}
      {footprint && <p className="review-note">{t("pcb.properties.notReviewed")}</p>}
      {(track || via || zone) && (
        <dl className="facts facts-narrow">
          <dt>{t("schematic.properties.net")}</dt>
          <dd className="selectable">{net}</dd>
          {track && (
            <>
              <dt>{t("pcb.properties.layer")}</dt>
              <dd>{props.layerName(track.layer)}</dd>
              <dt>{t("pcb.properties.width")}</dt>
              <dd>{mm(track.width)}</dd>
              <dt>{t("pcb.properties.length")}</dt>
              <dd>{mm(Math.hypot(track.b.x - track.a.x, track.b.y - track.a.y))}</dd>
            </>
          )}
          {via && (
            <>
              <dt>{t("pcb.properties.drill")}</dt>
              <dd>{mm(via.drill)}</dd>
              <dt>{t("pcb.properties.diameter")}</dt>
              <dd>{mm(via.diameter)}</dd>
            </>
          )}
          {zone && (
            <>
              <dt>{t("pcb.properties.layer")}</dt>
              <dd>{props.layerName(zone.layer)}</dd>
            </>
          )}
          {net && board.net_lengths[net] !== undefined && (
            <>
              <dt>{t("pcb.properties.netLength")}</dt>
              <dd>{mm(board.net_lengths[net] as number)}</dd>
            </>
          )}
        </dl>
      )}
    </>
  );
}

function Rules(props: {
  board: BoardView;
  onCommand: (command: PcbCommand) => void;
  onView: (view: PcbView) => void;
  onError: (error: unknown) => void;
}) {
  const { t, i18n } = useTranslation();
  const { board } = props;
  const text = (nm: number | null | undefined) =>
    nm === null || nm === undefined
      ? ""
      : new Intl.NumberFormat(i18n.language, { maximumFractionDigits: 3, useGrouping: false }).format(toMm(nm));
  const load = () => Object.fromEntries(RULE_KEYS.map((key) => [key, text(board.rules[key])])) as Record<RuleKey, string>;
  const [values, setValues] = useState(load);
  useEffect(() => setValues(load()), [board.rules, i18n.language]);
  const empty = (key: RuleKey) => OPTIONAL.has(key) && values[key].trim() === "";
  const parsed = RULE_KEYS.map((key) => [key, empty(key) ? null : parseMm(values[key])] as const);
  const valid = parsed.every(([key, value]) => value !== null || empty(key));
  const submit = (event: FormEvent) => {
    event.preventDefault();
    if (!valid) return;
    const rules: DesignRules = { ...board.rules };
    for (const [key, value] of parsed) {
      if (key === "min_via_drill" || key === "min_via_annular_ring") rules[key] = value;
      else rules[key] = value ?? fromMm(0);
    }
    props.onCommand({ type: "set_rules", rules });
  };
  return (
    <>
      <ProfileLine board={board} onView={props.onView} onError={props.onError} />
      <label className="field">
        <span>{t("pcb.rules.layerCount")}</span>
        <select
          value={board.copper_layers}
          onChange={(event) => props.onCommand({ type: "set_layer_count", layers: Number(event.target.value) })}
        >
          {[1, 2, 4, 6, 8].map((count) => (
            <option key={count} value={count}>
              {count}
            </option>
          ))}
        </select>
      </label>
      <form onSubmit={submit}>
        {RULE_KEYS.map((key) => (
          <label className="field" key={key}>
            <span>{t(`pcb.rules.${key}`)}</span>
            <input
              inputMode="decimal"
              value={values[key]}
              aria-invalid={!empty(key) && parseMm(values[key]) === null}
              placeholder={OPTIONAL.has(key) ? t("pcb.rules.sameAsGeneral") : undefined}
              onChange={(event) => setValues({ ...values, [key]: event.target.value })}
            />
          </label>
        ))}
        <button type="submit" className="primary" disabled={!valid}>
          {t("pcb.rules.apply")}
        </button>
      </form>
      <p className="review-note">{t("pcb.rules.note")}</p>
    </>
  );
}

function DrcResults(props: {
  violations: DrcViolation[] | null;
  stale: boolean;
  onRun: () => void;
  onViolation: (violation: DrcViolation) => void;
}) {
  const { t } = useTranslation();
  const { violations } = props;
  if (!violations) {
    return (
      <>
        <p className="muted">{t("pcb.drc.notRun")}</p>
        <button type="button" onClick={props.onRun}>
          {t("pcb.runDrc")}
        </button>
      </>
    );
  }
  const errors = violations.filter((violation) => violation.severity === "error").length;
  const warnings = violations.length - errors;
  return (
    <>
      <p className="erc-summary" role="status" aria-label={t("pcb.drc.summaryLabel")}>
        {violations.length === 0 ? t("schematic.erc.clean") : t("schematic.erc.summary", { errors, warnings })}
      </p>
      {props.stale && <p className="review-note">{t("pcb.drc.stale")}</p>}
      <ul className="erc-list">
        {violations.map((violation, index) => (
          <li key={`${violation.code}-${violation.at.x}-${violation.at.y}-${index}`}>
            <button type="button" className={`erc-item erc-${violation.severity}`} onClick={() => props.onViolation(violation)}>
              <strong>{t(`schematic.erc.severity.${violation.severity}`)}</strong>
              <span>{t(`drc.${violation.code}`, violation.params)}</span>
            </button>
          </li>
        ))}
      </ul>
    </>
  );
}

export function PcbSidePanel(props: {
  tab: Tab;
  onTab: (tab: Tab) => void;
  board: BoardView;
  selection: ReadonlySet<number>;
  boxKinds: ReadonlySet<ElementKind>;
  boxed: boolean;
  onBoxKinds: (kinds: ReadonlySet<ElementKind>) => void;
  violations: DrcViolation[] | null;
  stale: boolean;
  layerName: (layer: number) => string;
  onRunDrc: () => void;
  onViolation: (violation: DrcViolation) => void;
  onCommand: (command: PcbCommand) => void;
  onSwap: (reference: string, footprint: string) => void;
  onEditPart: (reference: string, edit: PartEdit) => void;
  onEditOwn?: (footprint: string) => void;
  onView: (view: PcbView) => void;
  onError: (error: unknown) => void;
}) {
  const { t } = useTranslation();
  const tabs: Tab[] = ["properties", "drc", "rules"];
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
            {t(`pcb.tabs.${tab}`)}
          </button>
        ))}
      </div>
      <div className="side-content">
        {props.tab === "properties" && (
          <Properties
            board={props.board}
            selection={props.selection}
            boxKinds={props.boxKinds}
            boxed={props.boxed}
            onBoxKinds={props.onBoxKinds}
            layerName={props.layerName}
            onSwap={props.onSwap}
            onEditPart={props.onEditPart}
            onCommand={props.onCommand}
            onEditOwn={props.onEditOwn}
          />
        )}
        {props.tab === "drc" && (
          <DrcResults violations={props.violations} stale={props.stale} onRun={props.onRunDrc} onViolation={props.onViolation} />
        )}
        {props.tab === "rules" && (
          <Rules board={props.board} onCommand={props.onCommand} onView={props.onView} onError={props.onError} />
        )}
      </div>
    </aside>
  );
}
