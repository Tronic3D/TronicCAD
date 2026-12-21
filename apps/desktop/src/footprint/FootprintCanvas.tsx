import { KeyboardEvent, PointerEvent, ReactNode, useCallback, useEffect, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import { IconTool } from "../components/IconTool";
import { icons } from "../components/icons";
import type { Point } from "../pcb/types";
import { drawOpening, drawPad, drawShape, fitView, FootprintView, fromScreen, LAYER_COLORS, toScreen } from "./draw";
import { DEFAULT_WIDTH, FootprintDrawing, FootprintItem, GRIDS_MM, hitItem, measure, MM, mirrorItems, moveItem, moveOrigin, newPad, removeItem, rotateItem, snap } from "./edit";
import type { FootprintGraphic, FootprintLayer, FootprintShape } from "./types";

export type FootprintTool = "select" | "pad" | "line" | "rect" | "circle" | "arc" | "polygon" | "text" | "origin" | "measure";
export const FOOTPRINT_TOOLS: FootprintTool[] = ["select", "pad", "line", "rect", "circle", "arc", "polygon", "text", "origin", "measure"];
export const LAYERS: FootprintLayer[] = ["silk", "fab", "courtyard"];

const TOOL_ICONS: Record<FootprintTool, ReactNode> = {
  select: icons.pointer,
  pad: icons.pad,
  line: icons.line,
  rect: icons.rectangle,
  circle: icons.circle,
  arc: icons.arc,
  polygon: icons.polygon,
  text: icons.text,
  origin: icons.origin,
  measure: icons.ruler,
};

const SELECTED = "#ffd166";
const PREVIEW = "#7fe3cf";
const fmt = (nm: number) => (Math.round((nm / MM) * 1000) / 1000).toString();

/**
 * The drawing area of the footprint editor: pads, lines,
 * rectangles, circles, arcs, areas and text on the silkscreen, fabrication
 * and courtyard layers, on a millimetre grid. The wheel zooms, the middle
 * button pans, the right button ends a line.
 */
export function FootprintCanvas(props: {
  value: FootprintDrawing;
  /** A finished change, one undo step; `before` when it began earlier (a drag). */
  onChange: (next: FootprintDrawing, before?: FootprintDrawing) => void;
  /** A change while dragging, not yet an undo step. */
  onLive: (next: FootprintDrawing) => void;
  selected: FootprintItem | null;
  onSelect: (item: FootprintItem | null) => void;
  mount: "smd" | "tht";
  canUndo: boolean;
  canRedo: boolean;
  onUndo: () => void;
  onRedo: () => void;
}) {
  const { t } = useTranslation();
  const { value, selected } = props;
  const canvas = useRef<HTMLCanvasElement>(null);
  const area = useRef<HTMLDivElement>(null);
  const [size, setSize] = useState({ width: 640, height: 440 });
  const [view, setView] = useState<FootprintView>({ scale: 40 / MM, ox: 320, oy: 220 });
  const [tool, setTool] = useState<FootprintTool>("select");
  const [gridMm, setGridMm] = useState(0.5);
  const [layer, setLayer] = useState<FootprintLayer>("silk");
  const [hidden, setHidden] = useState<Set<FootprintLayer>>(new Set());
  const [numbers, setNumbers] = useState(true);
  const [points, setPoints] = useState<Point[]>([]);
  const [cursor, setCursor] = useState<Point | null>(null);
  const [measured, setMeasured] = useState<[Point, Point] | null>(null);
  const drag = useRef<{ last: Point; moved: boolean; before: FootprintDrawing; current: FootprintDrawing } | null>(null);
  const pan = useRef<{ x: number; y: number; ox: number; oy: number } | null>(null);
  const grid = Math.round(gridMm * MM);
  const fitted = useRef(false);

  const fit = useCallback(() => {
    if (value.pads.length === 0 && value.graphics.length === 0) setView({ scale: 40 / MM, ox: size.width / 2, oy: size.height / 2 });
    else setView(fitView(value.pads, value.graphics, size.width, size.height, 40));
  }, [value, size]);

  // A newly opened footprint is fitted once it has a size.
  useEffect(() => {
    if (!fitted.current && (value.pads.length > 0 || value.graphics.length > 0)) {
      fitted.current = true;
      fit();
    }
  }, [fit, value]);

  useEffect(() => {
    const element = area.current;
    if (!element || typeof ResizeObserver === "undefined") return;
    const observer = new ResizeObserver(([entry]) => {
      if (!entry) return;
      const width = Math.max(320, Math.round(entry.contentRect.width));
      const height = Math.max(240, Math.round(entry.contentRect.height));
      setSize((current) => {
        if (current.width === width && current.height === height) return current;
        setView((v) => ({ ...v, ox: v.ox + (width - current.width) / 2, oy: v.oy + (height - current.height) / 2 }));
        return { width, height };
      });
    });
    observer.observe(element);
    return () => observer.disconnect();
  }, []);

  const toFootprint = (event: { clientX: number; clientY: number }): Point => {
    const rect = canvas.current?.getBoundingClientRect();
    return fromScreen(view, event.clientX - (rect?.left ?? 0), event.clientY - (rect?.top ?? 0));
  };

  const visible = (graphic: FootprintGraphic) => !hidden.has(graphic.layer);

  const preview = (): FootprintShape | null => {
    const first = points[0];
    if (!first || !cursor) return null;
    switch (tool) {
      case "line":
        return { type: "line", points: [...points, cursor] };
      case "polygon":
        return { type: "polygon", points: [...points, cursor], filled: false };
      case "rect":
        return { type: "rect", a: first, b: cursor, filled: false };
      case "circle":
        return { type: "circle", center: first, radius: Math.round(Math.hypot(cursor.x - first.x, cursor.y - first.y)), filled: false };
      case "arc": {
        const start = points[1] ?? cursor;
        const radius = Math.round(Math.hypot(start.x - first.x, start.y - first.y));
        const angle = (p: Point) => Math.round((Math.atan2(p.y - first.y, p.x - first.x) * 180) / Math.PI);
        return { type: "arc", center: first, radius, start_deg: angle(start), end_deg: points[1] ? angle(cursor) : angle(start) + 1 };
      }
      default:
        return null;
    }
  };

  useEffect(() => {
    const element = canvas.current;
    const ctx = element?.getContext("2d");
    if (!element || !ctx) return;
    const { width, height } = size;
    const ratio = window.devicePixelRatio || 1;
    element.width = width * ratio;
    element.height = height * ratio;
    ctx.setTransform(ratio, 0, 0, ratio, 0, 0);
    ctx.fillStyle = "#14161b";
    ctx.fillRect(0, 0, width, height);
    // Grid dots; every tenth when the grid is too fine to see.
    let step = grid * view.scale;
    let stepNm = grid;
    while (step < 7) {
      step *= 10;
      stepNm *= 10;
    }
    ctx.fillStyle = "#454b55";
    const startX = Math.floor(-view.ox / view.scale / stepNm) * stepNm;
    const startY = Math.floor(-view.oy / view.scale / stepNm) * stepNm;
    for (let x = startX; toScreen(view, { x, y: 0 }).x < width; x += stepNm) {
      for (let y = startY; toScreen(view, { x: 0, y }).y < height; y += stepNm) {
        const s = toScreen(view, { x, y });
        ctx.fillRect(s.x - 0.7, s.y - 0.7, 1.4, 1.4);
      }
    }
    // The origin as a cross.
    ctx.strokeStyle = "#6b7380";
    ctx.lineWidth = 1;
    ctx.beginPath();
    ctx.moveTo(view.ox - 10, view.oy);
    ctx.lineTo(view.ox + 10, view.oy);
    ctx.moveTo(view.ox, view.oy - 10);
    ctx.lineTo(view.ox, view.oy + 10);
    ctx.stroke();
    const byLayer = (wanted: FootprintLayer) => value.graphics.forEach((g, i) => g.layer === wanted && visible(g) && drawShape(ctx, view, g, selected?.kind === "graphic" && selected.index === i ? SELECTED : LAYER_COLORS[g.layer]));
    byLayer("courtyard");
    byLayer("fab");
    value.pads.forEach((pad, i) => drawPad(ctx, view, pad, selected?.kind === "pad" && selected.index === i, numbers));
    value.openings?.forEach((opening) => drawOpening(ctx, view, opening));
    byLayer("silk");
    const shape = preview();
    if (shape) drawShape(ctx, view, { layer, width: DEFAULT_WIDTH[layer], shape }, PREVIEW);
    const line = measured ?? (tool === "measure" && points[0] && cursor ? ([points[0], cursor] as [Point, Point]) : null);
    if (line) {
      const [a, b] = line.map((p) => toScreen(view, p)) as [{ x: number; y: number }, { x: number; y: number }];
      ctx.strokeStyle = PREVIEW;
      ctx.setLineDash([6, 4]);
      ctx.lineWidth = 1.2;
      ctx.beginPath();
      ctx.moveTo(a.x, a.y);
      ctx.lineTo(b.x, b.y);
      ctx.stroke();
      ctx.setLineDash([]);
    }
  });

  const add = (shape: FootprintShape) => {
    props.onChange({ ...value, graphics: [...value.graphics, { layer, width: DEFAULT_WIDTH[layer], shape }] });
    props.onSelect({ kind: "graphic", index: value.graphics.length });
    setPoints([]);
  };

  const finish = () => {
    if (tool === "line" && points.length >= 2) add({ type: "line", points });
    else if (tool === "polygon" && points.length >= 3) add({ type: "polygon", points, filled: false });
    setPoints([]);
  };

  const chooseTool = (next: FootprintTool) => {
    setTool(next);
    setPoints([]);
    setMeasured(null);
    // A drawing tool draws on a shown layer.
    if (hidden.has(layer)) setHidden(new Set([...hidden].filter((item) => item !== layer)));
  };

  const onPointerDown = (event: PointerEvent<HTMLCanvasElement>) => {
    event.currentTarget.focus({ preventScroll: true });
    if (event.button === 1) {
      event.preventDefault();
      pan.current = { x: event.clientX, y: event.clientY, ox: view.ox, oy: view.oy };
      event.currentTarget.setPointerCapture?.(event.pointerId);
      return;
    }
    if (event.button === 2) {
      finish();
      return;
    }
    const raw = toFootprint(event);
    const at = snap(raw, grid);
    switch (tool) {
      case "select": {
        const hit = hitItem(value, raw, 6 / view.scale, visible);
        props.onSelect(hit);
        if (hit) drag.current = { last: at, moved: false, before: value, current: value };
        return;
      }
      case "pad": {
        props.onChange({ ...value, pads: [...value.pads, newPad(value.pads, at, props.mount)] });
        props.onSelect({ kind: "pad", index: value.pads.length });
        return;
      }
      case "origin":
        props.onChange(moveOrigin(value, at));
        setView((current) => ({ ...current, ox: current.ox + at.x * current.scale, oy: current.oy + at.y * current.scale }));
        setTool("select");
        return;
      case "measure":
        if (points.length === 0 || measured) {
          setMeasured(null);
          setPoints([at]);
        } else if (points[0]) {
          setMeasured([points[0], at]);
          setPoints([]);
        }
        return;
      case "text":
        add({ type: "text", at, text: t("footprintEditor.newText"), height: MM });
        return;
      case "rect":
      case "circle": {
        const first = points[0];
        if (!first) setPoints([at]);
        else if (tool === "rect" && first.x !== at.x && first.y !== at.y) add({ type: "rect", a: first, b: at, filled: false });
        else if (tool === "circle" && (first.x !== at.x || first.y !== at.y)) add({ type: "circle", center: first, radius: Math.round(Math.hypot(at.x - first.x, at.y - first.y)), filled: false });
        return;
      }
      case "arc": {
        if (points.length < 2) {
          setPoints([...points, at]);
          return;
        }
        const shape = preview();
        if (shape && shape.type === "arc" && shape.radius > 0 && shape.start_deg !== shape.end_deg) add(shape);
        return;
      }
      case "line":
      case "polygon": {
        const first = points[0];
        if (tool === "polygon" && first && points.length >= 3 && first.x === at.x && first.y === at.y) {
          finish();
          return;
        }
        const last = points[points.length - 1];
        if (!last || last.x !== at.x || last.y !== at.y) setPoints([...points, at]);
      }
    }
  };

  const onPointerMove = (event: PointerEvent<HTMLCanvasElement>) => {
    const panning = pan.current;
    if (panning) {
      setView((current) => ({ ...current, ox: panning.ox + event.clientX - panning.x, oy: panning.oy + event.clientY - panning.y }));
      return;
    }
    const at = snap(toFootprint(event), grid);
    setCursor(at);
    const moving = drag.current;
    if (!moving || !selected) return;
    const delta = { x: at.x - moving.last.x, y: at.y - moving.last.y };
    if (delta.x === 0 && delta.y === 0) return;
    moving.last = at;
    moving.moved = true;
    moving.current = moveItem(moving.current, selected, delta);
    props.onLive(moving.current);
  };

  const onPointerUp = () => {
    pan.current = null;
    const moving = drag.current;
    drag.current = null;
    if (moving?.moved) props.onChange(moving.current, moving.before);
  };

  const remove = () => {
    if (!selected) return;
    props.onChange(removeItem(value, selected));
    props.onSelect(null);
  };

  const onKeyDown = (event: KeyboardEvent<HTMLCanvasElement>) => {
    const key = event.key.toLowerCase();
    const ctrl = event.ctrlKey || event.metaKey;
    if (ctrl && key === "z" && event.shiftKey) props.onRedo();
    else if (ctrl && key === "z") props.onUndo();
    else if (ctrl && key === "y") props.onRedo();
    else if (key === "escape") {
      if (points.length) setPoints([]);
      else if (tool !== "select") chooseTool("select");
      else props.onSelect(null);
    } else if (key === "enter") finish();
    else if (key === "delete" || key === "backspace") remove();
    else if (key === "r" && !ctrl && selected) props.onChange(rotateItem(value, selected));
    else if (key === "x" && !ctrl) props.onChange(mirrorItems(value, selected));
    else if (key === "home") fit();
    else return;
    event.preventDefault();
  };

  useEffect(() => {
    const element = canvas.current;
    if (!element) return;
    const onWheel = (event: WheelEvent) => {
      event.preventDefault();
      const rect = element.getBoundingClientRect();
      const px = event.clientX - rect.left;
      const py = event.clientY - rect.top;
      setView((current) => {
        const scale = Math.min(2000 / MM, Math.max(2 / MM, current.scale * (event.deltaY < 0 ? 1.15 : 1 / 1.15)));
        const k = scale / current.scale;
        return { scale, ox: px - (px - current.ox) * k, oy: py - (py - current.oy) * k };
      });
    };
    element.addEventListener("wheel", onWheel, { passive: false });
    return () => element.removeEventListener("wheel", onWheel);
  }, []);

  const result = measured ? measure(measured[0], measured[1]) : null;

  return (
    <div className="footprint-canvas" data-testid="footprint-canvas">
      <div className="symbol-tools" role="toolbar" aria-label={t("footprintEditor.tools")}>
        {FOOTPRINT_TOOLS.map((item) => (
          <IconTool key={item} label={t(`footprintEditor.tool.${item}`)} icon={TOOL_ICONS[item]} active={tool === item} onClick={() => chooseTool(item)} />
        ))}
        <span className="tool-separator" aria-hidden="true" />
        <IconTool label={t("schematic.undo")} shortcut="Ctrl+Z" icon={icons.undo} disabled={!props.canUndo} onClick={props.onUndo} />
        <IconTool label={t("schematic.redo")} shortcut="Ctrl+Y" icon={icons.redo} disabled={!props.canRedo} onClick={props.onRedo} />
        <IconTool label={t("designer.symbol.rotate")} shortcut="R" icon={icons.rotate} disabled={!selected} onClick={() => selected && props.onChange(rotateItem(value, selected))} />
        <IconTool label={t("designer.symbol.mirror")} shortcut="X" icon={icons.mirror} onClick={() => props.onChange(mirrorItems(value, selected))} />
        <IconTool label={t("designer.symbol.delete")} shortcut="Del" icon={icons.trash} disabled={!selected} onClick={remove} />
        <IconTool label={t("designer.symbol.fit")} shortcut="Home" icon={icons.fit} onClick={fit} />
      </div>
      <div className="footprint-options">
        <label className="inline-field">
          <span>{t("footprintEditor.grid")}</span>
          <select value={gridMm} onChange={(event) => setGridMm(Number(event.target.value))} data-testid="footprint-grid">
            {GRIDS_MM.map((value) => (
              <option key={value} value={value}>
                {value.toLocaleString()} mm
              </option>
            ))}
          </select>
        </label>
        <label className="inline-field">
          <span>{t("footprintEditor.layer")}</span>
          <select value={layer} onChange={(event) => setLayer(event.target.value as FootprintLayer)} data-testid="footprint-layer">
            {LAYERS.map((item) => (
              <option key={item} value={item}>
                {t(`footprintEditor.layers.${item}`)}
              </option>
            ))}
          </select>
        </label>
        {LAYERS.map((item) => (
          <label key={item} className="check-row inline-check">
            <input
              type="checkbox"
              checked={!hidden.has(item)}
              onChange={(event) => {
                const next = new Set(hidden);
                if (event.target.checked) next.delete(item);
                else next.add(item);
                setHidden(next);
              }}
            />
            <span className="layer-swatch" style={{ background: LAYER_COLORS[item] }} aria-hidden="true" />
            <span>{t(`footprintEditor.layers.${item}`)}</span>
          </label>
        ))}
        <label className="check-row inline-check">
          <input type="checkbox" checked={numbers} onChange={(event) => setNumbers(event.target.checked)} />
          <span>{t("footprintEditor.padNumbers")}</span>
        </label>
      </div>
      <div className="symbol-canvas-area" ref={area}>
        <canvas
          ref={canvas}
          className="symbol-canvas"
          style={{ width: size.width, height: size.height }}
          tabIndex={0}
          aria-label={t("footprintEditor.canvas")}
          onPointerDown={onPointerDown}
          onPointerMove={onPointerMove}
          onPointerUp={onPointerUp}
          onDoubleClick={finish}
          onKeyDown={onKeyDown}
          onContextMenu={(event) => event.preventDefault()}
        />
      </div>
      <p className="muted hint symbol-status" data-testid="footprint-status">
        {cursor && <span className="symbol-cursor">{`X ${fmt(cursor.x)}  Y ${fmt(cursor.y)} mm · `}</span>}
        {result ? t("footprintEditor.measured", { distance: result.distance.toFixed(3), dx: result.dx.toFixed(3), dy: result.dy.toFixed(3) }) : t(`footprintEditor.hint.${tool}`)}
      </p>
    </div>
  );
}
