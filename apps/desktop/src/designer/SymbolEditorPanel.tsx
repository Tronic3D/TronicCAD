import { useCallback, useEffect, useMemo, useState } from "react";
import { useTranslation } from "react-i18next";
import { icons } from "../components/icons";
import { backend, DatasheetReply, FootprintEntry, TightPads, WritableLibraries, WritableLibrary } from "../api/backend";
import { adoptNotice } from "./adopt";
import { Modal } from "../components/dialogs";
import { errorMessage, hasCode } from "../components/format";
import { useLibraryState } from "../components/useLibraryState";
import { SymbolPreview } from "../components/Preview";
import { BodyPicture, FootprintPicture } from "../footprint/Pictures";
import type { BodySpec, EditedFootprint, FootprintListEntry } from "../footprint/types";
import { PinKind, SymbolDef, SymbolUnit } from "../schematic/types";
import { ChosenFolder, LibrarySetupDialog } from "../settings/LibrarySetupDialog";
import { DatasheetAssistant } from "./DatasheetAssistant";
import type { SymbolListEntry } from "./editorTypes";
import { ImportReview, padsOf, previewOf } from "./ImportReview";
import { isWebLink, PadDef, readMm } from "./model";
import { pinoutSymbol } from "./pinouts";
import { bodyFor, Candidate, reviewCandidates, stillToCheck, withoutEntries } from "./review";
import { boxSymbol, DrawnSymbol, symbolProblem } from "./symbol";
import { UnitBar } from "./UnitBar";
import { addUnit, copyUnit, drawingOf, FIRST_SHEET, removeUnit, Sheet, unitsProblem, withDrawing } from "./units";
import { SymbolEditor } from "./SymbolEditor";

const NM = 1_000_000;
/** The entry of the library list that makes a new library. */
const NEW_LIBRARY = "+new";
const REVIEW_KEY = "troniccad.designer.review";
const DARK: [number, number, number] = [32, 32, 36];

/** The check list of the last datasheet, if one is still open. */
function readReview(): Candidate[] | null {
  try {
    return stillToCheck(JSON.parse(localStorage.getItem(REVIEW_KEY) ?? "null"));
  } catch {
    return null;
  }
}

function writeReview(list: Candidate[] | null) {
  try {
    if (list && list.length > 0) localStorage.setItem(REVIEW_KEY, JSON.stringify(list));
    else localStorage.removeItem(REVIEW_KEY);
  } catch {
    // Without storage the list lasts as long as the editor is open.
  }
}

/** A footprint that came with a datasheet import, saved together with the symbol. */
export interface PendingFootprint {
  /** Its name, and so its file name in the library. */
  name: string;
  pads: PadDef[];
  /** The printed outline; the 3D body too if `hasBody`. */
  body: BodySpec;
  /** Whether the sizes come from the datasheet, not from the pads. */
  hasBody: boolean;
  package?: { dimensions: Record<string, unknown>; density: import("../api/backend").Density };
  /** A 3D model file. */
  model: { path: string; scale: string; zOffset: string } | null;
}

/** The fields of the symbol besides its drawing. */
interface Fields {
  name: string;
  prefix: string;
  value: string;
  description: string;
  keywords: string;
  filters: string;
  datasheet: string;
  footprint: string;
}

const EMPTY_FIELDS: Fields = { name: "", prefix: "U", value: "", description: "", keywords: "", filters: "", datasheet: "", footprint: "" };

/** A file name as the library makes it from a name. */
const fileStem = (name: string) =>
  name
    .trim()
    .replace(/[<>:"/\\|?*\u0000-\u001f]/g, "_")
    .replace(/[. ]+$/, "");

const joinPath = (folder: string, ...parts: string[]) => {
  const separator = folder.includes("\\") ? "\\" : "/";
  return [folder.replace(/[\\/]+$/, ""), ...parts].join(separator);
};

/** The symbol as the previews draw it. */
const asSymbol = (fields: Fields, drawn: DrawnSymbol): SymbolDef =>
  ({ id: "preview", name: fields.name, category: "custom", kind: "part", reference_prefix: fields.prefix, default_value: fields.value, description: "", graphics: drawn.graphics, pins: drawn.pins }) as unknown as SymbolDef;

/**
 * Copies a symbol of the TronicCAD or a KiCad library as the start of a new
 * one. The original stays unchanged; the copy is saved into one of the user's
 * libraries.
 */
function CopyOf(props: { onCopy: (id: string, label: string) => void }) {
  const { t } = useTranslation();
  const [text, setText] = useState("");
  // Parts of the TronicCAD library and the sources, found as you type.
  const [found, setFound] = useState<{ id: string; label: string }[]>([]);
  const { revision, reading } = useLibraryState();
  useEffect(() => {
    const term = text.trim();
    if (term.length < 2) {
      setFound([]);
      return;
    }
    let active = true;
    const timer = window.setTimeout(() => {
      backend.sources
        .search(term)
        .then((hits) => {
          if (!active) return;
          setFound(hits.filter((hit) => hit.skipped === null).map((hit) => ({ id: hit.id, label: `${hit.name} (${hit.library})` })));
        })
        .catch(() => active && setFound([]));
    }, 200);
    return () => {
      active = false;
      window.clearTimeout(timer);
    };
  }, [text, revision]);
  const chosen = found.find((entry) => entry.label === text.trim());
  return (
    <details className="builtin-copy">
      <summary>{t("designer.copy.title")}</summary>
      <p className="muted hint">{t("designer.copy.hint")}</p>
      {reading && (
        <p className="muted" role="status">
          {t("libraries.base.indexing")}
        </p>
      )}
      <label className="field">
        <span>{t("designer.copy.part")}</span>
        <input list="designer-builtin-parts" value={text} onChange={(event) => setText(event.target.value)} />
        <datalist id="designer-builtin-parts">
          {found.map((entry) => (
            <option key={entry.id} value={entry.label} />
          ))}
        </datalist>
      </label>
      <button type="button" disabled={!chosen} onClick={() => chosen && props.onCopy(chosen.id, chosen.label)}>
        {t("designer.copy.load")}
      </button>
    </details>
  );
}

/**
 * The symbol editor: the user's symbols on the left, the
 * drawing in the middle, properties and the previews of symbol, footprint
 * and 3D model on the right. Footprints are made in the footprint editor;
 * one from a datasheet import is saved together with the symbol.
 */
export function SymbolEditorPanel(props: {
  onSaved: () => void;
  onOpenFootprintEditor?: (id: string | null) => void;
  /** A symbol to open at the start: one's own as it is, another as a copy. */
  start?: string | null;
  /** The symbol the open project uses, opened as a copy: after saving, the project moves onto the copy. */
  adopt?: string | null;
  /** Called when parts of the open project moved onto the saved copy. */
  onAdopted?: () => void;
}) {
  const { t } = useTranslation();
  const [symbols, setSymbols] = useState<SymbolListEntry[]>([]);
  const [search, setSearch] = useState("");
  const [loaded, setLoaded] = useState<{ id: string; library: string } | null>(null);
  const [fields, setFields] = useState<Fields>(EMPTY_FIELDS);
  const [drawn, setDrawn] = useState<DrawnSymbol>({ graphics: [], pins: [] });
  // The units A, B …; empty for a symbol in one piece, which `drawn` holds.
  const [units, setUnits] = useState<SymbolUnit[]>([]);
  const [sheet, setSheet] = useState<Sheet>(FIRST_SHEET);
  const [dirty, setDirty] = useState(false);
  const [pending, setPending] = useState<PendingFootprint | null>(null);
  const [shown, setShown] = useState<EditedFootprint | null>(null);
  const [footprints, setFootprints] = useState<FootprintEntry[]>([]);
  const [ownFootprints, setOwnFootprints] = useState<FootprintListEntry[]>([]);
  const [review, setReview] = useState<Candidate[] | null>(readReview);
  const [savingVariants, setSavingVariants] = useState(false);
  const [proposal, setProposal] = useState<DatasheetReply | null>(null);
  const [checked, setChecked] = useState(false);
  const [aiConfigured, setAiConfigured] = useState(false);
  const [libraries, setLibraries] = useState<WritableLibraries | null>(null);
  const [target, setTarget] = useState("own");
  const [setupFolder, setSetupFolder] = useState<ChosenFolder | null>(null);
  const [confirm, setConfirm] = useState<{ kind: "symbol" | "footprint" } | null>(null);
  const [leave, setLeave] = useState<(() => void) | null>(null);
  const [tight, setTight] = useState<TightPads[]>([]);
  const [problem, setProblem] = useState<string | null>(null);
  const [notice, setNotice] = useState<string | null>(null);

  const changeReview = (next: Candidate[] | null | ((list: Candidate[] | null) => Candidate[] | null)) =>
    setReview((current) => {
      const value = typeof next === "function" ? next(current) : next;
      writeReview(value);
      return value;
    });

  const set = (patch: Partial<Fields>) => {
    setFields((current) => ({ ...current, ...patch }));
    setDirty(true);
  };
  const draw = (next: DrawnSymbol) => {
    if (units.length > 0) setUnits(withDrawing(units, sheet, next));
    else setDrawn(next);
    setDirty(true);
  };
  /** Another symbol on the canvas, in one piece or in units. */
  const startDrawing = (next: DrawnSymbol, parts: SymbolUnit[] = []) => {
    setDrawn(next);
    setUnits(parts);
    setSheet(FIRST_SHEET);
  };
  const changeUnits = (next: SymbolUnit[], shownUnit: number, alternate = false) => {
    setUnits(next);
    setSheet({ unit: Math.max(0, Math.min(shownUnit, next.length - 1)), alternate });
    setDirty(true);
    setProblem(null);
  };
  const onCanvas = drawingOf(drawn, units, sheet);
  const otherPins = units.flatMap((unit, index) => (index === sheet.unit ? [] : unit.pins));

  const takeLibraries = (found: WritableLibraries) => {
    setLibraries(found);
    setTarget(found.last);
  };

  useEffect(() => {
    backend.symbolEditor.list().then(setSymbols).catch((error) => setProblem(errorMessage(t, error)));
    backend.footprintEditor.list().then(setOwnFootprints).catch(() => setOwnFootprints([]));
    backend.schematic.footprints().then(setFootprints).catch(() => setFootprints([]));
    backend.libraries
      .writable()
      .then(takeLibraries)
      .catch((error) => setProblem(errorMessage(t, error)));
    backend.ai
      .settings()
      .then((settings) => setAiConfigured(settings.config != null))
      .catch(() => setAiConfigured(false));
  }, [t]);

  // The chosen footprint as pictures, with where its files are.
  const footprintId = fields.footprint.trim();
  useEffect(() => {
    if (pending || !footprintId) {
      setShown(null);
      return;
    }
    let current = true;
    const timer = window.setTimeout(() => {
      backend.footprintEditor
        .load(footprintId)
        .then((found) => current && setShown(found))
        .catch(() => current && setShown(null));
    }, 200);
    return () => {
      current = false;
      window.clearTimeout(timer);
    };
  }, [footprintId, pending]);

  /** Runs `then` now, or after asking when there are unsaved changes. */
  const guarded = (then: () => void) => {
    if (dirty) setLeave(() => then);
    else then();
  };

  const startNew = () => {
    setLoaded(null);
    setFields(EMPTY_FIELDS);
    startDrawing({ graphics: [], pins: [] });
    setPending(null);
    setProposal(null);
    setDirty(false);
    setProblem(null);
    setNotice(null);
  };

  const take = (symbol: SymbolDef, library: string | null, copyName: string | null) => {
    setLoaded(library ? { id: symbol.id, library } : null);
    setFields({
      name: copyName ?? symbol.name,
      prefix: symbol.reference_prefix || "U",
      value: symbol.default_value === symbol.name ? "" : symbol.default_value,
      description: symbol.description,
      keywords: symbol.part.keywords ?? "",
      filters: (symbol.part.footprint_filters ?? []).join(" "),
      datasheet: symbol.part.datasheet ?? "",
      footprint: symbol.part.footprint ?? "",
    });
    startDrawing({ graphics: structuredClone(symbol.graphics), pins: structuredClone(symbol.pins) }, structuredClone(symbol.units ?? []));
    setPending(null);
    setProposal(null);
    setDirty(copyName !== null);
    setProblem(null);
  };

  const open = (entry: SymbolListEntry) =>
    guarded(async () => {
      try {
        const found = await backend.symbolEditor.load(entry.id);
        if (found) take(found.symbol, found.library, null);
        setNotice(null);
      } catch (error) {
        setProblem(errorMessage(t, error));
      }
    });

  const copy = (id: string, label: string) =>
    guarded(async () => {
      try {
        const found = await backend.symbolEditor.load(id);
        if (!found) return;
        take(found.symbol, null, t("designer.copy.name", { name: label }));
        setNotice(t("designer.copy.loaded", { name: label }));
      } catch (error) {
        setProblem(errorMessage(t, error));
      }
    });

  // A symbol asked for from the schematic: one's own opens, another as a copy.
  const [adoptFrom, setAdoptFrom] = useState<string | null>(props.adopt && !props.adopt.startsWith("own:") ? props.adopt : null);
  const startId = props.start ?? null;
  useEffect(() => {
    if (!startId) return;
    let current = true;
    backend.symbolEditor
      .load(startId)
      .then((found) => {
        if (!current || !found) return;
        if (found.library) take(found.symbol, found.library, null);
        else {
          take(found.symbol, null, t("designer.copy.name", { name: found.symbol.name }));
          setNotice(t("designer.copy.loaded", { name: found.symbol.name }));
        }
      })
      .catch((error) => current && setProblem(errorMessage(t, error)));
    return () => {
      current = false;
    };
    // `take` only sets state; the start is read once.
  }, [startId, t]);

  const takeProposal = async (reply: DatasheetReply) => {
    setProblem(null);
    setNotice(null);
    setProposal(reply);
    setChecked(false);
    const part = reply.proposal;
    if (!part) return;
    setLoaded(null);
    const half = Math.ceil(part.pins.length / 2);
    setFields({ ...EMPTY_FIELDS, name: part.name, prefix: part.reference_prefix || "U", description: part.description });
    if (part.pins.length > 0) {
      startDrawing(boxSymbol(part.pins.map((pin, index) => ({ number: pin.number, name: pin.name, kind: pin.kind as PinKind, side: index < half ? "left" : "right" }))));
    }
    setDirty(true);
    let pads = part.pads;
    if (pads.length === 0 && part.footprint?.kind === "pads") pads = part.footprint.pads;
    if (pads.length === 0 && part.footprint?.kind === "template") pads = await backend.designer.template(part.footprint.template).catch(() => []);
    if (pads.length > 0) {
      const body = part.body ?? bodyFor(pads, "dual");
      setPending({ name: part.name, pads, body: { ...body, color: DARK }, hasBody: Boolean(part.body), model: null });
    }
  };

  /** One entry of a datasheet's check list into the editor, with its footprint. */
  const loadEntry = async (entry: Candidate) => {
    setLoaded(null);
    setFields((current) => ({ ...EMPTY_FIELDS, prefix: current.prefix || "U", datasheet: current.datasheet, name: entry.name }));
    startDrawing(pinoutSymbol(entry.pinout));
    setProposal(null);
    setDirty(true);
    const tabled = entry.dimensions ? await previewOf(entry).catch(() => null) : null;
    const pads = entry.dimensions ? (tabled?.pattern.pads ?? null) : await padsOf(entry);
    if (!pads) {
      setPending(null);
      setNotice(t("designer.pinouts.noFootprint"));
      return;
    }
    const body = tabled ? { width: tabled.pattern.bodySize.x, length: tabled.pattern.bodySize.y, height: tabled.pattern.height } : bodyFor(pads, entry.pinout.arrangement);
    setPending({
      name: entry.name,
      pads,
      body: { ...body, color: DARK },
      hasBody: tabled !== null,
      package: tabled && entry.dimensions ? { dimensions: tabled.dimensions, density: entry.dimensions.density } : undefined,
      model: null,
    });
    setNotice(t("designer.pinouts.loadedWithFootprint", { footprint: entry.name }));
  };

  const libraryLabel = (library: WritableLibrary) => (library.own ? t("libraries.own.label") : library.name || library.path);
  const selected = libraries?.libraries.find((library) => library.key === target) ?? null;
  const libraryOf = (key: string) => {
    const library = libraries?.libraries.find((entry) => entry.key === key);
    return library ? libraryLabel(library) : key;
  };

  const createLibrary = async (path: string, name: string) => {
    try {
      takeLibraries(await backend.libraries.create(path, name));
      setNotice(t("libraries.created", { path }));
    } catch (error) {
      setProblem(errorMessage(t, error));
    }
  };

  const newLibrary = async () => {
    setProblem(null);
    setNotice(null);
    const path = await backend.pickDirectory().catch(() => null);
    if (!path) return;
    try {
      const inspection = await backend.sources.inspect(path);
      if (inspection.kind === "kicad") setProblem(t("errors.library.kicadFolder", { path }));
      else if (inspection.kind === "other") setSetupFolder({ path, inspection });
      else await createLibrary(path, inspection.name);
    } catch (error) {
      setProblem(errorMessage(t, error));
    }
  };

  /** A datasheet file is copied into the library; a web link stays a link. */
  const storedDatasheet = async (): Promise<string | null> => {
    const value = fields.datasheet.trim();
    if (!value || isWebLink(value)) return value || null;
    const stored = await backend.designer.datasheet.store(value, target);
    if (stored.path !== value) setFields((current) => ({ ...current, datasheet: stored.path }));
    return stored.path;
  };

  const browseDatasheet = async () => {
    setProblem(null);
    try {
      const path = await backend.pickOpenFile(t("fileFilter.pdf"), "pdf");
      if (!path) return;
      const stored = await backend.designer.datasheet.store(path, target);
      set({ datasheet: stored.path });
      setNotice(t(stored.alreadyThere ? "designer.datasheetFile.known" : "designer.datasheetFile.copied", { path: stored.path }));
    } catch (error) {
      setProblem(errorMessage(t, error));
    }
  };

  const chooseModel = async () => {
    if (!pending) return;
    try {
      const path = await backend.pickModelFile(t("fileFilter.model"));
      if (path) setPending({ ...pending, model: { path, scale: "1", zOffset: "0" } });
    } catch (error) {
      setProblem(errorMessage(t, error));
    }
  };

  const save = async (replace: { symbol?: boolean; footprint?: boolean } = {}) => {
    setProblem(null);
    setNotice(null);
    if (proposal && !checked) {
      setProblem(t("designer.datasheet.mustCheck"));
      return;
    }
    const badUnit = unitsProblem(units);
    if (badUnit) {
      setSheet({ unit: Math.max(0, units.findIndex((unit) => unit.name.trim() === badUnit.unit.trim())), alternate: false });
      setProblem(t("designer.units.problem", { unit: badUnit.unit, problem: t(`designer.symbol.problem.${badUnit.code}`, { number: badUnit.detail }) }));
      return;
    }
    const drawnProblem = units.length > 0 ? null : symbolProblem(drawn);
    if (drawnProblem) {
      setProblem(t(`designer.symbol.problem.${drawnProblem.code}`, { number: drawnProblem.detail }));
      return;
    }
    let footprint = fields.footprint.trim() || null;
    try {
      // A footprint from the datasheet first, with its 3D model; the symbol then refers to it.
      if (pending) {
        const model = pending.model;
        const scale = model ? readMm(model.scale) : 1;
        const zOffset = model ? readMm(model.zOffset) : 0;
        if (model && (scale === null || scale <= 0 || zOffset === null)) {
          setProblem(t("designer.badModel"));
          return;
        }
        if (!pending.name.trim()) {
          setProblem(t("designer.footprintName"));
          return;
        }
        const saved = await backend.footprintEditor.save(
          {
            name: pending.name.trim(),
            pads: pending.pads,
            graphics: [],
            body: pending.body,
            outlineOnly: !pending.hasBody,
            keepBodyOf: null,
            package: pending.package,
            model: model ? { path: model.path, scale: scale ?? 1, zOffset: zOffset ?? 0, offset: [0, 0, 0], rotate: [0, 0, 0] } : null,
            checkedProposal: proposal !== null && checked,
          },
          target,
          replace.footprint ?? false,
        );
        footprint = saved.id;
        setTight(saved.tight);
        setOwnFootprints(saved.footprints);
        setPending(null);
        setFields((current) => ({ ...current, footprint: saved.id }));
      }
      const datasheet = await storedDatasheet();
      const saved = await backend.symbolEditor.save(
        {
          name: fields.name,
          referencePrefix: fields.prefix,
          value: fields.value,
          description: fields.description,
          keywords: fields.keywords,
          footprintFilters: fields.filters.split(/[\s,;]+/).filter(Boolean),
          datasheet,
          footprint,
          symbol: drawn,
          units,
          checkedProposal: proposal !== null && checked,
        },
        target,
        replace.symbol ?? false,
      );
      setSymbols(saved.symbols);
      setLoaded({ id: saved.id, library: target });
      setProposal(null);
      setChecked(false);
      setDirty(false);
      let notice = t("designer.saved", { name: fields.name.trim(), library: selected ? libraryLabel(selected) : "" });
      if (adoptFrom && adoptFrom !== saved.id) {
        const report = await backend.adopt.symbol(adoptFrom, saved.id);
        setAdoptFrom(null);
        if (report.replaced.length > 0) props.onAdopted?.();
        notice = `${notice} ${adoptNotice(t, report)}`;
      }
      setNotice(notice);
      props.onSaved();
    } catch (error) {
      if (hasCode(error, "designer.partExists")) setConfirm({ kind: "symbol" });
      else if (hasCode(error, "designer.footprintExists")) setConfirm({ kind: "footprint" });
      else setProblem(errorMessage(t, error));
    }
  };

  /** Every checked entry of the check list as a part of its own in the chosen library. */
  const saveChecked = async (chosen: Candidate[]) => {
    setSavingVariants(true);
    setProblem(null);
    setNotice(null);
    const saved: string[] = [];
    const taken: string[] = [];
    const skipped: string[] = [];
    const existing: string[] = [];
    try {
      const sheet = await storedDatasheet();
      for (const entry of chosen) {
        const pinout = entry.pinout;
        const tabled = entry.dimensions ? await previewOf(entry).catch(() => null) : null;
        const pads = entry.dimensions ? (tabled?.pattern.pads ?? null) : await padsOf(entry);
        if (!pads) {
          skipped.push(entry.titles.join(" / "));
          continue;
        }
        const variant = entry.name.trim();
        const symbol = pinoutSymbol(pinout);
        const body = tabled ? { width: tabled.pattern.bodySize.x, length: tabled.pattern.bodySize.y, height: tabled.pattern.height } : bodyFor(pads, pinout.arrangement);
        // A part of this name is never replaced without asking: it is left out.
        const result = await backend.designer
          .save(
            {
              name: variant,
              referencePrefix: fields.prefix.trim() || "U",
              pins: symbol.pins.map((pin) => ({ number: pin.number, name: pin.name, kind: pin.kind, side: pin.direction === "left" ? "right" : "left" })),
              symbol,
              footprint: {
                name: variant,
                pads,
                body: { ...body, color: DARK },
                outlineOnly: tabled === null,
                package: tabled && entry.dimensions ? { dimensions: tabled.dimensions, density: entry.dimensions.density } : undefined,
              },
              model: null,
              datasheet: sheet,
              checkedProposal: false,
            },
            target,
            false,
          )
          .catch((error: unknown) => {
            if (hasCode(error, "designer.partExists")) return null;
            throw error;
          });
        if (!result) {
          existing.push(variant);
          continue;
        }
        saved.push(variant);
        taken.push(entry.key);
      }
      changeReview((list) => withoutEntries(list, taken));
      setSymbols(await backend.symbolEditor.list());
      setOwnFootprints(await backend.footprintEditor.list());
      setNotice(
        [
          saved.length ? t("designer.pinouts.saved", { names: saved.join(", "), library: selected ? libraryLabel(selected) : "", interpolation: { escapeValue: false } }) : "",
          skipped.length ? t("designer.pinouts.skipped", { titles: skipped.join(", ") }) : "",
          existing.length ? t("designer.pinouts.existing", { names: existing.join(", "), interpolation: { escapeValue: false } }) : "",
        ]
          .filter(Boolean)
          .join(" "),
      );
      if (saved.length) props.onSaved();
    } catch (error) {
      setProblem(errorMessage(t, error));
    } finally {
      setSavingVariants(false);
    }
  };

  const remove = async (entry: SymbolListEntry) => {
    try {
      setSymbols(await backend.symbolEditor.remove(entry.id, entry.library));
      if (loaded?.id === entry.id) startNew();
      props.onSaved();
    } catch (error) {
      setProblem(errorMessage(t, error));
    }
  };

  const visible = useMemo(() => {
    const query = search.trim().toLowerCase();
    return symbols.filter((entry) => !query || entry.name.toLowerCase().includes(query) || entry.description.toLowerCase().includes(query));
  }, [symbols, search]);

  const footprintOptions = useMemo(
    () => [...ownFootprints.map((entry) => ({ id: entry.id, name: entry.name })), ...footprints.map((entry) => ({ id: entry.id, name: entry.name }))],
    [ownFootprints, footprints],
  );

  // Library files come in and go out here, for the library chosen below (decided 14.12.2026).
  const reloadParts = async () => {
    setSymbols(await backend.symbolEditor.list());
    setOwnFootprints(await backend.footprintEditor.list().catch(() => []));
    takeLibraries(await backend.libraries.writable());
  };
  const importFile = async () => {
    setProblem(null);
    setNotice(null);
    try {
      const path = await backend.pickOpenFile(t("fileFilter.library"), "troniclib");
      if (!path) return;
      const library = selected;
      const report = await backend.designer.importLibrary(path, target);
      await reloadParts();
      const lines = [t("designer.list.imported", { library: library ? libraryLabel(library) : target, count: report.imported })];
      if (report.existing.length) lines.push(t("designer.list.importExisting", { names: report.existing.join(", ") }));
      if (report.invalid.length) lines.push(t("designer.list.importInvalid", { names: report.invalid.join(", ") }));
      setNotice(lines.join(" "));
    } catch (error) {
      setProblem(errorMessage(t, error));
    }
  };
  const exportFile = async () => {
    setProblem(null);
    setNotice(null);
    try {
      const path = await backend.pickSaveFile(t("fileFilter.library"), "troniclib");
      if (!path) return;
      const count = await backend.designer.exportLibrary(path, target);
      setNotice(t("designer.list.exported", { count, path }));
    } catch (error) {
      setProblem(errorMessage(t, error));
    }
  };

  const pendingPath = pending && selected ? joinPath(selected.path, "footprints", `${fileStem(pending.name) || "?"}.tronicfp`) : null;
  const shownOwn = shown?.library ? ownFootprints.find((entry) => entry.id === footprintId) : undefined;
  const onLeave = useCallback(() => setLeave(null), []);

  return (
    <div className="editor-layout" data-testid="symbol-editor-panel">
      <aside className="editor-list" aria-label={t("designer.list.title")}>
        <h2>{t("designer.title")}</h2>
        <div className="editor-list-actions">
          <button type="button" onClick={() => guarded(startNew)}>
            {t("designer.list.new")}
          </button>
          <button type="button" title={t("designer.list.importHint")} onClick={() => void importFile()}>
            {t("designer.list.import")}
          </button>
          <button type="button" title={t("designer.list.exportHint")} onClick={() => void exportFile()}>
            {t("designer.list.export")}
          </button>
        </div>
        <CopyOf onCopy={copy} />
        <details className="editor-import">
          <summary>{t("designer.import.title")}</summary>
          <DatasheetAssistant
            configured={aiConfigured}
            onReply={(reply) => void takeProposal(reply)}
            onPinouts={(result, proposedName) => {
              const partName = proposedName ?? result.name ?? (fields.name.trim() || t("designer.review.unnamed"));
              changeReview(reviewCandidates(result, partName));
              setNotice(t("designer.pinouts.found", { count: result.pinouts.length }));
            }}
            onFile={(path) => setFields((current) => (current.datasheet.trim() ? current : { ...current, datasheet: path }))}
          />
        </details>
        {review && review.length > 0 && (
          <ImportReview
            list={review}
            busy={savingVariants}
            onChange={(list) => changeReview(list)}
            onEdit={(entry) => {
              void loadEntry(entry);
              changeReview((list) => withoutEntries(list, [entry.key]));
            }}
            onSave={(chosen) => void saveChecked(chosen)}
            onDiscard={() => changeReview(null)}
          />
        )}
        <input className="editor-search" type="search" placeholder={t("designer.list.search")} aria-label={t("designer.list.search")} value={search} onChange={(event) => setSearch(event.target.value)} />
        {symbols.length === 0 && <p className="muted">{t("designer.noParts")}</p>}
        <ul className="editor-items" data-testid="symbol-list">
          {visible.map((entry) => (
            <li key={`${entry.library}:${entry.id}`} className={loaded?.id === entry.id ? "active" : undefined}>
              <button type="button" className="editor-item" title={entry.file} onClick={() => void open(entry)}>
                <strong>{entry.name}</strong>
                <span className="muted">
                  {t("designer.list.facts", { pins: entry.pins })}
                  {(libraries?.libraries.length ?? 0) > 1 ? ` · ${libraryOf(entry.library)}` : ""}
                </span>
              </button>
              <button type="button" className="icon-only" aria-label={t("designer.list.remove", { name: entry.name })} onClick={() => void remove(entry)}>
                ×
              </button>
            </li>
          ))}
        </ul>
      </aside>

      <section className="editor-main" aria-label={t("designer.symbol.title")}>
        <UnitBar
          units={units}
          sheet={sheet}
          onSheet={setSheet}
          onAdd={() => {
            const next = addUnit(drawn, units);
            changeUnits(next, next.length - 1);
          }}
          onCopy={() => changeUnits(copyUnit(units, sheet.unit), units.length)}
          onRemove={() => {
            const left = removeUnit(drawn, units, sheet.unit);
            setDrawn(left.single);
            changeUnits(left.units, sheet.unit);
          }}
          onRename={(name) => changeUnits(units.map((unit, index) => (index === sheet.unit ? { ...unit, name } : unit)), sheet.unit, sheet.alternate)}
          onAlternate={(present) =>
            changeUnits(
              units.map((unit, index) =>
                index === sheet.unit ? { ...unit, alternate: present ? structuredClone({ graphics: unit.graphics, pins: unit.pins }) : null } : unit,
              ),
              sheet.unit,
              present,
            )
          }
        />
        <SymbolEditor key={`${sheet.unit}-${sheet.alternate}`} value={onCanvas} onChange={draw} otherPins={otherPins} />
      </section>

      <aside className="editor-props" aria-label={t("designer.properties")}>
        {proposal && (
          <section className="datasheet-proposal" aria-label={t("designer.datasheet.banner")} data-testid="datasheet-proposal">
            <p className="sim-warning">
              <strong>{t("designer.datasheet.banner")}</strong>
            </p>
            <p className="muted hint">{t("designer.datasheet.bannerHint", { model: proposal.model, origin: proposal.origin, interpolation: { escapeValue: false } })}</p>
            {proposal.possibly_cut && (
              <p className="field-error" role="alert" data-testid="datasheet-cut">
                {proposal.context_length ? t("designer.datasheet.cutKnown", { limit: proposal.context_length }) : t("designer.datasheet.cut")}
              </p>
            )}
            {!proposal.proposal && <p className="field-error">{t("designer.datasheet.noPart")}</p>}
            {proposal.proposal && proposal.proposal.uncertain.length > 0 && (
              <>
                <h4>{t("designer.datasheet.uncertain")}</h4>
                <ul>
                  {proposal.proposal.uncertain.map((note, index) => (
                    <li key={index}>{note}</li>
                  ))}
                </ul>
              </>
            )}
            {proposal.proposal && proposal.proposal.problems.length > 0 && (
              <>
                <h4>{t("designer.datasheet.problems")}</h4>
                <ul>
                  {proposal.proposal.problems.map((item, index) => (
                    <li key={index}>{t(`designer.datasheet.problem.${item.code}`, { detail: item.detail })}</li>
                  ))}
                </ul>
              </>
            )}
            <details open={!proposal.proposal}>
              <summary>{t("designer.datasheet.answer")}</summary>
              <pre className="sim-deck ai-payload">{proposal.text}</pre>
            </details>
            <label className="check-row">
              <input type="checkbox" checked={checked} onChange={(event) => setChecked(event.target.checked)} />
              <span>{t("designer.datasheet.checked")}</span>
            </label>
            <button type="button" onClick={() => setProposal(null)}>
              {t("designer.datasheet.discard")}
            </button>
          </section>
        )}

        <h3>{t("designer.properties")}</h3>
        <div className="field-pair">
          <label className="field">
            <span>{t("schematic.customPart.name")}</span>
            <input value={fields.name} onChange={(event) => set({ name: event.target.value })} />
          </label>
          <label className="field">
            <span>{t("schematic.customPart.prefix")}</span>
            <input value={fields.prefix} maxLength={16} onChange={(event) => set({ prefix: event.target.value })} />
          </label>
        </div>
        <label className="field">
          <span>{t("designer.fields.value")}</span>
          <input value={fields.value} placeholder={fields.name} maxLength={100} onChange={(event) => set({ value: event.target.value })} />
        </label>
        <label className="field">
          <span>{t("designer.fields.description")}</span>
          <input value={fields.description} maxLength={500} onChange={(event) => set({ description: event.target.value })} />
        </label>
        <label className="field">
          <span>{t("designer.fields.keywords")}</span>
          <input value={fields.keywords} maxLength={200} onChange={(event) => set({ keywords: event.target.value })} />
        </label>
        <label className="field">
          <span>{t("designer.fields.filters")}</span>
          <input value={fields.filters} placeholder="SOIC*3.9x4.9mm* DIP*" onChange={(event) => set({ filters: event.target.value })} />
        </label>
        <p className="muted hint">{t("designer.fields.filtersHint")}</p>
        <div className="field-pair datasheet-field">
          <label className="field">
            <span>{t("schematic.properties.datasheet")}</span>
            <input value={fields.datasheet} placeholder={t("schematic.properties.datasheetPlaceholder")} onChange={(event) => set({ datasheet: event.target.value })} />
          </label>
          <button type="button" onClick={() => void browseDatasheet()}>
            {t("designer.datasheetFile.browse")}
          </button>
        </div>

        <h3>{t("designer.preview")}</h3>
        <div className="editor-previews">
          <figure>
            <SymbolPreview symbol={asSymbol(fields, onCanvas)} label={t("designer.previewSymbol")} width={220} height={150} />
            <figcaption>{t("designer.previewSymbol")}</figcaption>
          </figure>
          {pending && (
            <>
              <figure>
                <FootprintPicture pads={pending.pads} graphics={[]} label={t("designer.previewFootprint")} />
                <figcaption>{t("designer.previewFootprint")}</figcaption>
              </figure>
              {pending.hasBody && (
                <figure>
                  <BodyPicture pads={pending.pads} body={pending.body} label={t("designer.preview3d")} />
                  <figcaption>{t("designer.preview3d")}</figcaption>
                </figure>
              )}
            </>
          )}
          {!pending && shown && (
            <>
              <figure>
                <FootprintPicture pads={shown.pads} graphics={shown.graphics} label={t("designer.previewFootprint")} />
                <figcaption>{t("designer.previewFootprint")}</figcaption>
              </figure>
              {shown.hasBody && (
                <figure>
                  <BodyPicture pads={shown.pads} body={shown.body} label={t("designer.preview3d")} />
                  <figcaption>{t("designer.preview3d")}</figcaption>
                </figure>
              )}
            </>
          )}
        </div>

        <h3>{t("designer.footprint")}</h3>
        {pending ? (
          <fieldset className="track-settings" data-testid="pending-footprint">
            <legend>{t("designer.pending.title")}</legend>
            <p className="muted hint">{t("designer.pending.hint")}</p>
            <label className="field">
              <span>{t("designer.pending.name")}</span>
              <input value={pending.name} onChange={(event) => setPending({ ...pending, name: event.target.value })} />
            </label>
            {pendingPath && (
              <p className="muted hint selectable" data-testid="pending-footprint-path">
                {pendingPath}
              </p>
            )}
            <label className="field">
              <span>{t("designer.pending.model")}</span>
              <input
                value={pending.model?.path ?? ""}
                placeholder={t("designer.pending.noModel")}
                data-testid="pending-model-path"
                onChange={(event) => setPending({ ...pending, model: event.target.value.trim() ? { scale: "1", zOffset: "0", ...pending.model, path: event.target.value } : null })}
              />
            </label>
            <div className="sim-actions">
              <button type="button" onClick={() => void chooseModel()}>
                {t("designer.pending.chooseModel")}
              </button>
              <button type="button" onClick={() => setPending(null)}>
                {t("designer.pending.discard")}
              </button>
            </div>
          </fieldset>
        ) : (
          <>
            <div className="field-pair">
              <label className="field">
                <span>{t("designer.fields.footprint")}</span>
                <input list="symbol-editor-footprints" value={fields.footprint} placeholder={t("designer.fields.noFootprint")} onChange={(event) => set({ footprint: event.target.value })} />
                <datalist id="symbol-editor-footprints">
                  {footprintOptions.map((option) => (
                    <option key={option.id} value={option.id}>
                      {option.name}
                    </option>
                  ))}
                </datalist>
              </label>
              {props.onOpenFootprintEditor && (
                <button type="button" onClick={() => guarded(() => props.onOpenFootprintEditor?.(footprintId || null))}>
                  {t("designer.fields.editFootprint")}
                </button>
              )}
            </div>
            {shown && (
              <dl className="editor-paths" data-testid="footprint-paths">
                <dt>{t("designer.paths.footprint")}</dt>
                <dd className="selectable">{shownOwn?.file ?? shown.file ?? footprintId}</dd>
                <dt>{t("designer.paths.model")}</dt>
                <dd className="selectable">{shown.model?.path ?? t(shown.hasBody ? "designer.paths.bodyOnly" : "view3d.none")}</dd>
              </dl>
            )}
            {footprintId && !shown && <p className="muted hint">{t("designer.fields.footprintUnknown")}</p>}
          </>
        )}
        {tight.length > 0 && (
          <p className="sim-warning" data-testid="designer-check">
            {t("designer.tight", { pairs: tight.map((pair) => `${pair.a}–${pair.b}`).join(", ") })}
          </p>
        )}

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
        {adoptFrom && (
          <p className="designer-notice" data-testid="adopt-hint">
            {t("adopt.hint", { id: adoptFrom })}
          </p>
        )}
        <h3>{t("designer.library.title")}</h3>
        <label className="field">
          <span>{t("designer.library.label")}</span>
          <select
            value={target}
            data-testid="designer-library"
            onChange={(event) => {
              if (event.target.value === NEW_LIBRARY) void newLibrary();
              else setTarget(event.target.value);
            }}
          >
            {libraries?.libraries.map((library) => (
              <option key={library.key} value={library.key}>
                {libraryLabel(library)}
              </option>
            ))}
            <option value={NEW_LIBRARY}>{t("designer.library.new")}</option>
          </select>
        </label>
        {selected && (
          <p className="muted hint selectable" data-testid="designer-library-path">
            {selected.path}
          </p>
        )}
        <div className="sim-actions">
          <button type="button" className="primary" disabled={!fields.name.trim() || (units.length > 0 ? units.every((unit) => unit.pins.length === 0) : drawn.pins.length === 0)} onClick={() => void save()}>
            {icons.save}
            {pending ? t("designer.saveBoth") : t("designer.save")}
          </button>
        </div>
        <p className="review-note">{t("designer.reviewNote")}</p>
      </aside>

      {setupFolder && (
        <LibrarySetupDialog
          folder={setupFolder}
          onSetUp={() => {
            const { path, inspection } = setupFolder;
            setSetupFolder(null);
            void createLibrary(path, inspection.name);
          }}
          onCancel={() => setSetupFolder(null)}
        />
      )}
      {confirm && (
        <Modal title={t("designer.replace.title")} onEscape={() => setConfirm(null)}>
          <p>
            {confirm.kind === "symbol"
              ? t("designer.replace.text", { name: fields.name.trim(), library: selected ? libraryLabel(selected) : "" })
              : t("designer.replace.footprint", { name: pending?.name.trim() ?? "", library: selected ? libraryLabel(selected) : "" })}
          </p>
          <div className="modal-actions">
            <button type="button" onClick={() => setConfirm(null)}>
              {t("common.cancel")}
            </button>
            <button
              type="button"
              className="primary"
              onClick={() => {
                const kind = confirm.kind;
                setConfirm(null);
                void save(kind === "symbol" ? { symbol: true } : { footprint: true });
              }}
            >
              {t("designer.replace.confirm")}
            </button>
          </div>
        </Modal>
      )}
      {leave && (
        <Modal title={t("designer.leave.title")} onEscape={onLeave}>
          <p>{t("designer.leave.text")}</p>
          <div className="modal-actions">
            <button type="button" onClick={onLeave}>
              {t("common.cancel")}
            </button>
            <button
              type="button"
              className="primary"
              onClick={() => {
                const then = leave;
                setLeave(null);
                setDirty(false);
                then();
              }}
            >
              {t("designer.leave.discard")}
            </button>
          </div>
        </Modal>
      )}
      <span hidden data-testid="body-size">
        {pending ? `${pending.body.width / NM}×${pending.body.length / NM}` : ""}
      </span>
    </div>
  );
}
