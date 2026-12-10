import { useEffect, useMemo, useState } from "react";
import { useTranslation } from "react-i18next";
import { backend } from "../api/backend";
import { errorMessage } from "../components/format";
import { BodyPicture, FootprintPicture } from "../footprint/Pictures";
import type { EditedFootprint } from "../footprint/types";
import { assignments, autoAssign, chosenFootprint, DEFAULT_FILTER, FootprintFilter, matchesPart, nextWithout, partKey } from "./logic";
import type { AssignFootprint, AssignLibrary, AssignPart } from "./types";

/** At most this many footprints are listed; the filters narrow it down. */
const SHOWN = 500;

/**
 * The footprint assignment, like KiCad's: footprint libraries on the left,
 * the parts of the schematic in the middle, the fitting footprints on the
 * right and the chosen one below. Changes collect until "Übernehmen" writes
 * them into the schematic as one undo step.
 */
export function AssignPanel(props: { onApplied: () => void; onPending: (pending: boolean) => void; onError: (error: unknown) => void }) {
  const { t } = useTranslation();
  const { onPending } = props;
  const [libraries, setLibraries] = useState<AssignLibrary[]>([]);
  const [footprints, setFootprints] = useState<AssignFootprint[]>([]);
  const [parts, setParts] = useState<AssignPart[]>([]);
  const [library, setLibrary] = useState<string | null>(null);
  const [current, setCurrent] = useState(0);
  const [pending, setPending] = useState<Map<string, string | null>>(new Map());
  const [filter, setFilter] = useState<FootprintFilter>(DEFAULT_FILTER);
  const [chosen, setChosen] = useState<string | null>(null);
  const [preview, setPreview] = useState<EditedFootprint | null>(null);
  const [loading, setLoading] = useState(true);
  const [problem, setProblem] = useState<string | null>(null);
  const [notice, setNotice] = useState<string | null>(null);

  useEffect(() => {
    let active = true;
    Promise.all([backend.assign.libraries(), backend.assign.footprints(null), backend.assign.parts()])
      .then(([foundLibraries, foundFootprints, foundParts]) => {
        if (!active) return;
        setLibraries(foundLibraries);
        setFootprints(foundFootprints);
        setParts(foundParts);
        const first = foundParts.findIndex((part) => !part.footprint && !part.symbolFootprint);
        setCurrent(first >= 0 ? first : 0);
      })
      .catch((error) => active && setProblem(errorMessage(t, error)))
      .finally(() => active && setLoading(false));
    return () => {
      active = false;
    };
  }, [t]);

  const changes = useMemo(() => assignments(parts, pending), [parts, pending]);
  useEffect(() => onPending(changes.length > 0), [changes.length, onPending]);
  // Gone, the panel holds nothing back.
  useEffect(() => () => onPending(false), [onPending]);

  const part = parts[current] ?? null;
  const fitting = useMemo(() => footprints.filter((footprint) => matchesPart(footprint, part, filter, library)), [footprints, part, filter, library]);

  // The chosen footprint as pictures.
  useEffect(() => {
    if (!chosen) {
      setPreview(null);
      return;
    }
    let active = true;
    const timer = window.setTimeout(() => {
      backend.footprintEditor
        .load(chosen)
        .then((found) => active && setPreview(found))
        .catch(() => active && setPreview(null));
    }, 150);
    return () => {
      active = false;
      window.clearTimeout(timer);
    };
  }, [chosen]);

  const assign = (id: string | null) => {
    if (!part) return;
    const next = new Map(pending);
    next.set(partKey(part), id);
    setPending(next);
    setNotice(null);
    if (id) {
      const following = nextWithout(parts, next, current);
      if (following !== null) setCurrent(following);
    }
  };

  const apply = async () => {
    setProblem(null);
    try {
      const after = await backend.assign.apply(changes);
      setParts(after);
      setPending(new Map());
      setNotice(t("assign.applied", { count: changes.length }));
      props.onApplied();
    } catch (error) {
      setProblem(errorMessage(t, error));
      props.onError(error);
    }
  };

  const libraryName = (entry: AssignLibrary) => (entry.kind === "builtin" ? t("assign.builtin") : entry.kind === "own" ? entry.name || t("libraries.own.label") : entry.name);
  const libraryOf = (key: string) => {
    const entry = libraries.find((item) => item.key === key);
    return entry ? libraryName(entry) : key;
  };
  const shownFootprint = footprints.find((footprint) => footprint.id === chosen);
  const without = parts.filter((item) => !chosenFootprint(item, pending) && !item.symbolFootprint).length;

  return (
    <div className="assign-layout" data-testid="assign-panel">
      <header className="assign-header">
        <h2>{t("assign.title")}</h2>
        <span className="muted">{t("assign.summary", { parts: parts.length, without, changes: changes.length })}</span>
        <div className="sim-actions">
          <button type="button" disabled={parts.length === 0} onClick={() => setPending(autoAssign(parts, pending, footprints))}>
            {t("assign.auto")}
          </button>
          <button type="button" disabled={!part || !chosenFootprint(part, pending)} onClick={() => assign(null)}>
            {t("assign.remove")}
          </button>
          <button type="button" disabled={changes.length === 0} onClick={() => setPending(new Map())}>
            {t("assign.discard")}
          </button>
          <button type="button" className="primary" disabled={changes.length === 0} onClick={() => void apply()}>
            {t("assign.apply", { count: changes.length })}
          </button>
        </div>
      </header>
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
      <div className="assign-columns">
        <section className="assign-libraries" aria-label={t("assign.libraries")}>
          <h3>{t("assign.libraries")}</h3>
          <ul className="editor-items" data-testid="assign-libraries">
            <li className={library === null ? "active" : undefined}>
              <button type="button" className="editor-item" onClick={() => setLibrary(null)}>
                <strong>{t("assign.allLibraries")}</strong>
                <span className="muted">{footprints.length}</span>
              </button>
            </li>
            {libraries.map((entry) => (
              <li key={entry.key} className={library === entry.key ? "active" : undefined}>
                <button
                  type="button"
                  className="editor-item"
                  onClick={() => {
                    setLibrary(entry.key);
                    setFilter({ ...filter, library: true });
                  }}
                >
                  <strong>{libraryName(entry)}</strong>
                  <span className="muted">{entry.count}</span>
                </button>
              </li>
            ))}
          </ul>
        </section>

        <section className="assign-parts" aria-label={t("assign.parts")}>
          <h3>{t("assign.parts")}</h3>
          {loading && <p className="muted">{t("assign.loading")}</p>}
          {!loading && parts.length === 0 && <p className="muted">{t("assign.noParts")}</p>}
          <table className="assign-table" data-testid="assign-parts">
            <thead>
              <tr>
                <th>{t("assign.reference")}</th>
                <th>{t("assign.value")}</th>
                <th>{t("assign.symbol")}</th>
                <th>{t("assign.footprint")}</th>
              </tr>
            </thead>
            <tbody>
              {parts.map((item, index) => {
                const own = chosenFootprint(item, pending);
                const changed = pending.has(partKey(item)) && own !== item.footprint;
                return (
                  <tr
                    key={partKey(item)}
                    className={[index === current ? "active" : "", !own && !item.symbolFootprint ? "missing" : "", changed ? "changed" : ""].join(" ").trim() || undefined}
                    aria-selected={index === current}
                    onClick={() => setCurrent(index)}
                  >
                    <td>{item.reference}</td>
                    <td>{item.value}</td>
                    <td>{item.symbolName}</td>
                    <td>{own ?? (item.symbolFootprint ? <span className="muted">{t("assign.fromSymbol", { id: item.symbolFootprint })}</span> : <span className="field-error">{t("assign.none")}</span>)}</td>
                  </tr>
                );
              })}
            </tbody>
          </table>
        </section>

        <section className="assign-footprints" aria-label={t("assign.footprints")}>
          <h3>{t("assign.footprints")}</h3>
          <div className="assign-filters">
            <label className="check-row inline-check">
              <input type="checkbox" checked={filter.symbolFilters} onChange={(event) => setFilter({ ...filter, symbolFilters: event.target.checked })} />
              <span>{t("assign.filter.symbol")}</span>
            </label>
            <label className="check-row inline-check">
              <input type="checkbox" checked={filter.pinCount} onChange={(event) => setFilter({ ...filter, pinCount: event.target.checked })} />
              <span>{t("assign.filter.pins", { count: part?.pins ?? 0 })}</span>
            </label>
            <label className="check-row inline-check">
              <input type="checkbox" checked={filter.library} disabled={library === null} onChange={(event) => setFilter({ ...filter, library: event.target.checked })} />
              <span>{t("assign.filter.library")}</span>
            </label>
            <input type="search" placeholder={t("assign.filter.text")} aria-label={t("assign.filter.text")} value={filter.text} onChange={(event) => setFilter({ ...filter, text: event.target.value })} />
          </div>
          {part && part.filters.length > 0 && <p className="muted hint">{t("assign.symbolFilters", { filters: part.filters.join("  ") })}</p>}
          <ul className="editor-items assign-list" data-testid="assign-footprints">
            {fitting.slice(0, SHOWN).map((footprint) => (
              <li key={footprint.id} className={chosen === footprint.id ? "active" : undefined}>
                <button
                  type="button"
                  className="editor-item"
                  title={t("assign.doubleClick")}
                  onClick={() => setChosen(footprint.id)}
                  onDoubleClick={() => assign(footprint.id)}
                >
                  <strong>{footprint.name}</strong>
                  <span className="muted">
                    {libraryOf(footprint.library)} · {t("assign.pads", { count: footprint.pads })}
                  </span>
                </button>
              </li>
            ))}
          </ul>
          {fitting.length > SHOWN && <p className="muted hint">{t("assign.more", { shown: SHOWN, count: fitting.length })}</p>}
          {fitting.length === 0 && !loading && <p className="muted">{t("assign.noneFitting")}</p>}
        </section>
      </div>

      <footer className="assign-preview" aria-label={t("assign.preview")}>
        {preview && shownFootprint ? (
          <>
            <FootprintPicture pads={preview.pads} graphics={preview.graphics} label={t("designer.previewFootprint")} width={260} height={160} />
            <BodyPicture pads={preview.pads} body={preview.body} label={t("designer.preview3d")} width={260} height={160} />
            <dl className="editor-paths" data-testid="assign-details">
              <dt>{t("assign.footprint")}</dt>
              <dd className="selectable">{shownFootprint.id}</dd>
              <dt>{t("assign.library")}</dt>
              <dd>{libraryOf(shownFootprint.library)}</dd>
              <dt>{t("assign.padCount")}</dt>
              <dd>{shownFootprint.pads}</dd>
              <dt>{t("footprintEditor.mountLabel")}</dt>
              <dd>{t(`footprintEditor.mount.${preview.mount}`)}</dd>
              <dt>{t("footprintEditor.group")}</dt>
              <dd>{t(`footprintEditor.groups.${preview.group}`)}</dd>
            </dl>
            <button type="button" className="primary" disabled={!part} onClick={() => assign(shownFootprint.id)}>
              {t("assign.assign", { reference: part?.reference ?? "" })}
            </button>
          </>
        ) : (
          <p className="muted">{t("assign.choose")}</p>
        )}
      </footer>
    </div>
  );
}
