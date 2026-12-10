// Choosing a part's footprint: search across the built-in footprints and those
// of the library sources, filter by mounting and pad count, preview on hover.
import { Fragment, KeyboardEvent, useEffect, useMemo, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import { backend, FootprintEntry, FootprintHit, SourceFootprint } from "../api/backend";

export type Mount = FootprintEntry["mount"];

/** One entry of the list, whatever it comes from. */
export interface Choice {
  id: string;
  name: string;
  /** Library of a source footprint; null for the built-in ones. */
  library: string | null;
  mount: Mount | null;
  /** Numbered pads, null if not known. */
  pads: number | null;
  /** Fits the pin numbers of the symbol exactly, null if not known. */
  fits: boolean | null;
  group: "fitting" | "builtin" | "source";
}

export interface Filter {
  query: string;
  mount: Mount | "all";
  onlyFitting: boolean;
}

/** Every word of the query in library or name, ignoring case. */
function matches(choice: Choice, words: string[]): boolean {
  const text = `${choice.library ?? ""}:${choice.name}`.toLowerCase();
  return words.every((word) => text.includes(word));
}

/**
 * The entries to show: those the library names as fitting first, then the
 * built-in ones, then what the search found in the sources, each once.
 */
export function choices(
  filter: Filter,
  pins: number,
  fitting: SourceFootprint[],
  builtin: FootprintEntry[],
  found: FootprintHit[],
): Choice[] {
  const words = filter.query.toLowerCase().split(/\s+/).filter(Boolean);
  const all: Choice[] = [
    ...fitting.map((f): Choice => ({ id: f.id, name: f.name, library: f.library, mount: f.mount, pads: null, fits: f.fits, group: "fitting" })),
    ...builtin.map((f): Choice => ({ id: f.id, name: f.name, library: null, mount: f.mount, pads: f.pads, fits: f.pads === pins, group: "builtin" })),
    ...found.map((f): Choice => ({ id: f.id, name: f.name, library: f.library, mount: f.mount, pads: f.pads, fits: f.pads === pins, group: "source" })),
  ];
  const seen = new Set<string>();
  return all.filter((choice) => {
    if (seen.has(choice.id)) return false;
    seen.add(choice.id);
    if (!matches(choice, words)) return false;
    // A footprint of unknown mounting stays in, as it may be either.
    if (filter.mount !== "all" && choice.mount !== null && choice.mount !== filter.mount) return false;
    if (filter.onlyFitting && choice.fits === false) return false;
    return true;
  });
}

/** The pin numbers of a symbol, each once. */
export function pinCount(pins: { number: string }[]): number {
  return new Set(pins.map((pin) => pin.number).filter(Boolean)).size;
}

export function FootprintChooser(props: {
  current: string | null;
  pins: number;
  builtin: FootprintEntry[];
  fitting: SourceFootprint[];
  onChoose: (id: string | null) => void;
  /** The footprint the pointer or the keyboard is on, for its picture. */
  onPreview: (id: string | null) => void;
}) {
  const { t } = useTranslation();
  const [open, setOpen] = useState(false);
  const [filter, setFilter] = useState<Filter>({ query: "", mount: "all", onlyFitting: false });
  const [found, setFound] = useState<FootprintHit[]>([]);
  const [active, setActive] = useState(0);
  const search = useRef<HTMLInputElement>(null);
  const list = useRef<HTMLUListElement>(null);

  // The sources are searched once the query is long enough to be useful.
  const query = filter.query.trim();
  useEffect(() => {
    if (!open || query.length < 2) {
      setFound([]);
      return;
    }
    let current = true;
    const timer = window.setTimeout(() => {
      backend.sources
        .searchFootprints(query)
        .then((hits) => {
          if (current) setFound(hits);
        })
        .catch(() => {
          if (current) setFound([]);
        });
    }, 200);
    return () => {
      current = false;
      window.clearTimeout(timer);
    };
  }, [open, query]);

  const shown = useMemo(
    () => choices(filter, props.pins, props.fitting, props.builtin, found),
    [filter, props.pins, props.fitting, props.builtin, found],
  );
  useEffect(() => setActive(0), [filter]);
  useEffect(() => {
    if (open) search.current?.focus();
  }, [open]);
  // The picture follows the entry the keyboard is on.
  const activeId = open ? (shown[active]?.id ?? null) : null;
  const { onPreview } = props;
  useEffect(() => onPreview(activeId), [activeId, onPreview]);
  useEffect(() => {
    list.current?.querySelector<HTMLElement>(`[data-index="${active}"]`)?.scrollIntoView?.({ block: "nearest" });
  }, [active]);

  const choose = (id: string | null) => {
    props.onChoose(id);
    setOpen(false);
  };
  const close = () => {
    setOpen(false);
    props.onPreview(null);
  };
  const onKeyDown = (event: KeyboardEvent) => {
    if (event.key === "ArrowDown") {
      event.preventDefault();
      setActive((index) => Math.min(index + 1, shown.length - 1));
    } else if (event.key === "ArrowUp") {
      event.preventDefault();
      setActive((index) => Math.max(index - 1, 0));
    } else if (event.key === "Enter") {
      event.preventDefault();
      if (shown[active]) choose(shown[active].id);
    } else if (event.key === "Escape") {
      event.preventDefault();
      event.stopPropagation();
      close();
    }
  };

  const label = props.current ? props.current.replace(/^kicad:/, "") : t("schematic.properties.notAssigned");
  const group = (choice: Choice) =>
    choice.group === "fitting"
      ? t("schematic.properties.fittingFootprints")
      : choice.group === "builtin"
        ? t("footprintChooser.builtin")
        : t("footprintChooser.sources");

  return (
    <div className="field footprint-chooser">
      <span>{t("schematic.properties.footprint")}</span>
      <button
        type="button"
        className="footprint-current"
        aria-expanded={open}
        aria-label={t("footprintChooser.change", { name: label })}
        data-testid="footprint-current"
        onClick={() => (open ? close() : setOpen(true))}
      >
        <span className="footprint-current-name">{label}</span>
        <span aria-hidden="true">{open ? "▴" : "▾"}</span>
      </button>
      {open && (
        <div className="footprint-panel" onKeyDown={onKeyDown}>
          <input
            ref={search}
            type="search"
            aria-label={t("footprintChooser.search")}
            placeholder={t("footprintChooser.placeholder")}
            value={filter.query}
            onChange={(event) => setFilter({ ...filter, query: event.target.value })}
          />
          <div className="footprint-filters" role="group" aria-label={t("footprintChooser.filters")}>
            {(["all", "smd", "tht"] as const).map((mount) => (
              <button
                key={mount}
                type="button"
                className={filter.mount === mount ? "chip active" : "chip"}
                aria-pressed={filter.mount === mount}
                onClick={() => setFilter({ ...filter, mount })}
              >
                {mount === "all" ? t("footprintChooser.all") : t(`library.mount.${mount}`)}
              </button>
            ))}
            <label className="check-row">
              <input
                type="checkbox"
                checked={filter.onlyFitting}
                onChange={(event) => setFilter({ ...filter, onlyFitting: event.target.checked })}
              />
              <span>{t("footprintChooser.onlyFitting", { count: props.pins })}</span>
            </label>
          </div>
          <ul className="footprint-list" role="listbox" ref={list} aria-label={t("schematic.properties.footprint")}>
            <li
              role="option"
              aria-selected={props.current === null}
              className="footprint-none"
              onClick={() => choose(null)}
            >
              {t("schematic.properties.notAssigned")}
            </li>
            {shown.map((choice, index) => (
              <Fragment key={choice.id}>
                {(index === 0 || shown[index - 1]?.group !== choice.group) && (
                  <li role="presentation" className="footprint-group">
                    {group(choice)}
                  </li>
                )}
              <li
                role="option"
                data-index={index}
                data-id={choice.id}
                aria-selected={choice.id === props.current}
                className={index === active ? "active" : undefined}
                onMouseEnter={() => setActive(index)}
                onClick={() => choose(choice.id)}
              >
                <span className="footprint-name">{choice.name}</span>
                <span className="footprint-meta muted">
                  {[
                    choice.library,
                    choice.pads !== null ? t("footprintChooser.pads", { count: choice.pads }) : null,
                    choice.fits === false ? t("footprintChooser.padsDiffer") : null,
                  ]
                    .filter(Boolean)
                    .join(" · ")}
                </span>
              </li>
              </Fragment>
            ))}
          </ul>
          <p className="muted footprint-hint" role="status">
            {query.length < 2 ? t("footprintChooser.searchHint") : t("footprintChooser.count", { count: shown.length })}
          </p>
        </div>
      )}
    </div>
  );
}
