import { IconTool } from "../components/IconTool";
import { arcRadius, Corner, CORNERS, CURRENT_TABLE, currentFor, Rise, RISES, routeCorner } from "./traces";
import { copperLayerOf, DRAW_COLORS, DRAW_LAYERS, DrawKind, Drawing, drawKindsFor, DrawLayer, drawingArea, hitDrawing, isBottom, isCopperDraw, needsArea } from "./drawings";
import { pickElement } from "./pick";
import { MouseEvent, PointerEvent, useCallback, useEffect, useRef, useState, WheelEvent } from "react";
import { useTranslation } from "react-i18next";
import { backend, EditorView, FabExport, FabPackage } from "../api/backend";
import { crosshairShown, formatGrid, GRID_CHOICES } from "../components/grid";
import { icons } from "../components/icons";
import {
  BOX_KINDS,
  copperAt,
  ElementKind,
  elementsInBox,
  kindOf,
  footprintShown,
  hiddenIds,
  fitBoard,
  MM,
  PcbCamera,
  rectangle,
  screenToBoard,
  snapTo,
  zoomCamera,
} from "./geometry";
import { outlineAround } from "./outlines";
import { describeDeviation } from "./deviations";
import { ExportDialog, GraphicDialog, rememberPackage, OutlineDialog, RouterProgressDialog, SyncDialog, TextDialog, ZoneDialog } from "./PcbDialogs";
import { PcbSidePanel } from "./PcbSidePanel";
import { drawBoard, layerColor, PcbOverlay } from "./render";
import { referenceAt } from "./texts";
import { DrcViolation, PcbCommand, PcbView, Point, RouteProposal, RouteResult, SyncReport } from "./types";
import { RouterProposals } from "./RouterProposals";
import { ReadinessDialog } from "../readiness/ReadinessDialog";
import { GerberViewer } from "../gerber/GerberViewer";
import { FocusRequest, FocusTarget, overall, ReadinessReport } from "../readiness/types";

type Tool = "select" | "route" | "via" | "outline" | "rect" | "zone" | "draw";

type Drag =
  | { kind: "pan"; sx: number; sy: number; ox: number; oy: number }
  | { kind: "move"; start: Point; moved: boolean }
  | { kind: "box"; start: Point; additive: boolean }
  | { kind: "rect"; start: Point; end: Point }
  /** The reference of a part: `origin` is its anchor when the drag began. */
  | { kind: "reference"; id: number; start: Point; origin: Point; part: Point; moved: boolean };


/** Parts with numbered pads; mounting holes belong to the board alone. */
function electricalParts(view: PcbView): number {
  const numbered = new Set(view.board.pads.filter((pad) => pad.number !== "").map((pad) => pad.instance));
  return view.board.footprints.filter((footprint) => numbered.has(footprint.id)).length;
}

export function PcbEditor(props: {
  active: boolean;
  onDirty: (dirty: boolean) => void;
  onError: (error: unknown) => void;
  /** Raised by the menu to start the manufacturing export. */
  exportRequest?: number;
  /** Raised by Bearbeiten → Grafik einfügen. */
  graphicRequest?: number;
  /** A place to show, from the check list. */
  focus?: FocusRequest | null;
  /** A place in the schematic was chosen in the check list. */
  onJump?: (target: FocusTarget) => void;
  /** Grid and crosshair from the settings. */
  display?: EditorView;
  /** The grid was changed here and stored in the settings. */
  onSettingsChanged?: () => void;
  /** Opens a footprint in the footprint editor as one's own copy the project then uses. */
  onEditOwn?: (footprint: string) => void;
}) {
  const { active, onDirty, onError } = props;
  const { t, i18n } = useTranslation();
  const [view, setView] = useState<PcbView | null>(null);
  const [tool, setToolState] = useState<Tool>("select");
  const [activeLayer, setActiveLayer] = useState(0);
  const [hidden, setHidden] = useState<ReadonlySet<number>>(new Set());
  const [grid, setGridState] = useState(props.display?.grid ?? 500_000);
  const storedGrid = props.display?.grid;
  useEffect(() => {
    if (storedGrid) setGridState(storedGrid);
  }, [storedGrid]);
  const display = useRef(props.display);
  display.current = props.display;
  // The grid chosen here is the grid of the settings too.
  const setGrid = (value: number) => {
    setGridState(value);
    backend
      .setSetting("pcb_grid", String(value))
      .then(() => props.onSettingsChanged?.())
      .catch(onError);
  };
  const gridUnit = props.display?.gridUnit ?? "mm";
  const gridChoices = GRID_CHOICES.pcb[gridUnit].includes(grid) ? GRID_CHOICES.pcb[gridUnit] : [...GRID_CHOICES.pcb[gridUnit], grid].sort((a, b) => b - a);
  const [selection, setSelectionState] = useState<ReadonlySet<number>>(new Set());
  // What a selection box takes; copper zones only once ticked (decided 14.12.2026).
  const [boxKinds, setBoxKinds] = useState<ReadonlySet<ElementKind>>(BOX_KINDS);
  // The last box, while the selection comes from it: ticking a kind takes its elements from there.
  const [lastBox, setLastBox] = useState<{ min: Point; max: Point } | null>(null);
  const [violations, setViolations] = useState<DrcViolation[] | null>(null);
  const [drcStale, setDrcStale] = useState(false);
  const [sideTab, setSideTab] = useState<"properties" | "drc" | "rules">("properties");
  const [syncReport, setSyncReport] = useState<SyncReport | null>(null);
  const [zonePoints, setZonePoints] = useState<Point[] | null>(null);
  const [exporting, setExporting] = useState<"format" | FabExport | null>(null);
  const [routerProgress, setRouterProgress] = useState<{ done: number; total: number } | null>(null);
  const [proposals, setProposals] = useState<RouteProposal[] | null>(null);
  const [chosen, setChosen] = useState(0);
  // The chosen proposal is drawn on the board.
  const proposal: RouteResult | null = proposals?.[chosen]?.result ?? null;
  const [outlineDialog, setOutlineDialog] = useState(false);
  const [showDimensions, setShowDimensions] = useState(true);
  const [realistic, setRealistic] = useState(false);
  // Width of new tracks; null follows the rule of the board.
  const [trackWidth, setTrackWidth] = useState<number | null>(null);
  const [rise, setRise] = useState<Rise>(20);
  const [corner, setCorner] = useState<Corner>("45");
  // The non-copper layer being drawn on, and how.
  const [drawLayer, setDrawLayer] = useState<DrawLayer | null>(null);
  const [hiddenDraw, setHiddenDraw] = useState<ReadonlySet<DrawLayer>>(new Set());
  const [drawKind, setDrawKind] = useState<DrawKind>("line");
  const [drawWidth, setDrawWidth] = useState(150_000);
  const [drawFilled, setDrawFilled] = useState(false);
  const [textAt, setTextAt] = useState<Point | null>(null);
  const [editing, setEditing] = useState<Drawing | null>(null);
  const [graphicDialog, setGraphicDialog] = useState(false);
  // A graphic from an SVG file, hanging at the cursor until it is placed.
  const placing = useRef<{ layer: DrawLayer; shapes: Point[][][]; maskOpen: boolean } | null>(null);

  const canvasRef = useRef<HTMLCanvasElement>(null);
  const size = useRef({ width: 800, height: 600 });
  const camera = useRef<PcbCamera>({ ox: 400, oy: 300, scale: 10 });
  const fitted = useRef(false);
  const sized = useRef(false);
  const drag = useRef<Drag | null>(null);
  const moveDelta = useRef<Point | null>(null);
  const referenceDrag = useRef<{ id: number; offset: Point } | null>(null);
  const box = useRef<{ min: Point; max: Point } | null>(null);
  const cursor = useRef<Point | null>(null);
  const rawCursor = useRef<Point | null>(null);
  // Track being routed: placed segments per layer change are sent at once.
  const routing = useRef<{ net: string; layer: number; points: Point[] } | null>(null);
  const polygon = useRef<Point[]>([]);
  const frame = useRef<number | null>(null);
  const routerRunning = useRef(false);

  const visible = (count: number) =>
    new Set([...Array(count).keys()].filter((layer) => !hidden.has(layer)));

  const lengthFormat = new Intl.NumberFormat(i18n.language, { minimumFractionDigits: 1, maximumFractionDigits: 2 });
  const mmText = (nm: number) => t("pcb.mmValue", { value: lengthFormat.format(nm / MM) });
  const width = trackWidth ?? view?.board.rules.track_width ?? 0;
  // Copper drawings also go with their copper layer.
  const copperCount = view?.board.copper_layers ?? 2;
  const drawShown = new Set(
    DRAW_LAYERS.filter((layer) => {
      if (hiddenDraw.has(layer) || (isBottom(layer) && copperCount < 2)) return false;
      const copper = copperLayerOf(layer, copperCount);
      return copper === null || !hidden.has(copper);
    }),
  );
  const draws = { drawLayer, drawKind, drawWidth, drawFilled, drawShown };
  const live = useRef({ view, tool, selection, violations, activeLayer, hidden, grid, proposal, showDimensions, realistic, mmText, width, corner, ...draws });
  live.current = { view, tool, selection, violations, activeLayer, hidden, grid, proposal, showDimensions, realistic, mmText, width, corner, ...draws };

  const draw = useCallback(() => {
    frame.current = null;
    const canvas = canvasRef.current;
    const ctx = canvas?.getContext("2d", { alpha: false });
    const state = live.current;
    if (!ctx || !state.view) return;
    const board = state.view.board;
    const route = routing.current;
    const last = route?.points[route.points.length - 1];
    // Shape being drawn, with its size next to the cursor.
    const dragged = drag.current?.kind === "rect" ? drag.current : null;
    const circle = dragged && state.tool === "draw" && state.drawKind === "circle";
    const radius = dragged ? Math.round(Math.hypot(dragged.end.x - dragged.start.x, dragged.end.y - dragged.start.y)) : 0;
    const rect = dragged
      ? circle
        ? radius > 0
          ? drawingArea({ kind: "circle", center: dragged.start, radius })
          : null
        : rectangle(dragged.start, dragged.end)
      : null;
    const drawn = polygon.current;
    const corner = drawn[drawn.length - 1];
    const labels: { at: Point; text: string }[] = [];
    if (rect && dragged && circle) {
      labels.push({ at: dragged.end, text: `r ${state.mmText(radius)}` });
    } else if (rect && dragged) {
      const [a, , c] = rect as [Point, Point, Point, Point];
      labels.push({ at: dragged.end, text: `${state.mmText(c.x - a.x)} × ${state.mmText(c.y - a.y)}` });
    } else if (corner && cursor.current) {
      const length = Math.hypot(cursor.current.x - corner.x, cursor.current.y - corner.y);
      if (length > 0) labels.push({ at: cursor.current, text: state.mmText(length) });
    }
    const outline = board.outline;
    const dimensions =
      state.showDimensions && outline.length >= 3
        ? (() => {
            const xs = outline.map((p) => p.x);
            const ys = outline.map((p) => p.y);
            const min = { x: Math.min(...xs), y: Math.min(...ys) };
            const max = { x: Math.max(...xs), y: Math.max(...ys) };
            return { min, max, width: state.mmText(max.x - min.x), height: state.mmText(max.y - min.y) };
          })()
        : null;
    const overlay: PcbOverlay = {
      selection: state.selection,
      visible: new Set(
        [...Array(board.copper_layers).keys()].filter((layer) => !state.hidden.has(layer)),
      ),
      activeLayer: state.activeLayer,
      violations: state.violations ?? [],
      moveDelta: moveDelta.current,
      referenceDrag: referenceDrag.current,
      routing:
        route && last
          ? {
              layer: route.layer,
              width: state.width,
              points: [...route.points, ...(cursor.current ? routeCorner(last, cursor.current, state.corner, arcRadius(state.width)) : [])],
            }
          : null,
      polygon: rect
        ? [...rect, rect[0] as Point]
        : drawn.length
          ? [...drawn, ...(cursor.current ? [cursor.current] : [])]
          : null,
      labels,
      dimensions,
      realistic: state.realistic,
      box: box.current,
      // The chosen cross always or only while drawing (setting `pcb_crosshair_always`),
      // otherwise the small pointer cross.
      cursor: cursor.current,
      crosshair: crosshairShown(display.current?.crosshair ?? "small", display.current?.crosshairAlways !== false, state.tool !== "select"),
      grid: state.grid,
      proposal: state.proposal,
      drawLayers: state.drawShown,
      placing: placing.current,
    };
    drawBoard(ctx, size.current.width, size.current.height, window.devicePixelRatio || 1, camera.current, board, overlay);
    // The view as drawn, for the end-to-end tests that point at board positions.
    if (canvas) canvas.dataset.camera = JSON.stringify(camera.current);
  }, []);

  const requestDraw = useCallback(() => {
    if (frame.current === null) frame.current = requestAnimationFrame(draw);
  }, [draw]);

  useEffect(requestDraw, [view, tool, selection, violations, activeLayer, hidden, hiddenDraw, drawLayer, drawKind, proposal, showDimensions, realistic, trackWidth, corner, i18n.language, grid, props.display, requestDraw]);

  useEffect(() => {
    // Events can arrive after the router has returned; those are ignored.
    const pending = backend.pcb.onRouteProgress((done, total) => {
      if (routerRunning.current) setRouterProgress({ done, total });
    });
    return () => {
      void pending.then((unlisten) => unlisten());
    };
  }, []);

  const adopt = useCallback(
    (next: PcbView) => {
      setView(next);
      onDirty(next.dirty);
    },
    [onDirty],
  );

  const fit = useCallback(() => {
    const current = live.current.view;
    if (!current) return;
    camera.current = fitBoard(current.board, size.current.width, size.current.height);
    requestDraw();
  }, [requestDraw]);

  const fitOnce = useCallback(() => {
    if (!fitted.current && live.current.view && sized.current) {
      fitted.current = true;
      fit();
    }
  }, [fit]);

  useEffect(() => {
    backend.pcb.view().then(setView).catch(onError);
  }, [onError]);

  useEffect(fitOnce, [view, fitOnce]);

  const hasView = view !== null;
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
  }, [draw, fitOnce, hasView]);

  const setSelection = useCallback((ids: Iterable<number>) => {
    const next = new Set(ids);
    live.current.selection = next;
    setSelectionState(next);
  }, []);

  // Switching a layer off drops its elements from the selection, so deleting
  // the selection never removes what cannot be seen.
  useEffect(() => {
    const board = live.current.view?.board;
    if (!board) return;
    const gone = hiddenIds(board, { copper: visible(board.copper_layers), draw: live.current.drawShown });
    const kept = [...live.current.selection].filter((id) => !gone.has(id));
    if (kept.length !== live.current.selection.size) setSelection(kept);
  }, [hidden, hiddenDraw, setSelection]);

  const run = useCallback(
    async (command: PcbCommand) => {
      try {
        const result = await backend.pcb.apply(command);
        adopt(result.view);
        setDrcStale(true);
        return result;
      } catch (error) {
        onError(error);
        return null;
      }
    },
    [adopt, onError],
  );

  const setTool = useCallback(
    (next: Tool) => {
      routing.current = null;
      polygon.current = [];
      setToolState(next);
      setSelection([]);
    },
    [setSelection],
  );

  const restore = useCallback(
    async (which: "undo" | "redo") => {
      try {
        adopt(await (which === "undo" ? backend.pcb.undo() : backend.pcb.redo()));
        setSelection([]);
        setDrcStale(true);
      } catch (error) {
        onError(error);
      }
    },
    [adopt, onError, setSelection],
  );

  const sync = useCallback(async () => {
    try {
      const result = await backend.pcb.sync();
      adopt(result.view);
      setSyncReport(result.report);
      // New parts go beside the board: show all of them.
      if (result.report.added.length > 0) {
        live.current.view = result.view;
        fit();
      }
      setDrcStale(true);
    } catch (error) {
      onError(error);
    }
  }, [adopt, fit, onError]);

  const runDrc = useCallback(async () => {
    try {
      setViolations(await backend.pcb.drc());
      setDrcStale(false);
      setSideTab("drc");
    } catch (error) {
      onError(error);
    }
  }, [onError]);

  const exportFiles = useCallback(
    async (pack: FabPackage) => {
      try {
        rememberPackage(pack);
        const directory = await backend.pickDirectory();
        if (!directory) {
          setExporting(null);
          return;
        }
        setExporting(await backend.pcb.export(directory, pack));
      } catch (error) {
        setExporting(null);
        onError(error);
      }
    },
    [onError],
  );

  // Before the export the check list runs; it is shown unless every line is green.
  const [readiness, setReadiness] = useState<ReadinessReport | null>(null);
  // The Gerber view, opened from the export; it returns to where it came from.
  const [gerber, setGerber] = useState<"readiness" | "format" | null>(null);
  const closeGerber = useCallback(() => setGerber(null), []);
  const checkReadiness = useCallback(async () => {
    const report = await backend.pcb.readiness();
    setViolations(report.checks.flatMap((check) => check.findings.flatMap((finding) => (finding.source === "drc" ? [finding.detail] : []))));
    setDrcStale(false);
    return report;
  }, []);

  const startExport = useCallback(async () => {
    try {
      const report = await checkReadiness();
      if (overall(report) === "ok") setExporting("format");
      else setReadiness(report);
    } catch (error) {
      onError(error);
    }
  }, [checkReadiness, onError]);

  // The menu asks for an export.
  const exportAsked = useRef(props.exportRequest ?? 0);
  useEffect(() => {
    if ((props.exportRequest ?? 0) === exportAsked.current) return;
    exportAsked.current = props.exportRequest ?? 0;
    void startExport();
  }, [props.exportRequest, startExport]);

  // The menu asks for a graphic.
  const graphicAsked = useRef(props.graphicRequest ?? 0);
  useEffect(() => {
    if ((props.graphicRequest ?? 0) === graphicAsked.current) return;
    graphicAsked.current = props.graphicRequest ?? 0;
    setGraphicDialog(true);
  }, [props.graphicRequest]);

  const startRouter = useCallback(async () => {
    setProposals(null);
    setChosen(0);
    routerRunning.current = true;
    setRouterProgress({ done: 0, total: live.current.view?.board.airwires.length ?? 0 });
    try {
      setProposals(await backend.pcb.routeStart());
    } catch (error) {
      onError(error);
    } finally {
      routerRunning.current = false;
      setRouterProgress(null);
    }
  }, [onError]);

  const acceptProposal = useCallback(
    async (index: number) => {
      setProposals(null);
      try {
        adopt((await backend.pcb.routeAccept(index)).view);
        setDrcStale(true);
      } catch (error) {
        onError(error);
      }
    },
    [adopt, onError],
  );

  const discardProposal = useCallback(() => {
    setProposals(null);
    backend.pcb.routeDiscard().catch(onError);
  }, [onError]);

  const finishRoute = useCallback(() => {
    routing.current = null;
    requestDraw();
  }, [requestDraw]);

  /** Sends the placed part of a route and continues from its end. */
  const commitRoute = useCallback(async () => {
    const route = routing.current;
    const board = live.current.view?.board;
    if (!route || !board || route.points.length < 2) return;
    const end = route.points[route.points.length - 1] as Point;
    await run({
      type: "add_tracks",
      net: route.net,
      layer: route.layer,
      points: route.points,
      width: live.current.width,
    });
    if (routing.current === route) route.points = [end];
  }, [run]);

  /** Places a via at the end of the route and goes on to the next layer. */
  const switchLayerWithVia = useCallback(async () => {
    const route = routing.current;
    const board = live.current.view?.board;
    if (!route || !board || board.copper_layers < 2) return;
    await commitRoute();
    const end = route.points[route.points.length - 1] as Point;
    await run({ type: "add_via", net: route.net, at: end });
    route.layer = (route.layer + 1) % board.copper_layers;
    setActiveLayer(route.layer);
    requestDraw();
  }, [commitRoute, requestDraw, run]);

  const closePolygon = useCallback(() => {
    const points = polygon.current;
    polygon.current = [];
    const currentTool = live.current.tool;
    const layer = live.current.drawLayer;
    if (currentTool === "draw" && layer) {
      const kind = live.current.drawKind;
      const shape = kind === "line" && points.length >= 2 ? { kind, points } : kind === "polygon" && points.length >= 3 ? { kind, points } : null;
      if (shape) void run({ type: "add_drawing", layer, shape, width: live.current.drawWidth, filled: live.current.drawFilled });
    } else if (points.length >= 3) {
      if (currentTool === "outline") {
        void run({ type: "set_outline", points });
        setTool("select");
      } else if (currentTool === "zone") {
        setZonePoints(points);
      }
    }
    requestDraw();
  }, [requestDraw, run, setTool]);

  const cancel = useCallback(() => {
    if (placing.current) {
      placing.current = null;
      requestDraw();
    } else if (routing.current) {
      finishRoute();
    } else if (polygon.current.length) {
      polygon.current = [];
      requestDraw();
    } else if (live.current.tool !== "select") {
      setTool("select");
    } else {
      setSelection([]);
    }
  }, [finishRoute, requestDraw, setSelection, setTool]);

  const selectedIds = () => [...live.current.selection];

  // The text tool: text on the silkscreen layer being drawn on, else the top one.
  const startText = useCallback(() => {
    const current = live.current.drawLayer;
    setDrawLayer(current && !needsArea(current) ? current : "silk_top");
    setDrawKind("text");
    setTool("draw");
  }, [setTool]);

  const loadGraphic = async (path: string, layer: DrawLayer, width: number, maskOpen: boolean) => {
    setGraphicDialog(false);
    try {
      placing.current = { layer, shapes: await backend.pcb.graphicFromSvg(path, width), maskOpen };
      setHiddenDraw((hiddenNow) => {
        const next = new Set(hiddenNow);
        next.delete(layer);
        return next;
      });
      const copper = copperLayerOf(layer, live.current.view?.board.copper_layers ?? 2);
      if (copper !== null) {
        setHidden((hiddenNow) => {
          const next = new Set(hiddenNow);
          next.delete(copper);
          return next;
        });
      }
      requestDraw();
    } catch (error) {
      onError(error);
    }
  };

  // Keyboard.
  const dialogOpen =
    syncReport !== null || zonePoints !== null || textAt !== null || editing !== null || exporting !== null || readiness !== null || gerber !== null || routerProgress !== null || outlineDialog || graphicDialog;
  useEffect(() => {
    if (!active || dialogOpen) return;
    const onKey = (event: KeyboardEvent) => {
      const target = event.target as HTMLElement | null;
      if (target && ["INPUT", "TEXTAREA", "SELECT"].includes(target.tagName)) return;
      const key = event.key.toLowerCase();
      if (event.ctrlKey || event.metaKey) {
        if (key === "z" && event.shiftKey) void restore("redo");
        else if (key === "z") void restore("undo");
        else if (key === "y") void restore("redo");
        else return;
        event.preventDefault();
        return;
      }
      if (key === "escape") cancel();
      else if (key === "enter") closePolygon();
      else if (key === "r" && selectedIds().length) void run({ type: "rotate", ids: selectedIds() });
      else if (key === "f" && selectedIds().length) void run({ type: "flip", ids: selectedIds() });
      else if (key === "delete" || key === "backspace") {
        if (selectedIds().length) {
          void run({ type: "delete", ids: selectedIds() });
          setSelection([]);
        }
      } else if (key === "x") setTool("route");
      else if (key === "/") {
        setCorner((current) => CORNERS[(CORNERS.indexOf(current) + 1) % CORNERS.length] as Corner);
        requestDraw();
      }
      else if (key === "v") {
        if (routing.current) void switchLayerWithVia();
        else setTool("via");
      } else if (key === "s") setTool("select");
      else if (key === "t") startText();
      else if (key === "home") fit();
      else return;
      event.preventDefault();
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [active, cancel, closePolygon, dialogOpen, fit, requestDraw, restore, run, setSelection, setTool, startText, switchLayerWithVia]);

  const position = (event: { clientX: number; clientY: number }) => {
    const rect = canvasRef.current?.getBoundingClientRect();
    return { sx: event.clientX - (rect?.left ?? 0), sy: event.clientY - (rect?.top ?? 0) };
  };

  const onPointerDown = (event: PointerEvent<HTMLCanvasElement>) => {
    const current = live.current.view;
    if (!current) return;
    const board = current.board;
    event.currentTarget.setPointerCapture?.(event.pointerId);
    const { sx, sy } = position(event);
    const world = screenToBoard(camera.current, sx, sy);
    const snapped = snapTo(world, live.current.grid);
    const tolerance = (5 / camera.current.scale) * MM;
    if (event.button === 1) {
      drag.current = { kind: "pan", sx, sy, ox: camera.current.ox, oy: camera.current.oy };
      return;
    }
    if (placing.current) {
      const graphic = placing.current;
      placing.current = null;
      if (event.button === 0) {
        const shapes = graphic.shapes.map((piece) => piece.map((contour) => contour.map((p) => ({ x: p.x + snapped.x, y: p.y + snapped.y }))));
        void run({ type: "add_drawing", layer: graphic.layer, shape: { kind: "graphic", shapes }, width: 0, filled: true, mask_open: graphic.maskOpen });
      }
      requestDraw();
      return;
    }
    if (event.button === 2) {
      if (live.current.tool === "outline" || live.current.tool === "zone" || live.current.tool === "draw") closePolygon();
      else cancel();
      return;
    }
    const layer = live.current.activeLayer;
    switch (live.current.tool) {
      case "select": {
        // A reference is taken first, when it is shown: dragging it moves only the text.
        const reference = !event.shiftKey && camera.current.scale >= 3 && !live.current.realistic ? referenceAt(board.footprints.filter((part) => footprintShown(part, live.current.drawShown)), world) : null;
        const part = reference && board.footprints.find((item) => item.id === reference.id);
        if (reference && part) {
          setSelection([reference.id]);
          drag.current = { kind: "reference", id: reference.id, start: world, origin: reference.anchor, part: part.at, moved: false };
          return;
        }
        const shown = visible(board.copper_layers);
        // Working on a drawing layer, its drawings come first; otherwise copper and parts do.
        const hit = pickElement(board, world, tolerance, shown, live.current.drawShown, { drawFirst: live.current.drawLayer !== null, activeLayer: layer });
        if (hit === null) {
          if (!event.shiftKey) setSelection([]);
          setLastBox(null);
          drag.current = { kind: "box", start: world, additive: event.shiftKey };
          return;
        }
        setLastBox(null);
        if (event.shiftKey) {
          const next = new Set(live.current.selection);
          if (next.has(hit)) next.delete(hit);
          else next.add(hit);
          setSelection(next);
        } else if (!live.current.selection.has(hit)) {
          setSelection([hit]);
        }
        // Locked parts are selected but stay where they are.
        if (!board.footprints.some((item) => item.locked && (item.id === hit || live.current.selection.has(item.id)))) {
          drag.current = { kind: "move", start: snapped, moved: false };
        }
        return;
      }
      case "route": {
        const copper = copperAt(board, world, layer, tolerance);
        const route = routing.current;
        if (!route) {
          if (copper) routing.current = { net: copper.net, layer, points: [copper.at] };
          requestDraw();
          return;
        }
        const last = route.points[route.points.length - 1] as Point;
        const reachesOwnNet = copper?.net === route.net;
        const target = reachesOwnNet && copper ? copper.at : snapped;
        route.points = [...route.points, ...routeCorner(last, target, live.current.corner, arcRadius(live.current.width))];
        if (reachesOwnNet && route.points.length >= 2) {
          void commitRoute().then(finishRoute);
        } else {
          void commitRoute();
        }
        requestDraw();
        return;
      }
      case "via": {
        const copper = copperAt(board, world, layer, tolerance);
        if (copper) void run({ type: "add_via", net: copper.net, at: copper.at });
        return;
      }
      case "rect":
        drag.current = { kind: "rect", start: snapped, end: snapped };
        requestDraw();
        return;
      case "draw": {
        const kind = live.current.drawKind;
        if (kind === "rect" || kind === "circle") {
          drag.current = { kind: "rect", start: snapped, end: snapped };
        } else if (kind === "text") {
          setTextAt(snapped);
        } else {
          const points = polygon.current;
          const first = points[0];
          const last = points[points.length - 1];
          if (kind === "polygon" && first && points.length >= 3 && first.x === snapped.x && first.y === snapped.y) {
            closePolygon();
            return;
          }
          if (!last || last.x !== snapped.x || last.y !== snapped.y) polygon.current = [...points, snapped];
        }
        requestDraw();
        return;
      }
      case "outline":
      case "zone": {
        const points = polygon.current;
        const first = points[0];
        const last = points[points.length - 1];
        // Clicking the first corner again closes; the same point twice (a double click) adds nothing.
        if (first && points.length >= 3 && first.x === snapped.x && first.y === snapped.y) {
          closePolygon();
          return;
        }
        if (!last || last.x !== snapped.x || last.y !== snapped.y) polygon.current = [...points, snapped];
        requestDraw();
        return;
      }
    }
  };

  const onPointerMove = (event: PointerEvent<HTMLCanvasElement>) => {
    const { sx, sy } = position(event);
    const world = screenToBoard(camera.current, sx, sy);
    const snapped = snapTo(world, live.current.grid);
    cursor.current = snapped;
    rawCursor.current = world;
    const current = drag.current;
    if (current?.kind === "pan") {
      camera.current = {
        ...camera.current,
        ox: current.ox + sx - current.sx,
        oy: current.oy + sy - current.sy,
      };
    } else if (current?.kind === "reference") {
      const step = 100_000;
      const at = {
        x: Math.round((current.origin.x + world.x - current.start.x) / step) * step,
        y: Math.round((current.origin.y + world.y - current.start.y) / step) * step,
      };
      if (at.x !== current.origin.x || at.y !== current.origin.y) current.moved = true;
      referenceDrag.current = current.moved ? { id: current.id, offset: { x: at.x - current.part.x, y: at.y - current.part.y } } : null;
    } else if (current?.kind === "move") {
      const delta = { x: snapped.x - current.start.x, y: snapped.y - current.start.y };
      if (delta.x !== 0 || delta.y !== 0) current.moved = true;
      moveDelta.current = current.moved ? delta : null;
    } else if (current?.kind === "rect") {
      current.end = snapped;
    } else if (current?.kind === "box") {
      box.current = {
        min: { x: Math.min(current.start.x, world.x), y: Math.min(current.start.y, world.y) },
        max: { x: Math.max(current.start.x, world.x), y: Math.max(current.start.y, world.y) },
      };
    }
    requestDraw();
  };

  const onPointerUp = () => {
    const current = drag.current;
    drag.current = null;
    const layer = live.current.drawLayer;
    if (current?.kind === "reference") {
      const moved = referenceDrag.current;
      referenceDrag.current = null;
      if (moved) void run({ type: "move_reference", id: moved.id, offset: moved.offset });
    } else if (current?.kind === "rect" && live.current.tool === "draw" && layer) {
      const { drawKind: kind, drawWidth: strokeWidth, drawFilled: filled } = live.current;
      const radius = Math.round(Math.hypot(current.end.x - current.start.x, current.end.y - current.start.y));
      if (kind === "circle" && radius > 0) {
        void run({ type: "add_drawing", layer, shape: { kind: "circle", center: current.start, radius }, width: strokeWidth, filled });
      } else if (kind === "rect" && rectangle(current.start, current.end)) {
        void run({ type: "add_drawing", layer, shape: { kind: "rect", a: current.start, b: current.end }, width: strokeWidth, filled });
      }
    } else if (current?.kind === "rect") {
      const points = rectangle(current.start, current.end);
      if (points) {
        void run({ type: "set_outline", points });
        setTool("select");
      }
    } else if (current?.kind === "move" && current.moved && moveDelta.current) {
      void run({ type: "move", ids: selectedIds(), delta: moveDelta.current });
    } else if (current?.kind === "box" && box.current && live.current.view) {
      const board = live.current.view.board;
      const found = elementsInBox(board, box.current.min, box.current.max, { copper: visible(board.copper_layers), draw: live.current.drawShown }, boxKinds);
      setSelection(current.additive ? [...live.current.selection, ...found] : found);
      setLastBox(box.current);
    }
    moveDelta.current = null;
    box.current = null;
    requestDraw();
  };

  const onDoubleClick = (event: MouseEvent<HTMLCanvasElement>) => {
    const currentTool = live.current.tool;
    if (currentTool === "outline" || currentTool === "zone" || currentTool === "draw") closePolygon();
    else if (currentTool === "route") finishRoute();
    else if (currentTool === "select" && live.current.view) {
      // A double click on a placed text opens it for editing.
      const { sx, sy } = position(event);
      const world = screenToBoard(camera.current, sx, sy);
      const tolerance = (5 / camera.current.scale) * MM;
      const id = hitDrawing(live.current.view.board.drawings, world, tolerance, live.current.drawShown, false);
      const found = live.current.view.board.drawings.find((item) => item.id === id);
      if (found?.shape.kind === "text") {
        drag.current = null;
        setEditing(found);
      }
    }
  };

  const onWheel = (event: WheelEvent<HTMLCanvasElement>) => {
    const { sx, sy } = position(event);
    camera.current = zoomCamera(camera.current, sx, sy, event.deltaY < 0 ? 1.15 : 1 / 1.15);
    requestDraw();
  };

  const goToViolation = useCallback(
    (violation: { at: Point; elements: number[] }) => {
      const { width, height } = size.current;
      const scale = Math.max(camera.current.scale, 12);
      camera.current = {
        scale,
        ox: width / 2 - (violation.at.x / MM) * scale,
        oy: height / 2 - (violation.at.y / MM) * scale,
      };
      setSelection(violation.elements);
      requestDraw();
    },
    [requestDraw, setSelection],
  );

  // The check list asks to show a place on the board.
  const focusSeen = useRef(0);
  useEffect(() => {
    const focus = props.focus;
    if (!focus || !view || focus.seq === focusSeen.current || focus.target.view !== "board") return;
    focusSeen.current = focus.seq;
    goToViolation(focus.target);
  }, [props.focus, view, goToViolation]);

  const jump = (target: FocusTarget) => {
    setReadiness(null);
    if (target.view === "board") goToViolation(target);
    else props.onJump?.(target);
  };

  if (!view) return <div className="editor" />;
  const board = view.board;
  const hasSelection = selection.size > 0;
  const layerName = (layer: number) =>
    layer === 0
      ? t("pcb.layers.top")
      : layer === board.copper_layers - 1
        ? t("pcb.layers.bottom")
        : t("pcb.layers.inner", { n: layer });
  const ampsFormat = new Intl.NumberFormat(i18n.language, { minimumFractionDigits: 1, maximumFractionDigits: 1 });
  const amps = currentFor(width, rise);

  return (
    <div className="editor">
      <aside className="library" aria-label={t("pcb.layers.title")}>
        <h2>{t("pcb.layers.title")}</h2>
        <ul className="layer-list">
          {[...Array(board.copper_layers).keys()].map((layer) => (
            <li key={layer} className={layer === activeLayer ? "layer-row layer-active" : "layer-row"}>
              <input
                type="checkbox"
                aria-label={t("pcb.layers.visible", { name: layerName(layer) })}
                checked={!hidden.has(layer)}
                onChange={(event) => {
                  const next = new Set(hidden);
                  if (event.target.checked) next.delete(layer);
                  else next.add(layer);
                  setHidden(next);
                }}
              />
              <button
                type="button"
                className="layer-pick"
                onClick={() => {
                  setActiveLayer(layer);
                  setDrawLayer(null);
                  if (tool === "draw") setTool("select");
                }}
                aria-pressed={layer === activeLayer && drawLayer === null}
              >
                <i className={`layer-swatch layer-swatch-${layerColor(layer, board.copper_layers).slice(1)}`} />
                {layerName(layer)}
              </button>
            </li>
          ))}
        </ul>
        <label className="field">
          <span>{t("pcb.rules.layerCount")}</span>
          <select
            value={board.copper_layers}
            onChange={(event) => {
              const layers = Number(event.target.value);
              void run({ type: "set_layer_count", layers });
              if (activeLayer >= layers) setActiveLayer(0);
            }}
          >
            {[1, 2, 4, 6, 8].map((count) => (
              <option key={count} value={count}>
                {count}
              </option>
            ))}
          </select>
        </label>
        <h3>{t("pcb.draw.layers")}</h3>
        <ul className="layer-list" aria-label={t("pcb.draw.layers")}>
          {DRAW_LAYERS.filter((layer) => !isBottom(layer) || board.copper_layers > 1).map((layer) => (
            <li key={layer} className={layer === drawLayer ? "layer-row layer-active" : "layer-row"}>
              <input
                type="checkbox"
                aria-label={t("pcb.layers.visible", { name: t(`pcb.draw.layer.${layer}`) })}
                checked={!hiddenDraw.has(layer)}
                onChange={(event) => {
                  const next = new Set(hiddenDraw);
                  if (event.target.checked) next.delete(layer);
                  else next.add(layer);
                  setHiddenDraw(next);
                }}
              />
              <button
                type="button"
                className="layer-pick"
                aria-pressed={layer === drawLayer}
                onClick={() => {
                  setDrawLayer(layer);
                  const kinds = drawKindsFor(layer);
                  if (!kinds.includes(drawKind)) setDrawKind(kinds[0] ?? "rect");
                  setTool("draw");
                }}
              >
                <i className="layer-swatch" style={{ background: DRAW_COLORS[layer] }} />
                {t(`pcb.draw.layer.${layer}`)}
              </button>
            </li>
          ))}
        </ul>
        {drawLayer && (
          <fieldset className="track-settings" aria-label={t("pcb.draw.title")}>
            <legend>{t("pcb.draw.title")}</legend>
            <label className="field">
              <span>{t("pcb.draw.kind")}</span>
              <select value={drawKind} onChange={(event) => setDrawKind(event.target.value as DrawKind)}>
                {drawKindsFor(drawLayer).map((kind) => (
                  <option key={kind} value={kind}>
                    {t(`pcb.draw.kinds.${kind}`)}
                  </option>
                ))}
              </select>
            </label>
            <label className="field">
              <span>{t("pcb.draw.width")}</span>
              <select value={drawWidth} onChange={(event) => setDrawWidth(Number(event.target.value))}>
                {[100_000, 150_000, 200_000, 250_000, 500_000, 1_000_000].map((value) => (
                  <option key={value} value={value}>
                    {mmText(value)}
                  </option>
                ))}
              </select>
            </label>
            {!needsArea(drawLayer) && (drawKind === "rect" || drawKind === "circle" || drawKind === "polygon") && (
              <label className="check-row">
                <input type="checkbox" checked={drawFilled} onChange={(event) => setDrawFilled(event.target.checked)} />
                <span>{t("pcb.draw.filled")}</span>
              </label>
            )}
            <p className="muted hint">{t(`pcb.draw.hint.${drawKind}`)}</p>
            {drawLayer === "keepout" && <p className="muted hint">{t("pcb.draw.keepoutHint")}</p>}
            {isCopperDraw(drawLayer) && <p className="muted hint">{t("pcb.draw.copperHint")}</p>}
          </fieldset>
        )}
        <label className="field">
          <span>{t("pcb.grid")}</span>
          <select value={grid} onChange={(event) => setGrid(Number(event.target.value))}>
            {gridChoices.map((value) => (
              <option key={value} value={value}>
                {formatGrid(value, gridUnit, i18n.language)}
              </option>
            ))}
          </select>
        </label>
        <fieldset className="track-settings" aria-label={t("pcb.track.title")}>
          <legend>{t("pcb.track.title")}</legend>
          <label className="field">
            <span>{t("pcb.track.width")}</span>
            <select
              value={trackWidth === null ? "rule" : String(trackWidth)}
              onChange={(event) => setTrackWidth(event.target.value === "rule" ? null : Number(event.target.value))}
            >
              <option value="rule">{t("pcb.track.rule", { value: mmText(board.rules.track_width) })}</option>
              {CURRENT_TABLE.map((row) => (
                <option key={row.width} value={row.width}>
                  {t("pcb.track.option", {
                    value: mmText(row.width),
                    amps: ampsFormat.format(row.amps[rise]),
                  })}
                </option>
              ))}
            </select>
          </label>
          <label className="field">
            <span>{t("pcb.track.rise")}</span>
            <select value={rise} onChange={(event) => setRise(Number(event.target.value) as Rise)}>
              {RISES.map((value) => (
                <option key={value} value={value}>
                  {t("pcb.track.riseValue", { value })}
                </option>
              ))}
            </select>
          </label>
          <p className="muted hint" data-testid="track-current">
            {amps === null ? t("pcb.track.outside") : t("pcb.track.current", { amps: ampsFormat.format(amps), rise })}
          </p>
          {width < board.rules.min_track_width && (
            <p className="sim-warning">{t("pcb.track.belowMin", { min: mmText(board.rules.min_track_width) })}</p>
          )}
          <label className="field">
            <span>{t("pcb.track.corner")}</span>
            <select value={corner} onChange={(event) => setCorner(event.target.value as Corner)}>
              {CORNERS.map((value) => (
                <option key={value} value={value}>
                  {t(`pcb.track.corners.${value}`)}
                </option>
              ))}
            </select>
          </label>
          <p className="muted hint">{t("pcb.track.basis")}</p>
        </fieldset>
        <label className="check-row">
          <input type="checkbox" checked={showDimensions} onChange={(event) => setShowDimensions(event.target.checked)} />
          <span>{t("pcb.showDimensions")}</span>
        </label>
        <label className="check-row">
          <input type="checkbox" checked={realistic} onChange={(event) => setRealistic(event.target.checked)} />
          <span>{t("pcb.realistic")}</span>
        </label>
        <p className="muted hint">{t("pcb.routeHint")}</p>
        <p className={board.airwires.length ? "airwire-count airwire-open" : "airwire-count"}>
          {t("pcb.airwires", { count: board.airwires.length })}
        </p>
      </aside>
      <div className="editor-main">
        <div className="editor-toolbar" role="toolbar" aria-label={t("schematic.toolbar")}>
          <IconTool label={t("pcb.tool.select")} shortcut="S" icon={icons.pointer} active={tool === "select"} onClick={() => setTool("select")} />
          <IconTool label={t("pcb.tool.route")} shortcut="X" icon={icons.wire} active={tool === "route"} onClick={() => setTool("route")} />
          <IconTool label={t("pcb.tool.via")} shortcut="V" icon={icons.junction} active={tool === "via"} onClick={() => setTool("via")} />
          <IconTool label={t("pcb.tool.outline")} icon={icons.polygon} active={tool === "outline"} onClick={() => setTool("outline")} />
          <IconTool label={t("pcb.tool.rect")} icon={icons.rectangle} active={tool === "rect"} onClick={() => setTool("rect")} />
          <IconTool label={t("pcb.outlineSize.open")} icon={icons.ruler} onClick={() => setOutlineDialog(true)} />
          <IconTool label={t("pcb.tool.zone")} icon={icons.block} active={tool === "zone"} onClick={() => setTool("zone")} />
          <IconTool label={t("pcb.tool.text")} shortcut="T" icon={icons.text} active={tool === "draw" && drawKind === "text"} onClick={startText} />
          <span className="tool-separator" />
          <IconTool label={t("schematic.undo")} shortcut="Ctrl+Z" icon={icons.undo} disabled={!view.can_undo} onClick={() => void restore("undo")} />
          <IconTool label={t("schematic.redo")} shortcut="Ctrl+Y" icon={icons.redo} disabled={!view.can_redo} onClick={() => void restore("redo")} />
          <span className="tool-separator" />
          <IconTool label={t("pcb.rotate")} shortcut="R" icon={icons.rotate} disabled={!hasSelection} onClick={() => void run({ type: "rotate", ids: selectedIds() })} />
          <IconTool label={t("pcb.flip")} shortcut="F" icon={icons.mirror} disabled={!hasSelection} onClick={() => void run({ type: "flip", ids: selectedIds() })} />
          <IconTool
            label={t("pcb.delete")} shortcut="Del"
            icon={icons.trash}
            disabled={!hasSelection}
            onClick={() => {
              void run({ type: "delete", ids: selectedIds() });
              setSelection([]);
            }}
          />
          <IconTool label={t("pcb.fit")} shortcut="Home" icon={icons.project} onClick={fit} />
          <span className="pcb-actions">
            <button type="button" onClick={() => void sync()}>
              {t("pcb.sync")}
            </button>
            <button type="button" onClick={() => void startRouter()}>
              {t("pcb.router.start")}
            </button>
            <button type="button" onClick={() => void runDrc()}>
              {t("pcb.runDrc")}
            </button>
            <button type="button" onClick={() => void startExport()}>
              {t("pcb.export")}
            </button>
          </span>
        </div>
        {view.deviations.length > 0 &&
          (view.deviations.length === electricalParts(view) &&
          view.deviations.every((deviation) => deviation.kind === "extra_footprint") ? (
            // A board without any of its parts in the schematic, such as an
            // imported EasyEDA board: updating would remove everything.
            <p className="sync-banner" role="status">
              {t("pcb.withoutSchematic")}
            </p>
          ) : (
            <details className="sync-banner" role="status" data-testid="deviations">
              <summary>{t("pcb.deviations", { count: view.deviations.length })}</summary>
              <ul>
                {view.deviations.slice(0, 50).map((deviation, index) => (
                  <li key={index}>{describeDeviation(t, deviation)}</li>
                ))}
                {view.deviations.length > 50 && <li>{t("pcb.deviation.more", { count: view.deviations.length - 50 })}</li>}
              </ul>
            </details>
          ))}
        <canvas
          ref={canvasRef}
          className="editor-canvas"
          aria-label={t("pcb.canvas")}
          onPointerDown={onPointerDown}
          onPointerMove={onPointerMove}
          onPointerUp={onPointerUp}
          onPointerLeave={() => {
            cursor.current = null;
            requestDraw();
          }}
          onDoubleClick={onDoubleClick}
          onWheel={onWheel}
          onContextMenu={(event) => event.preventDefault()}
        />
        {view.board.footprints.length === 0 && (
          <p className="canvas-hint" data-testid="canvas-hint">
            {t(view.deviations.length > 0 ? "pcb.emptyHint.sync" : "pcb.emptyHint.noParts")}
          </p>
        )}
      </div>
      {proposals && (
        <RouterProposals
          proposals={proposals}
          chosen={chosen}
          mmText={mmText}
          onChoose={setChosen}
          onAccept={(index) => void acceptProposal(index)}
          onDiscard={discardProposal}
        />
      )}
      <PcbSidePanel
        tab={sideTab}
        onTab={setSideTab}
        board={board}
        selection={selection}
        boxKinds={boxKinds}
        boxed={lastBox !== null}
        onBoxKinds={(kinds) => {
          // Unticked kinds leave the selection; ticked ones come in from the last box.
          setBoxKinds(kinds);
          const kept = [...live.current.selection].filter((id) => {
            const kind = kindOf(board, id);
            return kind === null || kinds.has(kind);
          });
          const added = lastBox ? elementsInBox(board, lastBox.min, lastBox.max, { copper: visible(board.copper_layers), draw: live.current.drawShown }, kinds) : [];
          setSelection([...kept, ...added]);
        }}
        violations={violations}
        stale={drcStale}
        layerName={layerName}
        onRunDrc={() => void runDrc()}
        onViolation={goToViolation}
        onCommand={(command) => void run(command)}
        onView={(next) => {
          adopt(next);
          setDrcStale(true);
        }}
        onError={onError}
        onEditOwn={props.onEditOwn}
        onEditPart={(reference, edit) => {
          backend.pcb
            .editPart(reference, edit)
            .then((result) => {
              adopt(result.view);
              setDrcStale(true);
            })
            .catch(onError);
        }}
        onSwap={(reference, footprint) => {
          backend.pcb
            .swapFootprint(reference, footprint)
            .then((result) => {
              adopt(result.view);
              setDrcStale(true);
            })
            .catch(onError);
        }}
      />

      {routerProgress && (
        <RouterProgressDialog
          done={routerProgress.done}
          total={routerProgress.total}
          onCancel={() => {
            backend.pcb.routeCancel().catch(onError);
          }}
        />
      )}
      {syncReport && (
        <SyncDialog
          report={syncReport}
          onClose={() => setSyncReport(null)}
          onOutlineAround={
            board.outline.length < 3 && board.footprints.length > 0
              ? () => {
                  const outline = outlineAround(board.footprints.flatMap((footprint) => footprint.courtyard));
                  setSyncReport(null);
                  if (outline)
                    void run({ type: "set_outline", points: outline }).then((result) => {
                      if (result) {
                        live.current.view = result.view;
                        fit();
                      }
                    });
                }
              : undefined
          }
        />
      )}
      {outlineDialog && (
        <OutlineDialog
          outline={board.outline}
          onCancel={() => setOutlineDialog(false)}
          onConfirm={(points) => {
            setOutlineDialog(false);
            void run({ type: "set_outline", points });
          }}
        />
      )}
      {graphicDialog && (
        <GraphicDialog
          bottomAllowed={board.copper_layers > 1}
          pickFile={() => backend.pickOpenFile(t("pcb.graphic.filter"), "svg")}
          onCancel={() => setGraphicDialog(false)}
          onConfirm={(path, layer, width, maskOpen) => void loadGraphic(path, layer, width, maskOpen)}
        />
      )}
      {textAt && drawLayer && (
        <TextDialog
          layerName={t(`pcb.draw.layer.${drawLayer}`)}
          heightText={mmText}
          copper={isCopperDraw(drawLayer)}
          onCancel={() => setTextAt(null)}
          onConfirm={(text, height, maskOpen) => {
            void run({ type: "add_drawing", layer: drawLayer, shape: { kind: "text", at: textAt, text, height }, width: Math.max(Math.round(height / 8), 100_000), filled: false, mask_open: maskOpen });
            setTextAt(null);
          }}
        />
      )}
      {editing?.shape.kind === "text" && (
        <TextDialog
          layerName={t(`pcb.draw.layer.${editing.layer}`)}
          heightText={mmText}
          copper={isCopperDraw(editing.layer)}
          initial={{ text: editing.shape.text, height: editing.shape.height, maskOpen: editing.mask_open === true }}
          onCancel={() => setEditing(null)}
          onConfirm={(text, height, maskOpen) => {
            void run({ type: "edit_text", id: editing.id, text, height, mask_open: maskOpen });
            setEditing(null);
          }}
        />
      )}
      {zonePoints && (
        <ZoneDialog
          nets={board.nets}
          layerName={layerName(activeLayer)}
          onCancel={() => setZonePoints(null)}
          onConfirm={(net) => {
            void run({ type: "add_zone", net, layer: activeLayer, outline: zonePoints });
            setZonePoints(null);
            setTool("select");
          }}
        />
      )}
      {readiness !== null && gerber === null && (
        <ReadinessDialog
          report={readiness}
          forExport
          onJump={jump}
          onRecheck={() => {
            checkReadiness().then(setReadiness).catch(onError);
          }}
          onExport={() => {
            setReadiness(null);
            setExporting("format");
          }}
          onGerber={() => setGerber("readiness")}
          onClose={() => setReadiness(null)}
        />
      )}
      {gerber !== null && <GerberViewer onClose={closeGerber} onError={onError} />}
      {exporting !== null && gerber === null && (
        <ExportDialog
          state={exporting}
          onPreview={() => setGerber("format")}
          onExport={(pack) => void exportFiles(pack)}
          onClose={() => setExporting(null)}
        />
      )}
    </div>
  );
}
