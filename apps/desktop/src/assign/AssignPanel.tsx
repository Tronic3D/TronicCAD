import { type KeyboardEvent, useEffect, useMemo, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import { backend } from "../api/backend";
import { errorMessage } from "../components/format";
import { BodyPicture, FootprintPicture } from "../footprint/Pictures";
import type { EditedFootprint, FootprintScene } from "../footprint/types";
import { ScenePreview } from "../view3d/ScenePreview";
import { assignments, autoAssign, categoryOf, chosenFootprint, DEFAULT_FILTER, effectiveFootprint, FootprintFilter, isBuiltinFootprint, matchesPart, nextWithout, partKey, rangeKeys, sortFootprints, stepIndex } from "./logic";
import type { AssignFootprint, AssignLibrary, AssignPart } from "./types";

/** A footprint of the TronicCAD library by its name alone; others with their library. */
const shortId = (id: string) => (id.startsWith("lib:") ? id.slice(4) : id);

/** At most this many footprints are listed; the filters narrow it down. */
const SHOWN = 500;

/**
 * The shape of one footprint, loaded shortly after the id settles. Only a
 * shape loaded for the id asked for is returned, so a picture never shows a
 * footprint other than the one named next to it.
 */
function useFootprintShape(id: string | null): { shape: EditedFootprint | null; missing: boolean } {
  const [loaded, setLoaded] = useState<{ id: string; shape: EditedFootprint | null } | null>(null);
  useEffect(() => {
    if (!id) return;
    let active = true;
    const timer = window.setTimeout(() => {
      backend.footprintEditor
        .load(id)
        .then((shape) => active && setLoaded({ id, shape: shape ?? null }))
        .catch(() => active && setLoaded({ id, shape: null }));
    }, 150);
    return () => {
      active = false;
      window.clearTimeout(timer);
    };
  }, [id]);
  const done = id !== null && loaded?.id === id;
  // Loaded and nothing came: there is no picture for it, as opposed to "not yet".
  return { shape: done ? loaded.shape : null, missing: done && loaded.shape === null };
}

/**
 * The 3D picture of a footprint: its model, in its colours and to turn with
 * the mouse, or the body it was drawn with. Without either there is none.
 */
function ModelPicture(props: { shape: EditedFootprint; label: string }) {
  const { shape, label } = props;
  const [loaded, setLoaded] = useState<{ shape: EditedFootprint; scene: FootprintScene | null } | null>(null);
  useEffect(() => {
    if (!shape.model) return;
    let active = true;
    backend.footprintEditor
      .preview({ name: shape.name, pads: shape.pads, graphics: shape.graphics, openings: shape.openings, body: shape.body, outlineOnly: !shape.hasBody, keepBodyOf: shape.shapedBody ? shape.id : null, model: shape.model })
      .then((scene) => active && setLoaded({ shape, scene }))
      .catch(() => active && setLoaded({ shape, scene: null }));
    return () => {
      active = false;
    };
  }, [shape]);
  const body = shape.hasBody ? <BodyPicture pads={shape.pads} body={shape.body} label={label} width={200} height={130} /> : null;
  const scene = loaded?.shape === shape ? loaded.scene : null;
  if (!shape.model || !scene || scene.modelFailed) return body;
  return (
    <span data-testid="assign-model">
      <ScenePreview scene={scene.scene} board={scene.board} label={label} className="scene-preview assign-scene" fallback={body} />
    </span>
  );
}

/**
 * The footprint assignment: footprint libraries on the left,
 * the parts of the schematic in the middle, the fitting footprints on the
 * right and the chosen one below. Changes collect until "Übernehmen" writes
 * them into the schematic as one undo step.
 */
export function AssignPanel(props: {
  onApplied: () => void;
  onPending: (pending: boolean) => void;
  onError: (error: unknown) => void;
  /** Opens a footprint in the footprint editor as one's own copy the project then uses. */
  onEditOwn?: (footprint: string) => void;
}) {
  const { t, i18n } = useTranslation();
  const { onPending } = props;
  const [libraries, setLibraries] = useState<AssignLibrary[]>([]);
  const [footprints, setFootprints] = useState<AssignFootprint[]>([]);
  const [parts, setParts] = useState<AssignPart[]>([]);
  const [library, setLibrary] = useState<string | null>(null);
  // The row the keyboard is on. With several parts ticked it may stand on one
  // that is not among them; `lead` below is the part the right side is for.
  const [cursor, setCursor] = useState(0);
  const [pending, setPending] = useState<Map<string, string | null>>(new Map());
  const [filter, setFilter] = useState<FootprintFilter>(DEFAULT_FILTER);
  // The footprint clicked on the right, for the part it was clicked for.
  const [pick, setPick] = useState<{ part: number; id: string } | null>(null);
  // Parts ticked in the list, to assign or remove a footprint for all at once.
  const [ticked, setTicked] = useState<Set<string>>(new Set());
  // Where a range chosen with Shift starts, and what was ticked before it.
  const anchor = useRef<{ index: number; base: Set<string> }>({ index: 0, base: new Set() });
  const partsRef = useRef<HTMLTableElement>(null);
  const listRef = useRef<HTMLUListElement>(null);
  const [loading, setLoading] = useState(true);
  const [problem, setProblem] = useState<string | null>(null);
  const [notice, setNotice] = useState<string | null>(null);
  // Footprints of the libraries like a footprint the project holds itself.
  const [similar, setSimilar] = useState<{ source: string; list: AssignFootprint[] } | null>(null);

  useEffect(() => {
    let active = true;
    Promise.all([backend.assign.libraries(), backend.assign.footprints(null), backend.assign.parts()])
      .then(([foundLibraries, foundFootprints, foundParts]) => {
        if (!active) return;
        setLibraries(foundLibraries);
        setFootprints(foundFootprints);
        setParts(foundParts);
        const first = foundParts.findIndex((part) => !part.footprint && !part.symbolFootprint);
        const start = first >= 0 ? first : 0;
        setCursor(start);
        anchor.current = { index: start, base: new Set() };
      })
      .catch((error) => active && setProblem(errorMessage(t, error)))
      .finally(() => active && setLoading(false));
    return () => {
      active = false;
    };
  }, [t]);

  // The TronicCAD library is read in the background after the start; once it
  // (or a library source) is ready, its footprints are offered here too.
  useEffect(() => {
    let active = true;
    const stop = backend.sources.onChanged(() => {
      Promise.all([backend.assign.libraries(), backend.assign.footprints(null)])
        .then(([foundLibraries, foundFootprints]) => {
          if (!active) return;
          setLibraries(foundLibraries);
          setFootprints(foundFootprints);
        })
        .catch(() => undefined);
    });
    return () => {
      active = false;
      void stop.then((unlisten) => unlisten());
    };
  }, []);

  const changes = useMemo(() => assignments(parts, pending), [parts, pending]);
  useEffect(() => onPending(changes.length > 0), [changes.length, onPending]);
  // Gone, the panel holds nothing back.
  useEffect(() => () => onPending(false), [onPending]);

  const cursorPart = parts[cursor] ?? null;
  const current = ticked.size === 0 || (cursorPart && ticked.has(partKey(cursorPart))) ? cursor : parts.findIndex((item) => ticked.has(partKey(item)));
  const part = parts[current] ?? null;
  // What assigning and removing work on: the ticked parts, else the chosen one.
  const targets = ticked.size > 0 ? parts.filter((item) => ticked.has(partKey(item))) : part ? [part] : [];
  const targetPins = [...new Set(targets.map((item) => item.pins))].sort((a, b) => a - b);
  const category = part ? categoryOf(part.reference) : null;
  const categoryName = category ? t(`library.designators.${category.designator}`, { defaultValue: category.designator }) : "";
  // A search for "Kondensator" finds capacitors in German and English, whatever the interface shows.
  const categoryNames = useMemo(
    () => (category ? [...new Set([i18n.language, "de-DE", "en-US"].map((lng) => t(`library.designators.${category.designator}`, { lng, defaultValue: "" })))].filter(Boolean) : []),
    [category, i18n.language, t],
  );
  const symbolFiltersApply = Boolean(part && filter.symbolFilters && part.filters.length > 0);
  const fitting = useMemo(() => sortFootprints(footprints.filter((footprint) => matchesPart(footprint, part, filter, library, categoryNames))), [footprints, part, filter, library, categoryNames]);

  // A new part shows its own footprint until one on the right is clicked; a
  // pick made for another part counts for nothing, from the first frame on.
  const chosen = pick?.part === current ? pick.id : null;
  const setChosen = (id: string) => setPick({ part: current, id });
  // The footprint the part already has (its own or its symbol's), and the one
  // clicked on the right to compare with it. The details below follow the
  // clicked one if there is one.
  const assigned = part ? effectiveFootprint(part, pending) : null;
  const candidate = chosen !== null && chosen !== assigned;
  const { shape: assignedShape, missing: assignedMissing } = useFootprintShape(assigned);
  // The clicked footprint shows on the right even when it is the assigned one,
  // so a click never seems to lead to nothing.
  const { shape: candidateShape, missing: candidateMissing } = useFootprintShape(chosen);
  const previewId = chosen ?? assigned;
  const preview = chosen ? candidateShape : assignedShape;

  /** Moves to a part and starts a new selection there; `keep` stays ticked. */
  const goTo = (index: number, keep: Set<string> = new Set()) => {
    setCursor(index);
    setTicked(keep);
    anchor.current = { index, base: keep };
  };
  /** Ticks everything from where the selection started up to this part. */
  const extendTo = (index: number) => {
    const { index: from, base } = anchor.current;
    setCursor(index);
    setTicked(new Set([...base, ...rangeKeys(parts, from, index)]));
  };
  const toggle = (index: number, from: Set<string> = ticked) => {
    const item = parts[index];
    if (!item) return;
    const next = new Set(from);
    if (!next.delete(partKey(item))) next.add(partKey(item));
    goTo(index, next);
  };

  const assign = (id: string) => {
    if (targets.length === 0) return;
    const next = new Map(pending);
    for (const item of targets) next.set(partKey(item), id);
    setPending(next);
    setNotice(null);
    goTo(nextWithout(parts, next, current) ?? current);
  };
  // Parts the clicked footprint would change.
  const assignable = chosen ? targets.filter((item) => effectiveFootprint(item, pending) !== chosen).length : 0;

  // The parts whose own assignments can go.
  const removable = targets.filter((item) => chosenFootprint(item, pending));
  const removeAssignments = () => {
    const next = new Map(pending);
    for (const item of removable) next.set(partKey(item), null);
    setPending(next);
    goTo(current);
    setNotice(null);
  };
  const allTicked = parts.length > 0 && ticked.size === parts.length;
  const tickAll = (on: boolean) => goTo(cursor, on ? new Set(parts.map(partKey)) : new Set());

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
  // A footprint only this project holds, such as one of an imported design:
  // offer similar ones of the libraries, or to keep it in the own library.
  const projectFootprint = assigned && !isBuiltinFootprint(assigned) && !footprints.some((footprint) => footprint.id === assigned) ? assigned : null;
  const showingSimilar = similar !== null && similar.source === projectFootprint;
  const listed = showingSimilar ? similar.list : fitting;
  const findSimilar = async (id: string) => {
    setProblem(null);
    try {
      setSimilar({ source: id, list: await backend.assign.similar(id) });
    } catch (error) {
      setProblem(errorMessage(t, error));
    }
  };
  const adopt = async (id: string) => {
    setProblem(null);
    try {
      const adopted = await backend.assign.adopt(id);
      const [foundLibraries, foundFootprints] = await Promise.all([backend.assign.libraries(), backend.assign.footprints(null)]);
      setLibraries(foundLibraries);
      setFootprints(foundFootprints);
      // Every part with the project's footprint gets the adopted one.
      const next = new Map(pending);
      let count = 0;
      for (const item of parts) {
        if (effectiveFootprint(item, pending) === id) {
          next.set(partKey(item), adopted);
          count += 1;
        }
      }
      setPending(next);
      setNotice(t("assign.adopted", { name: shortId(id), count }));
    } catch (error) {
      setProblem(errorMessage(t, error));
    }
  };
  const offered = listed.slice(0, SHOWN);
  const chosenIndex = offered.findIndex((footprint) => footprint.id === chosen);
  /** Goes to the list on the right, onto its first footprint if none is chosen. */
  const enterList = () => {
    if (chosenIndex < 0 && offered[0]) setChosen(offered[0].id);
    listRef.current?.focus();
  };

  // Keys that are used here must not reach the shortcuts of the window too.
  const used = (event: KeyboardEvent) => {
    event.preventDefault();
    event.stopPropagation();
  };
  const onPartsKey = (event: KeyboardEvent) => {
    // The box in the heading keeps its own keys.
    if (event.target !== event.currentTarget || event.altKey || parts.length === 0) return;
    const command = event.ctrlKey || event.metaKey;
    const step = command ? null : stepIndex(event.key, cursor, parts.length);
    if (step !== null) {
      used(event);
      // Without Shift the ticks stay, so parts apart from each other can be
      // ticked with Space on the way.
      if (event.shiftKey) extendTo(step);
      else goTo(step, ticked);
    } else if (event.key === " ") {
      used(event);
      toggle(cursor);
    } else if (command && event.key.toLowerCase() === "a") {
      used(event);
      tickAll(true);
    } else if (command) {
      return;
    } else if (event.key === "Escape" && ticked.size > 0) {
      used(event);
      goTo(cursor);
    } else if (event.key === "Delete" || event.key === "Backspace") {
      used(event);
      if (removable.length > 0) removeAssignments();
    } else if (event.key === "Enter" || event.key === "ArrowRight") {
      used(event);
      enterList();
    }
  };
  const onListKey = (event: KeyboardEvent) => {
    if (event.altKey || event.ctrlKey || event.metaKey) return;
    const step = stepIndex(event.key, chosenIndex, offered.length);
    if (step !== null) {
      used(event);
      const footprint = offered[step];
      if (footprint) setChosen(footprint.id);
    } else if (event.key === "Enter") {
      used(event);
      if (chosen && chosenIndex >= 0) assign(chosen);
    } else if (event.key === "ArrowLeft" || event.key === "Escape") {
      used(event);
      partsRef.current?.focus();
    }
  };

  // What the keyboard is on stays in sight.
  useEffect(() => {
    partsRef.current?.querySelector("tr.cursor")?.scrollIntoView?.({ block: "nearest" });
  }, [cursor, parts]);
  useEffect(() => {
    if (chosen) listRef.current?.querySelector("li.active")?.scrollIntoView?.({ block: "nearest" });
  }, [chosen]);

  const shownFootprint = footprints.find((footprint) => footprint.id === previewId) ?? (previewId ? { id: previewId, name: previewId, library: "", pads: preview?.pads.length ?? 0, mount: null, group: null } : undefined);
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
          <button type="button" disabled={removable.length === 0} onClick={removeAssignments}>
            {ticked.size > 0 ? t("assign.removeTicked", { count: removable.length }) : t("assign.remove")}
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
          <p className="muted hint">{t("assign.partsKeys")}</p>
          <table
            ref={partsRef}
            className="assign-table"
            data-testid="assign-parts"
            role="grid"
            aria-label={t("assign.parts")}
            aria-multiselectable="true"
            aria-activedescendant={cursorPart ? `assign-part-${partKey(cursorPart)}` : undefined}
            tabIndex={0}
            onKeyDown={onPartsKey}
          >
            <thead>
              <tr>
                <th className="assign-tick">
                  <input type="checkbox" aria-label={t("assign.tickAll")} title={t("assign.tickAll")} checked={allTicked} onChange={(event) => tickAll(event.target.checked)} />
                </th>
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
                    id={`assign-part-${partKey(item)}`}
                    className={[index === current ? "active" : "", index === cursor ? "cursor" : "", ticked.has(partKey(item)) ? "ticked" : "", !own && !item.symbolFootprint ? "missing" : "", changed ? "changed" : ""].join(" ").trim() || undefined}
                    aria-selected={ticked.size > 0 ? ticked.has(partKey(item)) : index === current}
                    // Shift+click chooses parts here, not text.
                    onMouseDown={(event) => event.shiftKey && event.preventDefault()}
                    onClick={(event) => {
                      partsRef.current?.focus({ preventScroll: true });
                      if (event.shiftKey) extendTo(index);
                      // The highlighted part belongs to the selection from the start.
                      else if (event.ctrlKey || event.metaKey) toggle(index, ticked.size === 0 && part && index !== current ? new Set([partKey(part)]) : ticked);
                      else goTo(index);
                    }}
                  >
                    <td className="assign-tick" onClick={(event) => event.stopPropagation()}>
                      <input
                        type="checkbox"
                        tabIndex={-1}
                        aria-label={t("assign.tick", { reference: item.reference })}
                        checked={ticked.has(partKey(item))}
                        onChange={(event) => {
                          if ((event.nativeEvent as MouseEvent).shiftKey) extendTo(index);
                          else toggle(index);
                          partsRef.current?.focus({ preventScroll: true });
                        }}
                      />
                    </td>
                    <td>{item.reference}</td>
                    <td>{item.value}</td>
                    <td>{item.symbolName}</td>
                    <td className="assign-footprint-cell" title={own ?? item.symbolFootprint ?? undefined}>
                      {own ? shortId(own) : item.symbolFootprint ? <span className="muted">{t("assign.fromSymbol", { id: shortId(item.symbolFootprint) })}</span> : <span className="field-error">{t("assign.none")}</span>}
                    </td>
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
            {category && (
              <label className="check-row inline-check" title={symbolFiltersApply ? t("assign.filter.categoryAfterSymbol") : undefined}>
                <input type="checkbox" checked={filter.category} disabled={symbolFiltersApply} onChange={(event) => setFilter({ ...filter, category: event.target.checked })} />
                <span>{t("assign.filter.category", { designator: category.designator, name: categoryName })}</span>
              </label>
            )}
            <label className="check-row inline-check">
              <input type="checkbox" checked={filter.pinCount} onChange={(event) => setFilter({ ...filter, pinCount: event.target.checked })} />
              <span>{t("assign.filter.pins", { count: part?.pins ?? 0 })}</span>
            </label>
            <label className="inline-check">
              <span>{t("assign.filter.mount")}</span>
              <select value={filter.mount} onChange={(event) => setFilter({ ...filter, mount: event.target.value as FootprintFilter["mount"] })}>
                <option value="">{t("assign.filter.mountAll")}</option>
                <option value="smd">{t("assign.filter.mountSmd")}</option>
                <option value="tht">{t("assign.filter.mountTht")}</option>
              </select>
            </label>
            <label className="check-row inline-check">
              <input type="checkbox" checked={filter.library} disabled={library === null} onChange={(event) => setFilter({ ...filter, library: event.target.checked })} />
              <span>{t("assign.filter.library")}</span>
            </label>
            <input type="search" placeholder={t("assign.filter.text")} aria-label={t("assign.filter.text")} value={filter.text} onChange={(event) => setFilter({ ...filter, text: event.target.value })}
              onKeyDown={(event) => {
                if (event.key !== "ArrowDown") return;
                used(event);
                enterList();
              }}
            />
          </div>
          {part && part.filters.length > 0 && <p className="muted hint">{t("assign.symbolFilters", { filters: part.filters.join("  ") })}</p>}
          {props.onEditOwn && assigned && (
            <div className="sim-actions">
              <button
                type="button"
                data-testid="edit-own-footprint"
                disabled={changes.length > 0}
                title={changes.length > 0 ? t("adopt.applyFirst") : undefined}
                onClick={() => props.onEditOwn?.(assigned)}
              >
                {t(assigned.startsWith("own:") ? "adopt.editFootprint" : "adopt.ownFootprint")}
              </button>
            </div>
          )}
          {projectFootprint && (
            <div className="assign-project" data-testid="assign-project">
              <p className="hint">{t("assign.project.text", { name: projectFootprint })}</p>
              <div className="sim-actions">
                {showingSimilar ? (
                  <button type="button" onClick={() => setSimilar(null)}>
                    {t("assign.project.all")}
                  </button>
                ) : (
                  <button type="button" onClick={() => void findSimilar(projectFootprint)}>
                    {t("assign.project.similar")}
                  </button>
                )}
                <button type="button" onClick={() => void adopt(projectFootprint)}>
                  {t("assign.project.adopt")}
                </button>
              </div>
              {showingSimilar && <p className="muted hint">{t("assign.project.found", { count: similar.list.length })}</p>}
            </div>
          )}
          {targetPins.length > 1 && (
            <p className="hint" data-testid="assign-mixed-pins">
              {t("assign.mixedPins", { pins: targetPins.join(", "), reference: part?.reference })}
            </p>
          )}
          <p className="muted hint">{t("assign.listKeys")}</p>
          <ul
            ref={listRef}
            className="editor-items assign-list"
            data-testid="assign-footprints"
            role="listbox"
            aria-label={t("assign.footprints")}
            aria-activedescendant={chosenIndex >= 0 ? `assign-footprint-${chosenIndex}` : undefined}
            tabIndex={0}
            onKeyDown={onListKey}
          >
            {offered.map((footprint, index) => (
              <li
                key={footprint.id}
                id={`assign-footprint-${index}`}
                role="option"
                aria-selected={chosen === footprint.id}
                className={chosen === footprint.id ? "active" : undefined}
                title={t("assign.doubleClick")}
                onClick={() => setChosen(footprint.id)}
                onDoubleClick={() => assign(footprint.id)}
              >
                <div className="editor-item">
                  <strong title={footprint.name}>{footprint.name}</strong>
                  <span className="muted">
                    {libraryOf(footprint.library)} · {t("assign.pads", { count: footprint.pads })}
                  </span>
                </div>
              </li>
            ))}
          </ul>
          {listed.length > SHOWN && <p className="muted hint">{t("assign.more", { shown: SHOWN, count: listed.length })}</p>}
          {listed.length === 0 && !loading && <p className="muted">{t("assign.noneFitting")}</p>}
        </section>
      </div>

      <footer className="assign-preview" aria-label={t("assign.preview")}>
        {part ? (
          <>
            <section className="assign-compare" data-testid="assign-assigned" aria-label={t("assign.assignedTitle")}>
              <h4>{t("assign.assignedTitle")}</h4>
              <span className="muted selectable assign-compare-id">{assigned ?? t("assign.noneAssigned")}</span>
              <div className="assign-compare-pictures">
                {assignedShape ? (
                  <>
                    <FootprintPicture pads={assignedShape.pads} graphics={assignedShape.graphics} label={t("designer.previewFootprint")} width={200} height={130} />
                    <ModelPicture shape={assignedShape} label={t("designer.preview3d")} />
                  </>
                ) : (
                  <span className="assign-compare-empty muted">{assignedMissing && t("assign.noPicture")}</span>
                )}
              </div>
            </section>
            <section className="assign-compare" data-testid="assign-candidate" aria-label={t("assign.candidateTitle")}>
              <h4>{t("assign.candidateTitle")}</h4>
              <span className="muted selectable assign-compare-id">{chosen ? (candidate ? chosen : t("assign.sameAsAssigned", { id: chosen })) : t("assign.pickToCompare")}</span>
              <div className="assign-compare-pictures">
                {chosen && candidateShape ? (
                  <>
                    <FootprintPicture pads={candidateShape.pads} graphics={candidateShape.graphics} label={t("designer.previewFootprint")} width={200} height={130} />
                    <ModelPicture shape={candidateShape} label={t("designer.preview3d")} />
                  </>
                ) : (
                  <span className="assign-compare-empty muted">{candidateMissing && t("assign.noPicture")}</span>
                )}
              </div>
            </section>
            {preview && shownFootprint ? (
              <div className="assign-compare-details">
                <dl className="editor-paths" data-testid="assign-details">
                  <dt>{t("assign.footprint")}</dt>
                  <dd className="selectable">{shownFootprint.id}</dd>
                  <dt>{t("assign.library")}</dt>
                  <dd>{shownFootprint.library ? libraryOf(shownFootprint.library) : t("assign.inProject")}</dd>
                  <dt>{t("assign.padCount")}</dt>
                  <dd>{shownFootprint.pads}</dd>
                  <dt>{t("footprintEditor.mountLabel")}</dt>
                  <dd>{t(`footprintEditor.mount.${preview.mount}`)}</dd>
                  <dt>{t("footprintEditor.group")}</dt>
                  <dd>{t(`footprintEditor.groups.${preview.group}`)}</dd>
                </dl>
                {assignable > 0 ? (
                  <button type="button" className="primary" onClick={() => assign(shownFootprint.id)}>
                    {targets.length > 1 ? t("assign.assignTicked", { count: targets.length }) : t("assign.assign", { reference: targets[0]?.reference })}
                  </button>
                ) : (
                  <p className="muted" data-testid="assign-current">
                    {t("assign.current", { reference: part.reference })}
                  </p>
                )}
              </div>
            ) : (
              !previewId && <p className="muted">{t("assign.choose")}</p>
            )}
          </>
        ) : (
          <p className="muted">{t("assign.choose")}</p>
        )}
      </footer>
    </div>
  );
}
