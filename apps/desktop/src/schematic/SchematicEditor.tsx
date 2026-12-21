import { IconTool } from "../components/IconTool";
import { FrameDialog } from "./FrameDialog";
import { FrameDrawing, frameLabels } from "./frame";
import { printPages } from "./printout";
import { FrameLogo } from "./render";
import { logoOf, sheetPages } from "./sheetPages";
import { PointerEvent, useCallback, useEffect, useMemo, useRef, useState, WheelEvent } from "react";
import { useTranslation } from "react-i18next";
import type { FocusRequest } from "../readiness/types";
import { backend, EditorView, Snippet } from "../api/backend";
import { SnippetPanel, SnippetSaveDialog, symbolsOf, today } from "./Snippets";
import { crosshairShown, formatGrid, formatLength } from "../components/grid";
import { icons } from "../components/icons";
import { TextPromptDialog, LabelDialog } from "./EditorDialogs";
import {
  allElementIds,
  Camera,
  clipFromSelection,
  clipOrigin,
  elementsInRect,
  fitCamera,
  GRID,
  pinAt,
  hitTest,
  isConnectionPoint,
  Rect,
  route,
  screenToWorld,
  sheetBounds,
  snap,
  snapToConnection,
  zoomAt,
} from "./geometry";
import { LibraryPanel } from "./LibraryPanel";
import { drawScene, Overlay } from "./render";
import { TextField, textAt } from "./texts";
import { SidePanel } from "./SidePanel";
import {
  ApplyResult,
  Clip,
  EditCommand,
  LabelKind,
  NetHighlight,
  Point,
  Rotation,
  SchematicView,
  Sheet,
  SymbolDef,
  UnitSlot,
  Violation,
} from "./types";
import { freeSlots, nextSlot, sameSlot, shownReference, symbolOf, unitReference, unitView } from "./units";
import { isSourceId } from "./sourceIds";

export type Tool =
  | { kind: "select" }
  | { kind: "wire" }
  | { kind: "bus" }
  | { kind: "label" }
  | { kind: "no_connect" }
  | { kind: "junction" }
  | { kind: "block" }
  | { kind: "place"; symbol: string; rotation: Rotation; mirror: boolean; variant?: string; slot?: UnitSlot | null; begun?: string | null }
  /** A snippet hanging at the pointer until it is placed. */
  | { kind: "snippet"; file: string; snippet: Snippet; symbols: Record<string, SymbolDef> };

/** What the schematic editor is asked to do from the menu; a new `seq` each time. */
export type SchematicRequest = { kind: "frame" | "pdf" | "print" | "snippetSave" | "snippetInsert"; seq: number };

type Prompt =
  | { kind: "label"; at: Point }
  | { kind: "block"; at: Point }
  | { kind: "add_sheet" }
  | { kind: "rename_sheet"; sheet: number; name: string };

type Drag =
  | { kind: "pan"; sx: number; sy: number; ox: number; oy: number }
  | { kind: "move"; start: Point; moved: boolean }
  | { kind: "box"; start: Point; additive: boolean }
  /** Reference or value of a part: `origin` is the text's start when the drag began. */
  | { kind: "text"; id: number; field: TextField; start: Point; origin: Point; part: Point; moved: boolean };

const unset = new Set<number>();

/** Nothing drawn on the sheet yet. */
export function isEmptySheet(sheet: Sheet): boolean {
  return [sheet.components, sheet.wires, sheet.buses, sheet.labels, sheet.no_connects, sheet.junctions, sheet.instances].every(
    (list) => list.length === 0,
  );
}

export function SchematicEditor(props: {
  /** False while a dialog of the application is open. */
  active: boolean;
  onDirty: (dirty: boolean) => void;
  onError: (error: unknown) => void;
  /** A place to show, from the check list. */
  focus?: FocusRequest | null;
  /** Frame dialog, PDF or printing, asked for from the menu; a new `seq` each time. */
  request?: SchematicRequest | null;
  /** How many elements are selected, for the menu entries that need a selection. */
  onSelectionCount?: (count: number) => void;
  /** Called once a request was carried out, so that it is not carried out again. */
  onRequestDone?: () => void;
  /** The project's name, for the PDF file name and title. */
  projectName?: string;
  /** Grid and crosshair from the settings; 50 mil and a small cross if not given. */
  display?: EditorView;
  /** Opens a part's symbol or footprint in its editor, as one's own copy the project then uses. */
  onEditOwn?: (kind: "symbol" | "footprint", id: string) => void;
}) {
  const { active, onDirty, onError } = props;
  const { t, i18n } = useTranslation();
  const [view, setView] = useState<SchematicView | null>(null);
  const [library, setLibrary] = useState<SymbolDef[]>([]);
  const [tool, setToolState] = useState<Tool>({ kind: "select" });
  const [selection, setSelectionState] = useState<ReadonlySet<number>>(unset);
  const [prompt, setPrompt] = useState<Prompt | null>(null);
  const [highlight, setHighlight] = useState<NetHighlight | null>(null);
  const [violations, setViolations] = useState<Violation[] | null>(null);
  const [ercStale, setErcStale] = useState(false);
  const [sideTab, setSideTab] = useState<"properties" | "erc" | "netlist">("properties");
  const [netlistRevision, setNetlistRevision] = useState(0);

  const canvasRef = useRef<HTMLCanvasElement>(null);
  const size = useRef({ width: 800, height: 600 });
  const camera = useRef<Camera>({ ox: 400, oy: 300, scale: 14 });
  const fitted = useRef(false);
  const sized = useRef(false);
  const drag = useRef<Drag | null>(null);
  const routing = useRef<Point[]>([]);
  // Packages each symbol comes in, asked once per symbol.
  const packageCache = useRef(new Map<string, Promise<{ variant: string; footprint: string }[]>>());
  const footprintFor = async (symbol: string, variant: string): Promise<string | null> => {
    if (!variant) return null;
    let choices = packageCache.current.get(symbol);
    if (!choices) {
      choices = backend.schematic.packageChoices(symbol);
      packageCache.current.set(symbol, choices);
    }
    try {
      return (await choices).find((choice) => choice.variant === variant)?.footprint ?? null;
    } catch (error) {
      packageCache.current.delete(symbol);
      onError(error);
      return null;
    }
  };
  const cursor = useRef<Point | null>(null);
  const [pinTip, setPinTip] = useState<{ x: number; y: number; text: string } | null>(null);
  // Snippets: the save dialog, the list at the left edge and the right-click menu.
  const [snippetSave, setSnippetSave] = useState(false);
  const [snippetPanel, setSnippetPanel] = useState(false);
  const [contextMenu, setContextMenu] = useState<{ x: number; y: number } | null>(null);
  const moveDelta = useRef<Point | null>(null);
  const textDrag = useRef<{ id: number; field: TextField; offset: Point } | null>(null);
  const box = useRef<Rect | null>(null);
  const clipboard = useRef<Clip | null>(null);
  const frameRequest = useRef<number | null>(null);
  // The drawing frame of the sheet shown, from the backend.
  const sheetFrame = useRef<{ drawing: FrameDrawing; logo: FrameLogo | null } | null>(null);
  const [frameOpen, setFrameOpen] = useState(false);
  const [outputNotice, setOutputNotice] = useState<string | null>(null);

  // Current values for the event handlers and the draw function.
  const live = useRef({ view, tool, selection, highlight, violations });
  live.current = { view, tool, selection, highlight, violations };
  const display = useRef(props.display);
  display.current = props.display;
  const grid = props.display?.grid ?? GRID;
  const gridRef = useRef(grid);
  gridRef.current = grid;
  // Where the pointer is, in the unit of the settings; written directly, not as state.
  const coords = useRef<HTMLSpanElement | null>(null);

  const draw = useCallback(() => {
    frameRequest.current = null;
    const canvas = canvasRef.current;
    const context = canvas?.getContext("2d", { alpha: false });
    const { view: currentView, tool: currentTool, selection: currentSelection, highlight: net, violations: found } = live.current;
    if (!context || !currentView) return;
    const routed =
      (currentTool.kind === "wire" || currentTool.kind === "bus") && routing.current.length && cursor.current
        ? {
            points: [
              ...routing.current,
              ...route(routing.current[routing.current.length - 1] as Point, cursor.current),
            ],
            bus: currentTool.kind === "bus",
          }
        : null;
    const placed = currentTool.kind === "place" ? symbolToPlace(currentView, currentTool.symbol) : undefined;
    const slot = currentTool.kind === "place" && placed ? nextSlot(currentView.parts, placed, currentTool.slot, currentTool.begun) : null;
    const ghostSymbol = placed && slot ? unitView(placed, slot.unit) : placed;
    const overlay: Overlay = {
      selection: currentSelection,
      highlight: net ? { elements: new Set(net.elements), pins: net.pins } : null,
      violations: found ?? [],
      moveDelta: moveDelta.current,
      routing: routed,
      ghost:
        ghostSymbol && cursor.current && currentTool.kind === "place"
          ? {
              symbol: ghostSymbol,
              at: cursor.current,
              rotation: currentTool.rotation,
              mirror: currentTool.mirror,
            }
          : null,
      clip:
        currentTool.kind === "snippet" && cursor.current
          ? { clip: currentTool.snippet.clip, symbols: currentTool.symbols, delta: cursor.current }
          : null,
      box: box.current,
      // The chosen cross always or only while drawing (setting `schematic_crosshair_always`),
      // otherwise the small pointer cross.
      cursor: cursor.current,
      crosshair: crosshairShown(display.current?.crosshair ?? "small", display.current?.crosshairAlways !== false, currentTool.kind !== "select" && currentTool.kind !== "place" && currentTool.kind !== "snippet"),
      textDrag: textDrag.current,
    };
    drawScene(
      context,
      size.current.width,
      size.current.height,
      window.devicePixelRatio || 1,
      camera.current,
      currentView,
      overlay,
      { frame: sheetFrame.current?.drawing ?? null, logo: sheetFrame.current?.logo ?? null, grid: gridRef.current },
    );
  }, []);

  const libraryRef = useRef<SymbolDef[]>([]);
  libraryRef.current = library;
  // Parts from library sources are not in the project until placed. Their
  // definitions are read once for the preview on the pointer.
  const sourceSymbols = useRef(new Map<string, SymbolDef>());
  const [sourcesRead, setSourcesRead] = useState(0);
  /** The definition a click places. The project's copy may be from before the library knew the units. */
  const symbolToPlace = (current: SchematicView, id: string): SymbolDef | undefined => {
    const source = sourceSymbols.current.get(id);
    const own = current.symbols[id];
    if (own && !own.units?.length && source?.units?.length) return { ...own, units: source.units };
    return own ?? libraryRef.current.find((symbol) => symbol.id === id) ?? source;
  };

  const requestDraw = useCallback(() => {
    if (frameRequest.current === null) {
      frameRequest.current = requestAnimationFrame(draw);
    }
  }, [draw]);

  useEffect(requestDraw, [view, tool, selection, highlight, violations, requestDraw]);
  // A new grid or crosshair from the settings shows at once.
  useEffect(requestDraw, [props.display, requestDraw]);

  const placing = tool.kind === "place" ? tool.symbol : null;
  useEffect(() => {
    if (!isSourceId(placing) || sourceSymbols.current.has(placing) || live.current.view?.symbols[placing]?.units?.length) return;
    let active = true;
    backend.sources
      .symbol(placing)
      .then((symbol) => {
        if (!symbol) return;
        sourceSymbols.current.set(placing, symbol);
        if (active) setSourcesRead((count) => count + 1);
        if (active) requestDraw();
      })
      // A part that cannot be read says so when it is placed.
      .catch(() => undefined);
    return () => {
      active = false;
    };
  }, [placing, requestDraw]);

  const adopt = useCallback(
    (next: SchematicView) => {
      setView(next);
      onDirty(next.dirty);
    },
    [onDirty],
  );

  const setSelection = useCallback((ids: Iterable<number>) => setSelectionState(new Set(ids)), []);

  const setTool = useCallback(
    (next: Tool) => {
      routing.current = [];
      setToolState(next);
      if (next.kind !== "select") setSelection([]);
    },
    [setSelection],
  );

  // Loading.
  useEffect(() => {
    backend.schematic.library().then(setLibrary).catch(onError);
    backend.schematic
      .view(1)
      .then((loaded) => setView(loaded))
      .catch(onError);
  }, [onError]);

  const sheetId = view?.sheet.id ?? 1;

  const fit = useCallback(() => {
    const current = live.current.view;
    if (!current) return;
    const content = sheetBounds(current.sheet, current.symbols);
    const paper = sheetFrame.current?.drawing.paper;
    // With a frame the whole sheet of paper is shown.
    const bounds = paper
      ? {
          minX: Math.min(content?.minX ?? 0, 0),
          minY: Math.min(content?.minY ?? 0, 0),
          maxX: Math.max(content?.maxX ?? 0, paper.x),
          maxY: Math.max(content?.maxY ?? 0, paper.y),
        }
      : content;
    camera.current = fitCamera(bounds, size.current.width, size.current.height);
    requestDraw();
  }, [requestDraw]);

  // The first view waits for both the document and the real canvas size.
  const fitOnce = useCallback(() => {
    if (!fitted.current && live.current.view && sized.current) {
      fitted.current = true;
      fit();
    }
  }, [fit]);

  useEffect(fitOnce, [view, fitOnce]);

  // Canvas size.
  useEffect(() => {
    const canvas = canvasRef.current;
    if (!canvas || typeof ResizeObserver === "undefined") return;
    const observer = new ResizeObserver(() => {
      const ratio = window.devicePixelRatio || 1;
      const { clientWidth: width, clientHeight: height } = canvas;
      size.current = { width, height };
      canvas.width = Math.round(width * ratio);
      canvas.height = Math.round(height * ratio);
      sized.current = true;
      fitOnce();
      draw();
    });
    observer.observe(canvas);
    return () => observer.disconnect();
  }, [draw, fitOnce, view !== null]);

  const run = useCallback(
    async (command: EditCommand): Promise<ApplyResult | null> => {
      try {
        const result = await backend.schematic.apply(live.current.view?.sheet.id ?? 1, command);
        adopt(result.view);
        setErcStale(true);
        setHighlight(null);
        setNetlistRevision((revision) => revision + 1);
        return result;
      } catch (error) {
        onError(error);
        return null;
      }
    },
    [adopt, onError],
  );

  // The frame follows the sheet and every change of the document.
  useEffect(() => {
    if (!view) return;
    let live = true;
    Promise.all([backend.schematic.frame(view.sheet.id, frameLabels(t)), backend.schematic.frameSettings()])
      .then(async ([found, settings]) => {
        const logo = found ? await logoOf(settings?.logo) : null;
        if (!live) return;
        const first = found !== null && sheetFrame.current === null;
        sheetFrame.current = found ? { drawing: found.drawing, logo } : null;
        // A frame that appears shows its whole sheet once.
        if (first) fit();
        else requestDraw();
      })
      .catch(onError);
    return () => {
      live = false;
    };
  }, [view, t, onError, requestDraw, fit]);

  const applyFrame = useCallback(
    async (frame: import("./frame").DrawingFrame | null, format: import("./frame").PaperFormat | null) => {
      const sheet = live.current.view?.sheet;
      if (!sheet) return;
      const result = await backend.schematic.apply(sheet.id, { type: "set_frame", frame });
      adopt(result.view);
      if (JSON.stringify(sheet.format ?? null) !== JSON.stringify(format)) {
        adopt((await backend.schematic.apply(sheet.id, { type: "set_sheet_format", sheet: sheet.id, format })).view);
      }
      fitted.current = false;
      setTimeout(() => fit(), 0);
    },
    [adopt, fit],
  );

  const output = useCallback(
    async (kind: "pdf" | "print") => {
      setOutputNotice(null);
      try {
        const title = props.projectName || t("frame.output.untitled");
        if (kind === "pdf") {
          const path = await backend.pickSaveFile(t("frame.output.pdfFilter"), "pdf", `${title}.pdf`);
          if (!path) return;
          const { document, spilled } = await sheetPages(t, title);
          await backend.exportPdf(path, document);
          setOutputNotice(
            [t("frame.output.written", { path, pages: document.pages.length }), spilled.length ? t("frame.output.spilled", { sheets: spilled.join(", ") }) : ""]
              .filter(Boolean)
              .join(" "),
          );
        } else {
          const { document, spilled } = await sheetPages(t, title);
          if (spilled.length) setOutputNotice(t("frame.output.spilled", { sheets: spilled.join(", ") }));
          printPages(document);
        }
      } catch (error) {
        onError(error);
      }
    },
    [onError, props.projectName, t],
  );

  const openSnippetSave = useCallback(() => {
    setContextMenu(null);
    if (live.current.selection.size > 0) setSnippetSave(true);
  }, []);
  const openSnippetPanel = useCallback(() => {
    setContextMenu(null);
    setSnippetPanel(true);
  }, []);

  const saveSnippet = async (name: string, description: string): Promise<boolean> => {
    const current = live.current.view;
    if (!current) return false;
    try {
      const clip = clipFromSelection(current.sheet, live.current.selection);
      await backend.snippets.save(name, description, today(), clip);
      setSnippetSave(false);
      setOutputNotice(t("snippet.saved", { name: name.trim() }));
      return true;
    } catch (error) {
      onError(error);
      return false;
    }
  };

  const chooseSnippet = (file: string, snippet: Snippet) => {
    setSnippetPanel(false);
    setTool({ kind: "snippet", file, snippet, symbols: symbolsOf(snippet) });
  };

  const placeSnippet = async (file: string, at: Point) => {
    try {
      const result = await backend.snippets.place(file, live.current.view?.sheet.id ?? 1, at);
      adopt(result.view);
      setErcStale(true);
      setHighlight(null);
      setNetlistRevision((revision) => revision + 1);
      setTool({ kind: "select" });
      setSelection(result.created);
    } catch (error) {
      onError(error);
    }
  };

  // The right-click menu closes on a click elsewhere and with Escape.
  useEffect(() => {
    if (!contextMenu) return;
    const close = (event: Event) => {
      if (event instanceof KeyboardEvent && event.key !== "Escape") return;
      if (event.target instanceof Element && event.target.closest(".context-menu")) return;
      setContextMenu(null);
    };
    window.addEventListener("pointerdown", close, true);
    window.addEventListener("keydown", close, true);
    return () => {
      window.removeEventListener("pointerdown", close, true);
      window.removeEventListener("keydown", close, true);
    };
  }, [contextMenu]);

  const { onSelectionCount } = props;
  useEffect(() => onSelectionCount?.(selection.size), [onSelectionCount, selection]);

  const handled = useRef(0);
  useEffect(() => {
    const request = props.request;
    if (!request || request.seq === handled.current || !view) return;
    handled.current = request.seq;
    // A request is carried out once: an editor built anew (after the board, say)
    // must not open the dialog again.
    props.onRequestDone?.();
    if (request.kind === "frame") setFrameOpen(true);
    else if (request.kind === "snippetSave") openSnippetSave();
    else if (request.kind === "snippetInsert") openSnippetPanel();
    else void output(request.kind);
  }, [props.request, props.onRequestDone, view, output, openSnippetSave, openSnippetPanel]);

  const showSheet = useCallback(
    async (id: number) => {
      try {
        routing.current = [];
        setSelection([]);
        setHighlight(null);
        const next = await backend.schematic.view(id);
        setView(next);
        camera.current = fitCamera(sheetBounds(next.sheet, next.symbols), size.current.width, size.current.height);
      } catch (error) {
        onError(error);
      }
    },
    [onError, setSelection],
  );

  const restore = useCallback(
    async (which: "undo" | "redo") => {
      try {
        const id = live.current.view?.sheet.id ?? 1;
        const next = await (which === "undo" ? backend.schematic.undo(id) : backend.schematic.redo(id));
        adopt(next);
        setSelection([]);
        setErcStale(true);
        setHighlight(null);
        setNetlistRevision((revision) => revision + 1);
      } catch (error) {
        onError(error);
      }
    },
    [adopt, onError, setSelection],
  );

  const selectedIds = () => [...live.current.selection];

  const transformSelection = useCallback(
    (type: "rotate" | "mirror") => {
      const currentTool = live.current.tool;
      if (currentTool.kind === "place") {
        setToolState(
          type === "rotate"
            ? { ...currentTool, rotation: (((currentTool.rotation + 90) % 360) as Rotation) }
            : { ...currentTool, mirror: !currentTool.mirror },
        );
        return;
      }
      const ids = selectedIds();
      if (ids.length) void run({ type, sheet: live.current.view?.sheet.id ?? 1, ids });
    },
    [run],
  );

  const deleteSelection = useCallback(() => {
    const ids = selectedIds();
    if (ids.length) {
      void run({ type: "delete", sheet: live.current.view?.sheet.id ?? 1, ids });
      setSelection([]);
    }
  }, [run, setSelection]);

  const finishRoute = useCallback(() => {
    const currentTool = live.current.tool;
    const points = routing.current;
    routing.current = [];
    if (points.length >= 2 && (currentTool.kind === "wire" || currentTool.kind === "bus")) {
      void run({
        type: currentTool.kind === "wire" ? "add_wires" : "add_buses",
        sheet: live.current.view?.sheet.id ?? 1,
        points,
      });
    }
    requestDraw();
  }, [requestDraw, run]);

  const cancel = useCallback(() => {
    if (routing.current.length) {
      routing.current = [];
      requestDraw();
    } else if (live.current.tool.kind !== "select") {
      setTool({ kind: "select" });
    } else {
      setSelection([]);
    }
  }, [requestDraw, setSelection, setTool]);

  const paste = useCallback(async () => {
    const clip = clipboard.current;
    const origin = clip && clipOrigin(clip);
    if (!clip || !origin) return;
    const target = cursor.current ?? { x: origin.x + 2 * GRID, y: origin.y + 2 * GRID };
    const result = await run({
      type: "paste",
      sheet: live.current.view?.sheet.id ?? 1,
      clip,
      delta: { x: target.x - origin.x, y: target.y - origin.y },
    });
    if (result) setSelection(result.created);
  }, [run, setSelection]);

  // Keyboard.
  useEffect(() => {
    if (!active || prompt || snippetSave || snippetPanel) return;
    const onKey = (event: KeyboardEvent) => {
      const target = event.target as HTMLElement | null;
      if (target && ["INPUT", "TEXTAREA", "SELECT"].includes(target.tagName)) return;
      const key = event.key.toLowerCase();
      const current = live.current.view;
      if (event.ctrlKey || event.metaKey) {
        if (key === "z" && event.shiftKey) void restore("redo");
        else if (key === "z") void restore("undo");
        else if (key === "y") void restore("redo");
        else if (key === "c" && current) clipboard.current = clipFromSelection(current.sheet, live.current.selection);
        else if (key === "x" && current) {
          clipboard.current = clipFromSelection(current.sheet, live.current.selection);
          deleteSelection();
        } else if (key === "v") void paste();
        else if (key === "a" && current) setSelection(allElementIds(current.sheet));
        else return;
        event.preventDefault();
        return;
      }
      if (key === "escape") cancel();
      else if (key === "r") transformSelection("rotate");
      else if (key === "m") transformSelection("mirror");
      else if (key === "delete" || key === "backspace") deleteSelection();
      else if (key === "w") setTool({ kind: "wire" });
      else if (key === "b") setTool({ kind: "bus" });
      else if (key === "l") setTool({ kind: "label" });
      else if (key === "q") setTool({ kind: "no_connect" });
      else if (key === "j") setTool({ kind: "junction" });
      else if (key === "s") setTool({ kind: "select" });
      else if (key === "f") fit();
      else return;
      event.preventDefault();
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [active, cancel, deleteSelection, fit, paste, prompt, restore, setSelection, setTool, snippetPanel, snippetSave, transformSelection]);

  const position = (event: { clientX: number; clientY: number }) => {
    const rect = canvasRef.current?.getBoundingClientRect();
    return { sx: event.clientX - (rect?.left ?? 0), sy: event.clientY - (rect?.top ?? 0) };
  };

  /**
   * The point a click or the cursor stands for. Tools that connect (wire, label,
   * markers) catch pins and wire ends within half a grid step, so that a wire on a
   * millimetre grid still ends exactly on a pin (on 50 mil).
   */
  const pointFor = (world: Point): Point => {
    const current = live.current.view;
    const kind = live.current.tool.kind;
    const connects = kind === "wire" || kind === "label" || kind === "no_connect" || kind === "junction";
    if (!current || !connects) return snap(world, gridRef.current);
    return snapToConnection(current.sheet, current.symbols, world, gridRef.current, Math.max(gridRef.current, GRID) / 2);
  };

  const onPointerDown = (event: PointerEvent<HTMLCanvasElement>) => {
    const current = live.current.view;
    if (!current) return;
    event.currentTarget.setPointerCapture?.(event.pointerId);
    const { sx, sy } = position(event);
    const world = screenToWorld(camera.current, sx, sy);
    const snapped = pointFor(world);
    if (event.button === 1) {
      drag.current = { kind: "pan", sx, sy, ox: camera.current.ox, oy: camera.current.oy };
      return;
    }
    if (event.button === 2) {
      if (live.current.tool.kind === "select") {
        // Right click on a part not yet selected selects it, then the menu opens.
        const hit = hitTest(current.sheet, current.symbols, world, (5 / camera.current.scale) * GRID);
        if (hit !== null && !live.current.selection.has(hit)) {
          setSelection([hit]);
          live.current.selection = new Set([hit]);
        }
        setContextMenu({ x: event.clientX, y: event.clientY });
      } else if (routing.current.length >= 2) finishRoute();
      else cancel();
      return;
    }
    const currentTool = live.current.tool;
    const sheet = current.sheet.id;
    switch (currentTool.kind) {
      case "select": {
        // Reference and value are taken first: dragging one moves only the text.
        const text = event.shiftKey ? null : textAt(current.sheet.components, current.symbols, world, camera.current.scale);
        if (text) {
          const part = current.sheet.components.find((component) => component.id === text.id);
          if (part) {
            setSelection([text.id]);
            live.current.selection = new Set([text.id]);
            drag.current = { kind: "text", id: text.id, field: text.field, start: world, origin: text.anchor, part: part.at, moved: false };
            return;
          }
        }
        const tolerance = (5 / camera.current.scale) * GRID;
        const hit = hitTest(current.sheet, current.symbols, world, tolerance);
        if (hit === null) {
          if (!event.shiftKey) setSelection([]);
          drag.current = { kind: "box", start: world, additive: event.shiftKey };
          return;
        }
        const selected = live.current.selection;
        if (event.shiftKey) {
          const next = new Set(selected);
          if (next.has(hit)) next.delete(hit);
          else next.add(hit);
          setSelection(next);
        } else if (!selected.has(hit)) {
          setSelection([hit]);
          live.current.selection = new Set([hit]);
        }
        drag.current = { kind: "move", start: snapped, moved: false };
        return;
      }
      case "wire":
      case "bus": {
        const points = routing.current;
        const last = points[points.length - 1];
        if (!last) {
          routing.current = [snapped];
        } else {
          routing.current = [...points, ...route(last, snapped)];
          const endsOnSomething =
            currentTool.kind === "wire" &&
            routing.current.length >= 2 &&
            isConnectionPoint(current.sheet, current.symbols, snapped);
          if (endsOnSomething) finishRoute();
        }
        requestDraw();
        return;
      }
      case "label":
        setPrompt({ kind: "label", at: snapped });
        return;
      case "block":
        setPrompt({ kind: "block", at: snapped });
        return;
      case "no_connect":
        void run({ type: "add_no_connect", sheet, at: snapped });
        return;
      case "junction":
        void run({ type: "add_junction", sheet, at: snapped });
        return;
      case "snippet": {
        void placeSnippet(currentTool.file, snapped);
        return;
      }
      case "place": {
        // The package is looked up at the click, so a quick click never
        // places the part before its package is known.
        const { symbol, rotation, mirror, variant } = currentTool;
        const definition = symbolToPlace(current, symbol);
        const slot = definition ? nextSlot(current.parts, definition, currentTool.slot, currentTool.begun) : null;
        void footprintFor(symbol, variant ?? "")
          .then((footprint) => run({ type: "place_component", sheet, symbol, at: snapped, rotation, mirror, footprint, slot }))
          .then((result) => {
            // The next unit of the same part hangs at the pointer.
            const begun = result?.view.sheet.components.find((component) => component.id === result.created[0]);
            if (!begun?.unit) return;
            setToolState((now) => (now.kind === "place" && now.symbol === symbol ? { ...now, slot: null, begun: begun.reference } : now));
          });
        return;
      }
    }
  };

  const onPointerMove = (event: PointerEvent<HTMLCanvasElement>) => {
    const { sx, sy } = position(event);
    const world = screenToWorld(camera.current, sx, sy);
    const snapped = pointFor(world);
    cursor.current = snapped;
    if (coords.current) {
      const unit = display.current?.gridUnit ?? "mil";
      coords.current.textContent = t("grid.coords", {
        grid: formatGrid(gridRef.current, unit, i18n.language),
        x: formatLength(snapped.x, unit, i18n.language),
        y: formatLength(snapped.y, unit, i18n.language),
      });
    }
    // Number and name of the pin under the pointer, readable at any zoom.
    const current = live.current.view;
    const found =
      current && !drag.current
        ? pinAt(current.sheet.components, current.symbols, world, (6 / camera.current.scale) * GRID)
        : null;
    const tip = found
      ? { x: sx, y: sy, text: `${shownReference(found.component)} · ${found.pin.number}${found.pin.name && found.pin.name !== found.pin.number ? ` ${found.pin.name}` : ""}` }
      : null;
    setPinTip((shown) => (shown?.text === tip?.text && (!tip || (shown?.x === tip.x && shown?.y === tip.y)) ? shown : tip));
    const active = drag.current;
    if (active?.kind === "pan") {
      camera.current = {
        ...camera.current,
        ox: active.ox + sx - active.sx,
        oy: active.oy + sy - active.sy,
      };
    } else if (active?.kind === "text") {
      // Texts follow the pointer on a quarter of the grid.
      const quarter = GRID / 4;
      const at = {
        x: Math.round((active.origin.x + world.x - active.start.x) / quarter) * quarter,
        y: Math.round((active.origin.y + world.y - active.start.y) / quarter) * quarter,
      };
      if (at.x !== active.origin.x || at.y !== active.origin.y) active.moved = true;
      textDrag.current = active.moved ? { id: active.id, field: active.field, offset: { x: at.x - active.part.x, y: at.y - active.part.y } } : null;
    } else if (active?.kind === "move") {
      const delta = { x: snapped.x - active.start.x, y: snapped.y - active.start.y };
      if (delta.x !== 0 || delta.y !== 0) active.moved = true;
      moveDelta.current = active.moved ? delta : null;
    } else if (active?.kind === "box") {
      box.current = {
        minX: Math.min(active.start.x, world.x),
        minY: Math.min(active.start.y, world.y),
        maxX: Math.max(active.start.x, world.x),
        maxY: Math.max(active.start.y, world.y),
      };
    }
    requestDraw();
  };

  const onPointerUp = () => {
    const active = drag.current;
    drag.current = null;
    if (active?.kind === "text") {
      const moved = textDrag.current;
      textDrag.current = null;
      if (moved) void run({ type: "move_text", sheet: sheetId, id: moved.id, field: moved.field, offset: moved.offset });
    } else if (active?.kind === "move" && active.moved && moveDelta.current) {
      const delta = moveDelta.current;
      moveDelta.current = null;
      void run({ type: "move", sheet: sheetId, ids: selectedIds(), delta });
    } else if (active?.kind === "box" && box.current && live.current.view) {
      const found = elementsInRect(live.current.view.sheet, live.current.view.symbols, box.current);
      box.current = null;
      setSelection(active.additive ? [...live.current.selection, ...found] : found);
    }
    moveDelta.current = null;
    box.current = null;
    requestDraw();
  };

  const onDoubleClick = (event: { clientX: number; clientY: number }) => {
    const current = live.current.view;
    if (!current) return;
    const currentTool = live.current.tool;
    if (currentTool.kind === "wire" || currentTool.kind === "bus") {
      finishRoute();
      return;
    }
    if (currentTool.kind !== "select") return;
    const { sx, sy } = position(event);
    const tolerance = (5 / camera.current.scale) * GRID;
    const hit = hitTest(current.sheet, current.symbols, screenToWorld(camera.current, sx, sy), tolerance);
    const block = current.sheet.instances.find((instance) => instance.id === hit);
    if (block) void showSheet(block.sheet);
  };

  const onWheel = (event: WheelEvent<HTMLCanvasElement>) => {
    const { sx, sy } = position(event);
    camera.current = zoomAt(camera.current, sx, sy, event.deltaY < 0 ? 1.15 : 1 / 1.15);
    requestDraw();
  };

  // The net of a single selected wire or label is highlighted and named.
  useEffect(() => {
    const ids = [...selection];
    const only = ids[0];
    const current = live.current.view;
    if (ids.length !== 1 || only === undefined || !current) {
      setHighlight(null);
      return;
    }
    const isNetElement =
      current.sheet.wires.some((wire) => wire.id === only) ||
      current.sheet.labels.some((label) => label.id === only) ||
      current.sheet.components.some((component) => component.id === only && symbolOf(current.symbols, component)?.pins.length === 1);
    if (!isNetElement) {
      setHighlight(null);
      return;
    }
    let stale = false;
    backend.schematic
      .netOf(current.sheet.id, only)
      .then((net) => {
        if (!stale) setHighlight(net);
      })
      .catch(onError);
    return () => {
      stale = true;
    };
  }, [selection, onError]);

  const runErc = useCallback(async () => {
    try {
      setViolations(await backend.schematic.erc());
      setErcStale(false);
      setSideTab("erc");
    } catch (error) {
      onError(error);
    }
  }, [onError]);

  const goToViolation = useCallback(
    async (violation: Violation) => {
      if (violation.sheet !== live.current.view?.sheet.id) await showSheet(violation.sheet);
      const { width, height } = size.current;
      const scale = Math.max(camera.current.scale, 14);
      camera.current = {
        scale,
        ox: width / 2 - (violation.at.x / GRID) * scale,
        oy: height / 2 - (violation.at.y / GRID) * scale,
      };
      setSelection(violation.elements);
      requestDraw();
    },
    [requestDraw, setSelection, showSheet],
  );

  // Parts come with their own package; the footprint is chosen on the board.
  const pickPart = useCallback((symbol: string) => setTool({ kind: "place", symbol, rotation: 0, mirror: false, variant: "" }), [setTool]);

  const allSymbols = useMemo(() => {
    const known = new Set(library.map((symbol) => symbol.id));
    const own = Object.values(view?.symbols ?? {}).filter((symbol) => !known.has(symbol.id));
    return [...library, ...own];
  }, [library, view?.symbols]);

  // The check list asks to show a place in the schematic.
  const focusSeen = useRef(0);
  useEffect(() => {
    const focus = props.focus;
    if (!focus || !view || focus.seq === focusSeen.current || focus.target.view !== "schematic") return;
    focusSeen.current = focus.seq;
    const { sheet, at, elements } = focus.target;
    void goToViolation({ code: "", severity: "warning", params: {}, sheet, at, elements });
  }, [props.focus, view, goToViolation]);

  if (!view) return <div className="editor" />;

  const newSheetName = () => {
    for (let n = view.sheets.length + 1; ; n++) {
      const name = t("schematic.defaultSheetName", { n });
      if (!view.sheets.some((sheet) => sheet.name === name)) return name;
    }
  };

  // For a part in units: what the next click places, and what else it could.
  const placeable = tool.kind === "place" && sourcesRead >= 0 ? symbolToPlace(view, tool.symbol) : undefined;
  const unitChoice = (() => {
    if (tool.kind !== "place" || !placeable) return null;
    const next = nextSlot(view.parts, placeable, tool.slot, tool.begun);
    if (!next) return null;
    const fresh = (placeable.units ?? []).map((unit) => ({ reference: "", unit: unit.name }));
    const slots = [...freeSlots(view.parts, placeable), ...fresh];
    return { slots, index: slots.findIndex((slot) => sameSlot(slot, next)), name: placeable.name };
  })();

  const toolActive = (kind: Tool["kind"]) => tool.kind === kind;
  const hasSelection = selection.size > 0;
  // The one part selected, for editing its symbol or footprint as one's own.
  const onlyPart = (() => {
    if (selection.size !== 1 || !view) return null;
    const [id] = [...selection];
    const part = view.sheet.components.find((component) => component.id === id);
    if (!part || view.symbols[part.symbol]?.kind !== "part") return null;
    const footprint = part.footprint ?? view.symbols[part.symbol]?.part.footprint ?? null;
    return { symbol: part.symbol, footprint };
  })();
  const editOwn = (kind: "symbol" | "footprint", id: string) => {
    setContextMenu(null);
    props.onEditOwn?.(kind, id);
  };

  return (
    <div className="editor">
      <LibraryPanel
        symbols={allSymbols}
        activeSymbol={tool.kind === "place" ? tool.symbol : null}
        onPick={pickPart}
      />
      <div className="editor-main">
        <div className="editor-toolbar" role="toolbar" aria-label={t("schematic.toolbar")}>
          <IconTool label={t("schematic.tool.select")} shortcut="S" icon={icons.pointer} active={toolActive("select")} onClick={() => setTool({ kind: "select" })} />
          <IconTool label={t("schematic.tool.wire")} shortcut="W" icon={icons.wire} active={toolActive("wire")} onClick={() => setTool({ kind: "wire" })} />
          <IconTool label={t("schematic.tool.bus")} shortcut="B" icon={icons.bus} active={toolActive("bus")} onClick={() => setTool({ kind: "bus" })} />
          <IconTool label={t("schematic.tool.label")} shortcut="L" icon={icons.label} active={toolActive("label")} onClick={() => setTool({ kind: "label" })} />
          <IconTool label={t("schematic.tool.noConnect")} shortcut="Q" icon={icons.noConnect} active={toolActive("no_connect")} onClick={() => setTool({ kind: "no_connect" })} />
          <IconTool label={t("schematic.tool.junction")} shortcut="J" icon={icons.junction} active={toolActive("junction")} onClick={() => setTool({ kind: "junction" })} />
          <IconTool label={t("schematic.tool.block")} icon={icons.block} active={toolActive("block")} onClick={() => setTool({ kind: "block" })} />
          <span className="tool-separator" />
          <IconTool label={t("schematic.undo")} shortcut="Ctrl+Z" icon={icons.undo} disabled={!view.can_undo} onClick={() => void restore("undo")} />
          <IconTool label={t("schematic.redo")} shortcut="Ctrl+Y" icon={icons.redo} disabled={!view.can_redo} onClick={() => void restore("redo")} />
          <span className="tool-separator" />
          <IconTool label={t("schematic.rotate")} shortcut="R" icon={icons.rotate} disabled={!hasSelection && tool.kind !== "place"} onClick={() => transformSelection("rotate")} />
          <IconTool label={t("schematic.mirror")} shortcut="M" icon={icons.mirror} disabled={!hasSelection && tool.kind !== "place"} onClick={() => transformSelection("mirror")} />
          <IconTool label={t("schematic.delete")} shortcut="Del" icon={icons.trash} disabled={!hasSelection} onClick={deleteSelection} />
          <span className="tool-separator" />
          <IconTool label={t("schematic.annotate")} icon={icons.annotate} onClick={() => void run({ type: "annotate" })} />
          <IconTool label={t("schematic.fit")} shortcut="F" icon={icons.fit} onClick={fit} />
          <button type="button" className="erc-run" onClick={() => void runErc()}>
            {t("schematic.runErc")}
          </button>
        </div>
        {outputNotice && (
          <p className="editor-notice" role="status" data-testid="output-notice">
            {outputNotice}
            <button type="button" className="link-button" onClick={() => setOutputNotice(null)}>
              {t("frame.output.dismiss")}
            </button>
          </p>
        )}
        <canvas
          ref={canvasRef}
          className="editor-canvas"
          aria-label={t("schematic.canvas")}
          onPointerDown={onPointerDown}
          onPointerMove={onPointerMove}
          onPointerUp={onPointerUp}
          onPointerLeave={() => {
            cursor.current = null;
            setPinTip(null);
            requestDraw();
          }}
          onDoubleClick={onDoubleClick}
          onWheel={onWheel}
          onContextMenu={(event) => event.preventDefault()}
        />
        {isEmptySheet(view.sheet) && (
          <p className="canvas-hint" data-testid="canvas-hint">
            {t("schematic.emptyHint")}
          </p>
        )}
        {unitChoice && (
          <label className="editor-notice unit-choice" data-testid="unit-choice">
            {t("schematic.units.placing", { name: unitChoice.name })}
            <select
              value={unitChoice.index}
              onChange={(event) => {
                const slot = unitChoice.slots[Number(event.target.value)] ?? null;
                setToolState((now) => (now.kind === "place" ? { ...now, slot } : now));
                event.target.blur();
              }}
            >
              {unitChoice.slots.map((slot, index) => (
                <option key={index} value={index}>
                  {slot.reference ? unitReference(slot.reference, slot.unit) : t("schematic.units.newPart", { unit: slot.unit })}
                </option>
              ))}
            </select>
            <span className="muted">{t("schematic.units.placingHint")}</span>
          </label>
        )}
        {tool.kind === "snippet" && (
          <p className="editor-notice snippet-hint" role="status" data-testid="snippet-hint">
            {t("snippet.placeHint", { name: tool.snippet.name })}
          </p>
        )}
        {contextMenu && (
          <div className="context-menu" role="menu" aria-label={t("snippet.contextMenu")} style={{ left: contextMenu.x, top: contextMenu.y }}>
            <button type="button" role="menuitem" disabled={!hasSelection} onClick={openSnippetSave}>
              {t("menu.snippetSave")}
            </button>
            <button type="button" role="menuitem" onClick={openSnippetPanel}>
              {t("menu.snippetInsert")}
            </button>
            {props.onEditOwn && onlyPart && (
              <>
                <button type="button" role="menuitem" data-testid="edit-own-symbol" onClick={() => editOwn("symbol", onlyPart.symbol)}>
                  {t(onlyPart.symbol.startsWith("own:") ? "adopt.editSymbol" : "adopt.ownSymbol")}
                </button>
                <button
                  type="button"
                  role="menuitem"
                  data-testid="edit-own-footprint"
                  disabled={!onlyPart.footprint}
                  onClick={() => onlyPart.footprint && editOwn("footprint", onlyPart.footprint)}
                >
                  {t(onlyPart.footprint?.startsWith("own:") ? "adopt.editFootprint" : "adopt.ownFootprint")}
                </button>
              </>
            )}
          </div>
        )}
        {pinTip && (
          <span className="pin-tip" role="tooltip" data-testid="pin-tip" style={{ left: pinTip.x + 14, top: pinTip.y + 14 }}>
            {pinTip.text}
          </span>
        )}
        <div className="sheet-tabs" role="tablist" aria-label={t("schematic.sheets")}>
          {view.sheets.map((sheet) => (
            <span key={sheet.id} className={`sheet-tab${sheet.id === view.sheet.id ? " sheet-tab-active" : ""}`}>
              <button
                type="button"
                role="tab"
                aria-selected={sheet.id === view.sheet.id}
                onClick={() => void showSheet(sheet.id)}
                onDoubleClick={() => setPrompt({ kind: "rename_sheet", sheet: sheet.id, name: sheet.name })}
                title={t("schematic.sheetHint")}
              >
                {"· ".repeat(sheet.depth)}
                {sheet.name}
              </button>
              {sheet.parent === null && view.sheets.filter((s) => s.parent === null).length > 1 && (
                <button
                  type="button"
                  className="sheet-close"
                  aria-label={t("schematic.deleteSheet", { name: sheet.name })}
                  title={t("schematic.deleteSheet", { name: sheet.name })}
                  onClick={() => {
                    void run({ type: "delete_sheet", sheet: sheet.id });
                  }}
                >
                  {icons.close}
                </button>
              )}
            </span>
          ))}
          <IconTool label={t("schematic.addSheet")} icon={icons.plus} onClick={() => setPrompt({ kind: "add_sheet" })} />
          <span className="editor-coords" ref={coords} data-testid="schematic-coords" role="status" aria-live="off" />
        </div>
      </div>
      <SidePanel
        tab={sideTab}
        onTab={setSideTab}
        view={view}
        selection={selection}
        highlight={highlight}
        violations={violations}
        ercStale={ercStale}
        netlistRevision={netlistRevision}
        onRunErc={() => void runErc()}
        onViolation={(violation) => void goToViolation(violation)}
        onCommand={(command) => void run(command)}
        onPlaceUnit={(symbol, slot) => setTool({ kind: "place", symbol, rotation: 0, mirror: false, variant: "", slot, begun: slot.reference })}
        onError={onError}
      />

      {snippetPanel && <SnippetPanel onChoose={chooseSnippet} onClose={() => setSnippetPanel(false)} onError={onError} />}
      {snippetSave && <SnippetSaveDialog count={selection.size} onCancel={() => setSnippetSave(false)} onSave={saveSnippet} />}
      {prompt?.kind === "label" && (
        <LabelDialog
          onCancel={() => setPrompt(null)}
          onConfirm={(name: string, kind: LabelKind) => {
            setPrompt(null);
            void run({ type: "add_label", sheet: sheetId, at: prompt.at, name, kind });
          }}
        />
      )}
      {prompt?.kind === "block" && (
        <TextPromptDialog
          title={t("schematic.newBlock")}
          label={t("schematic.sheetName")}
          initial={newSheetName()}
          onCancel={() => setPrompt(null)}
          onConfirm={(name) => {
            setPrompt(null);
            setTool({ kind: "select" });
            void run({ type: "add_block", sheet: sheetId, at: prompt.at, name });
          }}
        />
      )}
      {prompt?.kind === "add_sheet" && (
        <TextPromptDialog
          title={t("schematic.addSheet")}
          label={t("schematic.sheetName")}
          initial={newSheetName()}
          onCancel={() => setPrompt(null)}
          onConfirm={(name) => {
            setPrompt(null);
            void run({ type: "add_sheet", name }).then((result) => {
              const created = result?.created[0];
              if (created !== undefined) void showSheet(created);
            });
          }}
        />
      )}
      {prompt?.kind === "rename_sheet" && (
        <TextPromptDialog
          title={t("schematic.renameSheet")}
          label={t("schematic.sheetName")}
          initial={prompt.name}
          onCancel={() => setPrompt(null)}
          onConfirm={(name) => {
            setPrompt(null);
            void run({ type: "rename_sheet", sheet: prompt.sheet, name });
          }}
        />
      )}
      {frameOpen && (
        <FrameDialog
          sheet={{ id: view.sheet.id, name: view.sheets.find((entry) => entry.id === view.sheet.id)?.name ?? "", format: view.sheet.format ?? null }}
          onApply={applyFrame}
          onClose={() => setFrameOpen(false)}
        />
      )}
    </div>
  );
}
