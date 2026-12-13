import { ReactNode, useEffect, useMemo, useState } from "react";
import { SymbolPreview } from "../components/Preview";
import { backend, SourceHit, SourceLibrary } from "../api/backend";
import { TFunction } from "i18next";
import { useTranslation } from "react-i18next";
import {
  FAVORITES_KEY,
  readCollapsed,
  readOpen,
  readParts,
  RECENT_KEY,
  RememberedPart,
  rememberRecent,
  toggleFavorite,
  writeCollapsed,
  writeOpen,
} from "./libraryMemory";
import { SymbolDef } from "./types";
import { designatorGroups, designatorKey, POWER_PREFIX, termNamesGroup } from "./designators";

// Same order as CATEGORIES in crates/tronic-library/src/builtin.rs.
export const CATEGORY_ORDER = [
  "resistors",
  "capacitors",
  "inductors",
  "diodes",
  "leds",
  "transistors",
  "mosfets",
  "thyristors",
  "optoelectronics",
  "opamps",
  "comparators",
  "drivers",
  "microcontrollers",
  "processors",
  "regulators",
  "logic",
  "flipflops",
  "sensors",
  "crystals",
  "filters",
  "sources",
  "lamps",
  "antennas",
  "protection",
  "relays",
  "switches",
  "connectors",
  "fuses",
  "acoustics",
  "motors",
  "displays",
  "devboards",
  "supply",
  "simulation",
  "custom",
  "fromSources",
];

/** "power symbol" as the translation key "powerSymbol". */
export const reasonKey = (reason: string) => reason.replace(/ (\w)/g, (_, letter: string) => letter.toUpperCase());

/** Generic parts have translated names, real part types keep theirs. */
export function partName(t: TFunction, symbol: Pick<SymbolDef, "id" | "name">): string {
  return t(`library.parts.${symbol.id.replace(":", "_")}`, { defaultValue: symbol.name });
}

export function LibraryPanel(props: {
  symbols: SymbolDef[];
  activeSymbol: string | null;
  onPick: (symbol: string) => void;
  onNewPart: () => void;
  onImport: () => void;
  onExport: () => void;
}) {
  const { t, i18n } = useTranslation();
  const [search, setSearch] = useState("");
  const searching = search.trim().length > 0;
  // Collapsed groups, favourites and recently used parts are remembered.
  const [collapsed, setCollapsed] = useState<Set<string>>(readCollapsed);
  const [favorites, setFavorites] = useState<RememberedPart[]>(() => readParts(FAVORITES_KEY));
  const [recent, setRecent] = useState<RememberedPart[]>(() => readParts(RECENT_KEY));
  const toggleGroup = (group: string) =>
    setCollapsed((current) => {
      const next = new Set(current);
      if (next.has(group)) next.delete(group);
      else next.add(group);
      writeCollapsed(next);
      return next;
    });
  // Designator groups start closed and are opened one by one.
  const [opened, setOpened] = useState<Set<string>>(readOpen);
  const toggleOpen = (group: string) =>
    setOpened((current) => {
      const next = new Set(current);
      if (next.has(group)) next.delete(group);
      else next.add(group);
      writeOpen(next);
      return next;
    });
  const pick = (part: RememberedPart) => {
    setRecent((current) => rememberRecent(current, part));
    props.onPick(part.id);
  };
  // The part under the pointer or the keyboard focus; else the chosen one.
  const [pointed, setPointed] = useState<{ id: string; name: string } | null>(null);
  const [sourceSymbols, setSourceSymbols] = useState<Record<string, SymbolDef | null>>({});
  const { designators, own } = useMemo(() => {
    const term = search.trim().toLowerCase();
    // A letter or a group name, in German or English, opens the whole group.
    const languages = [i18n.getFixedT("de-DE"), i18n.getFixedT("en-US"), t];
    const groupNames = (prefix: string) => languages.map((lt) => lt(`library.designators.${designatorKey(prefix)}`));
    const partNames = (symbol: SymbolDef) => languages.map((lt) => partName(lt, symbol).toLowerCase());
    // A term that is exactly a group's letter, such as "R" or "D", shows that
    // group alone rather than every part with the letter in its name.
    const prefixOf = (symbol: SymbolDef) => symbol.reference_prefix.trim() || "?";
    const isLetter = term !== "" && props.symbols.some((symbol) => prefixOf(symbol).toLowerCase() === term);
    const matching = props.symbols.filter(
      (symbol) =>
        !term ||
        (isLetter && prefixOf(symbol).toLowerCase() === term) ||
        (!isLetter &&
          (partNames(symbol).some((name) => name.includes(term)) ||
            symbol.name.toLowerCase().includes(term) ||
            symbol.id.toLowerCase().includes(term) ||
            termNamesGroup(term, prefixOf(symbol), groupNames(prefixOf(symbol))))),
    );
    // Parts taken from a library source, such as KiCad's, and the user's own
    // parts keep together; everything else is TronicCAD's library.
    const fromSources = matching.filter((symbol) => symbol.category.startsWith("kicad:"));
    const custom = matching.filter((symbol) => !symbol.category.startsWith("kicad:") && (symbol.category === "custom" || !CATEGORY_ORDER.includes(symbol.category)));
    const builtin = matching.filter((symbol) => !fromSources.includes(symbol) && !custom.includes(symbol));
    return {
      designators: designatorGroups(builtin, (symbol) => partName(t, symbol)),
      own: [
        { category: "custom", symbols: custom },
        { category: "fromSources", symbols: fromSources },
      ].filter((entry) => entry.symbols.length > 0),
    };
  }, [props.symbols, search, t, i18n]);

  // What the library sources hold, so that the panel can point to them: their
  // parts are far too many to list and are reached through the search.
  const [sources, setSources] = useState<{ count: number; names: string }>({ count: 0, names: "" });
  useEffect(() => {
    let active = true;
    const load = () =>
      backend.sources
        .list()
        .then((list) => {
          const ready = list.filter((source) => source.enabled && source.status === "ready");
          if (active) {
            setSources({
              count: ready.reduce((sum, source) => sum + source.usable, 0),
              names: ready.map((source) => source.name).join(", "),
            });
          }
        })
        .catch(() => undefined);
    void load();
    let stop: (() => void) | undefined;
    void backend.sources.onChanged(() => void load()).then((unlisten) => {
      if (active) stop = unlisten;
      else unlisten();
    });
    return () => {
      active = false;
      stop?.();
    };
  }, []);

  // The library sources are searched as you type, from two letters on. Null
  // while no answer has come for the current term.
  const [hits, setHits] = useState<SourceHit[] | null>([]);
  useEffect(() => {
    const term = search.trim();
    if (term.length < 2) {
      setHits([]);
      return;
    }
    setHits(null);
    let active = true;
    const timer = window.setTimeout(() => {
      backend.sources
        .search(term)
        .then((found) => active && setHits(found))
        .catch(() => active && setHits([]));
    }, 200);
    return () => {
      active = false;
      window.clearTimeout(timer);
    };
  }, [search]);

  // In the favourites and the recent ones, a part says where it is listed.
  const partButton = (part: RememberedPart, label: string = part.name, listedIn?: "favorites" | "recent") => {
    const favorite = favorites.some((entry) => entry.id === part.id);
    return (
      <span className="part-row">
        <button
          type="button"
          className={part.id === props.activeSymbol ? "part part-active" : "part"}
          aria-label={listedIn ? t(listedIn === "favorites" ? "library.listedInFavorites" : "library.listedInRecent", { name: label }) : undefined}
          onClick={() => pick(part)}
          onMouseEnter={() => setPointed(part)}
          onFocus={() => setPointed(part)}
        >
          {label}
        </button>
        <button
          type="button"
          className={favorite ? "favorite-toggle favorite" : "favorite-toggle"}
          aria-pressed={favorite}
          aria-label={t(favorite ? "library.unfavorite" : "library.favorite", { name: part.name })}
          title={t(favorite ? "library.unfavorite" : "library.favorite", { name: part.name })}
          onClick={() => setFavorites((current) => toggleFavorite(current, part))}
        >
          {favorite ? "★" : "☆"}
        </button>
      </span>
    );
  };
  const sourceButton = (hit: SourceHit) => (
    <button
      type="button"
      className={hit.id === props.activeSymbol ? "part part-active source-hit" : "part source-hit"}
      disabled={hit.skipped !== null}
      title={hit.skipped ? t(`sources.skipped.${reasonKey(hit.skipped)}`, { defaultValue: hit.skipped }) : hit.description}
      onClick={() => pick({ id: hit.id, name: hit.name })}
      onMouseEnter={() => setPointed({ id: hit.id, name: hit.name })}
      onFocus={() => setPointed({ id: hit.id, name: hit.name })}
    >
      {hit.name}
      <small>
        {hit.library} · {hit.source}
        {hit.skipped ? ` · ${t(`sources.skipped.${reasonKey(hit.skipped)}`, { defaultValue: hit.skipped })}` : ""}
      </small>
    </button>
  );
  // A group whose title opens and closes it; while searching, all are open.
  // Designator groups start closed, the others open.
  const group = (id: string, title: string, content: () => ReactNode, extraClass = "", startsClosed = false) => {
    const open = searching || (startsClosed ? opened.has(id) : !collapsed.has(id));
    const toggle = () => (startsClosed ? toggleOpen(id) : toggleGroup(id));
    return (
      <section key={id} className={`library-group ${extraClass}`.trim()} aria-label={title}>
        <h3 className="library-group-title">
          <button type="button" className="group-toggle" aria-expanded={open} onClick={toggle} disabled={searching}>
            {title}
          </button>
        </h3>
        {open && content()}
      </section>
    );
  };
  // A remembered part of this library under its current, translated name.
  const labelOf = (part: RememberedPart) => {
    const symbol = props.symbols.find((entry) => entry.id === part.id);
    return symbol ? partName(t, symbol) : part.name;
  };
  const remembered = (list: RememberedPart[], listedIn: "favorites" | "recent") => (
    <ul>
      {list.map((part) => (
        <li key={part.id}>{partButton(part, labelOf(part), listedIn)}</li>
      ))}
    </ul>
  );

  return (
    <aside className="library" aria-label={t("schematic.library")}>
      <h2>{t("schematic.library")}</h2>
      <input
        className="library-search"
        type="search"
        aria-label={t("schematic.searchParts")}
        placeholder={t("schematic.searchParts")}
        value={search}
        onChange={(event) => setSearch(event.target.value)}
      />
      <div className="library-list">
        {sources.count > 0 && search.trim().length < 2 && (
          <p className="library-sources-hint" role="note">
            {t("library.sourcesHint", { count: new Intl.NumberFormat(i18n.language).format(sources.count), names: sources.names })}
          </p>
        )}
        {!searching && favorites.length > 0 && group("favorites", t("library.favorites"), () => remembered(favorites, "favorites"), "library-remembered")}
        {!searching && recent.length > 0 && group("recent", t("library.recent"), () => remembered(recent, "recent"), "library-remembered")}
        {!searching && designators.length > 0 && (
          <p className="library-origin" title={t("library.builtinHint")}>
            {t("library.builtin")}
          </p>
        )}
        {designators.map(({ prefix, symbols }) => {
          const name = t(`library.designators.${designatorKey(prefix)}`);
          return group(
            `designator:${prefix}`,
            prefix === POWER_PREFIX ? name : `${prefix} – ${name}`,
            () => (
              <ul>
                {symbols.map((symbol) => (
                  <li key={symbol.id}>{partButton({ id: symbol.id, name: partName(t, symbol) })}</li>
                ))}
              </ul>
            ),
            "library-designator",
            true,
          );
        })}
        {own.length > 0 &&
          group("own", t("library.groups.own"), () =>
            own.map(({ category, symbols }) => (
              <section key={category}>
                <h4>{t(`library.categories.${category}`)}</h4>
                <ul>
                  {symbols.map((symbol) => (
                    <li key={symbol.id}>{partButton({ id: symbol.id, name: partName(t, symbol) })}</li>
                  ))}
                </ul>
              </section>
            )),
          )}
        {!searching && sources.count > 0 && group("browse", t("library.browse"), () => <SourceTree sourceButton={sourceButton} />)}
        {hits !== null && hits.length > 0 && (
          <section className="library-group" aria-label={t("library.groups.sources")}>
            <h3 className="library-group-title">{t("library.groups.sources")}</h3>
            <ul className="source-hits">
              {hits.map((hit) => (
                <li key={`${hit.source}-${hit.id}`}>{sourceButton(hit)}</li>
              ))}
            </ul>
          </section>
        )}
        {sources.count > 0 && hits !== null && hits.length === 0 && search.trim().length >= 2 && (
          <p className="muted">{t("library.sourcesNone")}</p>
        )}
        {designators.length === 0 && own.length === 0 && hits !== null && hits.length === 0 && (
          <p className="muted">{t("schematic.noParts")}</p>
        )}
      </div>
      <PartPreview
        pointed={pointed}
        active={props.activeSymbol}
        symbols={props.symbols}
        sourceSymbols={sourceSymbols}
        onSourceSymbol={(id, symbol) => setSourceSymbols((known) => ({ ...known, [id]: symbol }))}
      />
      <div className="library-actions">
        <button type="button" onClick={props.onNewPart}>
          {t("schematic.customPart.title")}
        </button>
        <button type="button" onClick={props.onImport}>
          {t("schematic.importLibrary")}
        </button>
        <button type="button" onClick={props.onExport}>
          {t("schematic.exportLibrary")}
        </button>
      </div>
    </aside>
  );
}

/**
 * The symbol libraries of the sources as a tree: the libraries are loaded when
 * it opens, the parts of a library when that one opens.
 */
function SourceTree(props: { sourceButton: (hit: SourceHit) => ReactNode }) {
  const { t } = useTranslation();
  const [libraries, setLibraries] = useState<SourceLibrary[] | null>(null);
  const [parts, setParts] = useState<Record<string, SourceHit[] | null>>({});
  const [failed, setFailed] = useState(false);
  useEffect(() => {
    let active = true;
    backend.sources
      .libraries()
      .then((found) => active && setLibraries(found))
      .catch(() => active && setFailed(true));
    return () => {
      active = false;
    };
  }, []);
  const toggle = (library: string) => {
    if (library in parts) {
      setParts(({ [library]: _closed, ...rest }) => rest);
      return;
    }
    setParts((current) => ({ ...current, [library]: null }));
    backend.sources
      .browse(library)
      .then((found) => setParts((current) => (library in current ? { ...current, [library]: found } : current)))
      .catch(() => setParts((current) => (library in current ? { ...current, [library]: [] } : current)));
  };
  if (failed) return <p className="muted">{t("library.browseFailed")}</p>;
  if (libraries === null) return <p className="muted">{t("library.browseLoading")}</p>;
  return (
    <ul className="source-tree">
      {libraries.map(({ source, library, usable }) => {
        const open = library in parts;
        const list = parts[library];
        return (
          <li key={`${source}-${library}`}>
            <button type="button" className="tree-toggle" aria-expanded={open} onClick={() => toggle(library)}>
              {library} <small className="muted">{usable}</small>
            </button>
            {open && list === null && <p className="muted">{t("library.browseLoading")}</p>}
            {open && list && (
              <ul className="source-hits">
                {list.map((hit) => (
                  <li key={hit.id}>{props.sourceButton(hit)}</li>
                ))}
              </ul>
            )}
          </li>
        );
      })}
    </ul>
  );
}

/** The symbol of the part under the pointer, of the chosen one when none is. */
function PartPreview(props: {
  pointed: { id: string; name: string } | null;
  active: string | null;
  symbols: SymbolDef[];
  sourceSymbols: Record<string, SymbolDef | null>;
  onSourceSymbol: (id: string, symbol: SymbolDef | null) => void;
}) {
  const { t } = useTranslation();
  const id = props.pointed?.id ?? props.active;
  const builtin = props.symbols.find((symbol) => symbol.id === id);
  const fromSource = id?.startsWith("kicad:") ? props.sourceSymbols[id] : undefined;
  const { onSourceSymbol } = props;
  useEffect(() => {
    if (!id?.startsWith("kicad:") || fromSource !== undefined) return;
    let current = true;
    backend.sources
      .symbol(id)
      .then((symbol) => {
        if (current) onSourceSymbol(id, symbol);
      })
      .catch(() => {
        if (current) onSourceSymbol(id, null);
      });
    return () => {
      current = false;
    };
  }, [id, fromSource, onSourceSymbol]);
  const symbol = builtin ?? fromSource ?? null;
  const name = props.pointed?.name ?? (builtin ? partName(t, builtin) : (symbol?.name ?? ""));
  return (
    <section className="library-preview" aria-label={t("library.preview")}>
      {symbol ? (
        <>
          <SymbolPreview symbol={symbol} label={t("library.previewOf", { name })} width={180} height={110} />
          <p className="library-preview-name">{name}</p>
        </>
      ) : (
        <p className="muted">{t("library.previewHint")}</p>
      )}
    </section>
  );
}
