import { KeyboardEvent, PointerEvent, ReactNode, useCallback, useEffect, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import { IconTool } from "../components/IconTool";
import { icons } from "../components/icons";
import { GRID } from "../schematic/geometry";
import { drawSymbol } from "../schematic/render";
import { pinInnerEnd } from "../schematic/geometry";
import { Graphic, PinDef, PinDirection, PinKind, PinStyle, Point, SymbolDef } from "../schematic/types";
import { PIN_KINDS, PIN_STYLES, pinCoordinate, PinTable } from "./PinTable";
import {
  arrangeAsBox,
  DIRECTIONS,
  DRAW_GRID,
  DrawnSymbol,
  hitItem,
  Item,
  mirrorItems,
  moveItem,
  moveOrigin,
  nextPinNumber,
  PIN_GRID,
  PIN_LENGTHS,
  removeItem,
  rotateItem,
  snapTo,
  symbolProblem,
} from "./symbol";

type Tool = "select" | "pin" | "line" | "rect" | "circle" | "arc" | "polygon" | "text" | "origin";
const TOOLS: Tool[] = ["select", "pin", "line", "rect", "circle", "arc", "polygon", "text", "origin"];
const STROKE = "#e6eef0";
const SELECTED = "#ffd166";
const PREVIEW = "#7fe3cf";

/** Pixels per grid unit, and the origin on the canvas. */
interface View {
  scale: number;
  ox: number;
  oy: number;
}

/** The picture of each drawing tool, from TronicCAD's icon set. */
const TOOL_ICONS: Record<Tool, ReactNode> = {
  select: icons.pointer,
  line: icons.line,
  rect: icons.rectangle,
  circle: icons.circle,
  arc: icons.arc,
  polygon: icons.polygon,
  text: icons.text,
  pin: icons.pin,
  origin: icons.origin,
};

/** Every point a symbol reaches, for fitting it into the view. */
function extentOf(symbol: DrawnSymbol): Point[] {
  const points: Point[] = [];
  for (const pin of symbol.pins) points.push(pin.at, pinInnerEnd(pin));
  for (const graphic of symbol.graphics) {
    switch (graphic.type) {
      case "line":
      case "polygon":
        points.push(...graphic.points);
        break;
      case "rect":
        points.push(graphic.a, graphic.b);
        break;
      case "circle":
      case "arc":
        points.push({ x: graphic.center.x - graphic.radius, y: graphic.center.y - graphic.radius }, { x: graphic.center.x + graphic.radius, y: graphic.center.y + graphic.radius });
        break;
      case "text":
        points.push(graphic.at);
    }
  }
  return points;
}

const mm = (nm: number) =>String(Math.round((nm / 1_000_000) * 1000) / 1000);

/**
 * Draws the symbol of a part like the KiCad symbol editor: pins, lines,
 * rectangles, circles, arcs, areas and text on a grid, with undo and redo,
 * turning, mirroring, a new origin and the pin table. Pins snap to the full
 * grid so that wires meet them; graphics to half of it. The drawing area
 * fills the space it is given. `otherPins` are those of the symbol's other
 * units, whose numbers a new pin leaves out.
 */
export function SymbolEditor(props: { value: DrawnSymbol; onChange: (next: DrawnSymbol) => void; otherPins?: PinDef[] }) {
  const { t } = useTranslation();
  const { value, onChange } = props;
  const canvas = useRef<HTMLCanvasElement>(null);
  const area = useRef<HTMLDivElement>(null);
  const [size, setSize] = useState({ width: 640, height: 420 });
  const WIDTH = size.width;
  const HEIGHT = size.height;
  const [tool, setTool] = useState<Tool>("select");
  const [selected, setSelected] = useState<Item | null>(null);
  const [view, setView] = useState<View>({ scale: 14, ox: 320, oy: 210 });
  const [points, setPoints] = useState<Point[]>([]);
  const [cursor, setCursor] = useState<Point | null>(null);
  const [history, setHistory] = useState<DrawnSymbol[]>([]);
  const [future, setFuture] = useState<DrawnSymbol[]>([]);
  const [table, setTable] = useState(false);
  const drag = useRef<{ start: Point; last: Point; moved: boolean; before: DrawnSymbol } | null>(null);

  const change = useCallback(
    (next: DrawnSymbol, before: DrawnSymbol = value) => {
      setHistory((list) => [...list.slice(-99), before]);
      setFuture([]);
      onChange(next);
    },
    [onChange, value],
  );

  const undo = () => {
    const last = history[history.length - 1];
    if (!last) return;
    setHistory(history.slice(0, -1));
    setFuture([value, ...future]);
    setSelected(null);
    onChange(last);
  };

  const redo = () => {
    const next = future[0];
    if (!next) return;
    setFuture(future.slice(1));
    setHistory([...history, value]);
    setSelected(null);
    onChange(next);
  };

  /** Fits the whole symbol into the drawing area. */
  const fit = useCallback(() => {
    const points = extentOf(value);
    if (points.length === 0) {
      setView({ scale: 14, ox: WIDTH / 2, oy: HEIGHT / 2 });
      return;
    }
    const xs = points.map((p) => p.x / GRID);
    const ys = points.map((p) => p.y / GRID);
    const [minX, maxX, minY, maxY] = [Math.min(...xs), Math.max(...xs), Math.min(...ys), Math.max(...ys)];
    const scale = Math.min(60, Math.max(3, Math.min((WIDTH - 60) / Math.max(maxX - minX, 1), (HEIGHT - 60) / Math.max(maxY - minY, 1))));
    setView({ scale, ox: WIDTH / 2 - ((minX + maxX) / 2) * scale, oy: HEIGHT / 2 - ((minY + maxY) / 2) * scale });
  }, [value, WIDTH, HEIGHT]);

  // The drawing area follows the size of its place in the window.
  useEffect(() => {
    const element = area.current;
    if (!element || typeof ResizeObserver === "undefined") return;
    const observer = new ResizeObserver(([entry]) => {
      if (!entry) return;
      const width = Math.max(320, Math.round(entry.contentRect.width));
      const height = Math.max(240, Math.round(entry.contentRect.height));
      setSize((current) => {
        if (current.width === width && current.height === height) return current;
        setView((view) => ({ ...view, ox: view.ox + (width - current.width) / 2, oy: view.oy + (height - current.height) / 2 }));
        return { width, height };
      });
    });
    observer.observe(element);
    return () => observer.disconnect();
  }, []);

  const toSymbol = (event: { clientX: number; clientY: number }): Point => {
    const rect = canvas.current?.getBoundingClientRect();
    const x = (event.clientX - (rect?.left ?? 0) - view.ox) / view.scale;
    const y = (event.clientY - (rect?.top ?? 0) - view.oy) / view.scale;
    return { x: x * GRID, y: y * GRID };
  };

  // The preview of the shape being drawn, from the clicks so far and the cursor.
  const preview = (): Graphic | null => {
    const first = points[0];
    if (!first || !cursor) return null;
    switch (tool) {
      case "line":
        return { type: "line", points: [...points, cursor] };
      case "polygon":
        return { type: "polygon", points: [...points, cursor], filled: false };
      case "rect":
        return { type: "rect", a: first, b: cursor };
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
    const ratio = window.devicePixelRatio || 1;
    element.width = WIDTH * ratio;
    element.height = HEIGHT * ratio;
    ctx.setTransform(ratio, 0, 0, ratio, 0, 0);
    ctx.fillStyle = "#16181d";
    ctx.fillRect(0, 0, WIDTH, HEIGHT);
    // Grid dots on every grid line, the origin as a cross.
    ctx.fillStyle = "#4a4f58";
    for (let x = view.ox % view.scale; x < WIDTH; x += view.scale) {
      for (let y = view.oy % view.scale; y < HEIGHT; y += view.scale) ctx.fillRect(x - 0.75, y - 0.75, 1.5, 1.5);
    }
    ctx.strokeStyle = "#5c636d";
    ctx.beginPath();
    ctx.moveTo(view.ox - 6, view.oy);
    ctx.lineTo(view.ox + 6, view.oy);
    ctx.moveTo(view.ox, view.oy - 6);
    ctx.lineTo(view.ox, view.oy + 6);
    ctx.stroke();
    ctx.setTransform(ratio * view.scale, 0, 0, ratio * view.scale, ratio * view.ox, ratio * view.oy);
    const frame = { ctx, scale: view.scale, visible: { minX: -1e12, minY: -1e12, maxX: 1e12, maxY: 1e12 } };
    const symbol = (graphics: Graphic[], pins: PinDef[]) => ({ graphics, pins }) as unknown as SymbolDef;
    const origin = { x: 0, y: 0 };
    drawSymbol(frame, symbol(value.graphics, value.pins), origin, 0, false, STROKE);
    if (selected) {
      const item = selected.kind === "pin" ? symbol([], value.pins.filter((_, i) => i === selected.index)) : symbol(value.graphics.filter((_, i) => i === selected.index), []);
      drawSymbol(frame, item, origin, 0, false, SELECTED);
    }
    const shape = preview();
    if (shape) drawSymbol(frame, symbol([shape], []), origin, 0, false, PREVIEW);
  });

  const add = (graphic: Graphic) => {
    change({ ...value, graphics: [...value.graphics, graphic] });
    setSelected({ kind: "graphic", index: value.graphics.length });
    setPoints([]);
  };

  const finish = () => {
    const shape = preview();
    if (tool === "line" && points.length >= 2) add({ type: "line", points });
    else if (tool === "polygon" && points.length >= 3) add({ type: "polygon", points, filled: false });
    else if (shape === null) setPoints([]);
    setPoints([]);
  };

  const onPointerDown = (event: PointerEvent<HTMLCanvasElement>) => {
    // Focus for the keys, without scrolling the page under the pointer.
    event.currentTarget.focus({ preventScroll: true });
    if (event.button === 2) {
      finish();
      return;
    }
    const raw = toSymbol(event);
    const at = snapTo(raw, tool === "pin" ? PIN_GRID : DRAW_GRID);
    switch (tool) {
      case "select": {
        const hit = hitItem(value, raw, GRID / 3);
        setSelected(hit);
        if (hit) drag.current = { start: at, last: at, moved: false, before: value };
        return;
      }
      case "origin":
        change(moveOrigin(value, raw));
        setView((current) => ({ ...current, ox: current.ox + (at.x / GRID) * current.scale, oy: current.oy + (at.y / GRID) * current.scale }));
        setTool("select");
        return;
      case "pin": {
        const number = nextPinNumber([...value.pins, ...(props.otherPins ?? [])]);
        const pin: PinDef = { number, name: number, kind: "passive", at, direction: "right", length: 3 * GRID, hide_name: false, hide_number: false };
        change({ ...value, pins: [...value.pins, pin] });
        setSelected({ kind: "pin", index: value.pins.length });
        return;
      }
      case "text":
        add({ type: "text", at, text: t("designer.symbol.newText"), size: GRID });
        return;
      case "rect":
      case "circle": {
        const first = points[0];
        if (!first) setPoints([at]);
        else if (tool === "rect" && first.x !== at.x && first.y !== at.y) add({ type: "rect", a: first, b: at });
        else if (tool === "circle" && (first.x !== at.x || first.y !== at.y)) {
          add({ type: "circle", center: first, radius: Math.round(Math.hypot(at.x - first.x, at.y - first.y)), filled: false });
        }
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
    const raw = toSymbol(event);
    setCursor(snapTo(raw, tool === "pin" ? PIN_GRID : DRAW_GRID));
    const moving = drag.current;
    if (!moving || !selected) return;
    const at = snapTo(raw, selected.kind === "pin" ? PIN_GRID : DRAW_GRID);
    const delta = { x: at.x - moving.last.x, y: at.y - moving.last.y };
    if (delta.x === 0 && delta.y === 0) return;
    moving.last = at;
    moving.moved = true;
    onChange(moveItem(value, selected, delta));
  };

  const onPointerUp = () => {
    const moving = drag.current;
    drag.current = null;
    if (moving?.moved) setHistory((list) => [...list.slice(-49), moving.before]);
  };

  const onKeyDown = (event: KeyboardEvent<HTMLCanvasElement>) => {
    const key = event.key.toLowerCase();
    if ((event.ctrlKey || event.metaKey) && key === "z" && event.shiftKey) redo();
    else if ((event.ctrlKey || event.metaKey) && key === "z") undo();
    else if ((event.ctrlKey || event.metaKey) && key === "y") redo();
    else if (key === "escape") {
      if (points.length) setPoints([]);
      else if (tool !== "select") setTool("select");
      else setSelected(null);
    } else if (key === "enter") finish();
    else if ((key === "delete" || key === "backspace") && selected) {
      change(removeItem(value, selected));
      setSelected(null);
    } else if (key === "r" && selected) {
      change(rotateItem(value, selected));
    } else if (key === "x" && !event.ctrlKey && !event.metaKey) {
      change(mirrorItems(value, selected));
    } else if (key === "home") fit();
    else return;
    event.preventDefault();
  };

  // The wheel zooms around the pointer. React's wheel listener is passive and
  // cannot stop the page from scrolling, so a native one is used.
  useEffect(() => {
    const element = canvas.current;
    if (!element) return;
    const onWheel = (event: WheelEvent) => {
      event.preventDefault();
      const rect = element.getBoundingClientRect();
      const px = event.clientX - rect.left;
      const py = event.clientY - rect.top;
      setView((current) => {
        const scale = Math.min(60, Math.max(3, current.scale * (event.deltaY < 0 ? 1.15 : 1 / 1.15)));
        const k = scale / current.scale;
        return { scale, ox: px - (px - current.ox) * k, oy: py - (py - current.oy) * k };
      });
    };
    element.addEventListener("wheel", onWheel, { passive: false });
    return () => element.removeEventListener("wheel", onWheel);
  }, []);

  const pin = selected?.kind === "pin" ? value.pins[selected.index] : undefined;
  const graphic = selected?.kind === "graphic" ? value.graphics[selected.index] : undefined;
  const setPin = (patch: Partial<PinDef>) => {
    if (selected?.kind !== "pin") return;
    change({ ...value, pins: value.pins.map((item, i) => (i === selected.index ? { ...item, ...patch } : item)) });
  };
  const setGraphic = (next: Graphic) => {
    if (selected?.kind !== "graphic") return;
    change({ ...value, graphics: value.graphics.map((item, i) => (i === selected.index ? next : item)) });
  };
  const problem = symbolProblem(value);

  return (
    <div className="symbol-editor" data-testid="symbol-editor">
      <div className="symbol-tools" role="toolbar" aria-label={t("designer.symbol.tools")}>
        {TOOLS.map((item) => (
          <IconTool
            key={item}
            label={t(`designer.symbol.tool.${item}`)}
            icon={TOOL_ICONS[item]}
            active={tool === item}
            onClick={() => {
              setTool(item);
              setPoints([]);
            }}
          />
        ))}
        <span className="tool-separator" aria-hidden="true" />
        <IconTool label={t("schematic.undo")} shortcut="Ctrl+Z" icon={icons.undo} disabled={history.length === 0} onClick={undo} />
        <IconTool label={t("schematic.redo")} shortcut="Ctrl+Y" icon={icons.redo} disabled={future.length === 0} onClick={redo} />
        <IconTool label={t("designer.symbol.rotate")} shortcut="R" icon={icons.rotate} disabled={!selected} onClick={() => selected && change(rotateItem(value, selected))} />
        <IconTool label={t("designer.symbol.mirror")} shortcut="X" icon={icons.mirror} onClick={() => change(mirrorItems(value, selected))} />
        <IconTool
          label={t("designer.symbol.delete")}
          shortcut="Del"
          icon={icons.trash}
          disabled={!selected}
          onClick={() => {
            if (!selected) return;
            change(removeItem(value, selected));
            setSelected(null);
          }}
        />
        <IconTool label={t("designer.symbol.fit")} shortcut="Home" icon={icons.fit} onClick={fit} />
        <span className="tool-separator" aria-hidden="true" />
        <button type="button" onClick={() => setTable(true)} data-testid="open-pin-table">
          {t("designer.pinTable.open")}
        </button>
        <button
          type="button"
          disabled={value.pins.length === 0}
          onClick={() => {
            change(arrangeAsBox(value.pins));
            setSelected(null);
          }}
        >
          {t("designer.symbol.arrange")}
        </button>
      </div>
      <div className="symbol-canvas-area" ref={area}>
      <canvas
        ref={canvas}
        className="symbol-canvas"
        style={{ width: WIDTH, height: HEIGHT }}
        tabIndex={0}
        aria-label={t("designer.symbol.canvas")}
        onPointerDown={onPointerDown}
        onPointerMove={onPointerMove}
        onPointerUp={onPointerUp}
        onDoubleClick={finish}
        onKeyDown={onKeyDown}
        onContextMenu={(event) => event.preventDefault()}
      />
      </div>
      <p className="muted hint symbol-status">
        {cursor && <span className="symbol-cursor">{`X ${mm(cursor.x)}  Y ${mm(cursor.y)} mm · `}</span>}
        {t(`designer.symbol.hint.${tool}`)}
      </p>
      {table && (
        <PinTable
          pins={value.pins}
          onClose={() => setTable(false)}
          onApply={(pins) => {
            change({ ...value, pins });
            setSelected(null);
            setTable(false);
          }}
        />
      )}
      {problem && (
        <p className="sim-warning" data-testid="symbol-problem">
          {t(`designer.symbol.problem.${problem.code}`, { number: problem.detail })}
        </p>
      )}
      {pin && (
        <fieldset className="track-settings" aria-label={t("designer.symbol.pin")}>
          <legend>{t("designer.symbol.pin")}</legend>
          <div className="field-pair">
            <label className="field">
              <span>{t("designer.symbol.pinNumber")}</span>
              <input value={pin.number} maxLength={16} onChange={(event) => setPin({ number: event.target.value })} />
            </label>
            <label className="field">
              <span>{t("designer.symbol.pinName")}</span>
              <input value={pin.name} maxLength={40} onChange={(event) => setPin({ name: event.target.value })} />
            </label>
          </div>
          <div className="field-pair">
            <label className="field">
              <span>{t("designer.symbol.pinKind")}</span>
              <select value={pin.kind} onChange={(event) => setPin({ kind: event.target.value as PinKind })}>
                {PIN_KINDS.map((kind) => (
                  <option key={kind} value={kind}>
                    {t(`designer.symbol.kinds.${kind}`)}
                  </option>
                ))}
              </select>
            </label>
            <label className="field">
              <span>{t("designer.symbol.pinStyle")}</span>
              <select value={pin.style ?? "line"} onChange={(event) => setPin({ style: event.target.value as PinStyle })}>
                {PIN_STYLES.map((style) => (
                  <option key={style} value={style}>
                    {t(`designer.symbol.styles.${style}`)}
                  </option>
                ))}
              </select>
            </label>
          </div>
          <div className="field-pair">
            <label className="field">
              <span>{t("designer.symbol.pinDirection")}</span>
              <select value={pin.direction} onChange={(event) => setPin({ direction: event.target.value as PinDirection })}>
                {DIRECTIONS.map((direction) => (
                  <option key={direction} value={direction}>
                    {t(`designer.symbol.directions.${direction}`)}
                  </option>
                ))}
              </select>
            </label>
            <label className="field">
              <span>{t("designer.symbol.pinLength")}</span>
              <select value={pin.length} onChange={(event) => setPin({ length: Number(event.target.value) })}>
                {[...new Set([...PIN_LENGTHS, pin.length])].map((length) => (
                  <option key={length} value={length}>
                    {mm(length)} mm
                  </option>
                ))}
              </select>
            </label>
          </div>
          <div className="field-pair">
            {(["x", "y"] as const).map((axis) => (
              <label className="field" key={`${selected?.index}-${axis}-${pin.at[axis]}`}>
                <span>{t(`designer.pinTable.${axis}`)}</span>
                <input
                  inputMode="decimal"
                  defaultValue={mm(pin.at[axis])}
                  onBlur={(event) => {
                    const value = pinCoordinate(event.target.value);
                    if (value !== null && value !== pin.at[axis]) setPin({ at: { ...pin.at, [axis]: value } });
                  }}
                />
              </label>
            ))}
          </div>
          <label className="check-row">
            <input type="checkbox" checked={pin.hide_name} onChange={(event) => setPin({ hide_name: event.target.checked })} />
            <span>{t("designer.symbol.hideName")}</span>
          </label>
          <label className="check-row">
            <input type="checkbox" checked={pin.hide_number} onChange={(event) => setPin({ hide_number: event.target.checked })} />
            <span>{t("designer.symbol.hideNumber")}</span>
          </label>
        </fieldset>
      )}
      {graphic && (
        <fieldset className="track-settings" aria-label={t("designer.symbol.shape")}>
          <legend>{t(`designer.symbol.tool.${graphic.type}`)}</legend>
          {graphic.type === "text" && (
            <>
              <label className="field">
                <span>{t("designer.symbol.text")}</span>
                <input value={graphic.text} maxLength={100} onChange={(event) => setGraphic({ ...graphic, text: event.target.value })} />
              </label>
              <label className="field">
                <span>{t("designer.symbol.textSize")}</span>
                <select value={graphic.size} onChange={(event) => setGraphic({ ...graphic, size: Number(event.target.value) })}>
                  {[GRID / 2, (GRID * 3) / 4, GRID, 2 * GRID].map((size) => (
                    <option key={size} value={size}>
                      {mm(size)} mm
                    </option>
                  ))}
                </select>
              </label>
            </>
          )}
          {(graphic.type === "circle" || graphic.type === "polygon") && (
            <label className="check-row">
              <input type="checkbox" checked={graphic.filled} onChange={(event) => setGraphic({ ...graphic, filled: event.target.checked })} />
              <span>{t("designer.symbol.filled")}</span>
            </label>
          )}
          {graphic.type === "arc" && (
            <div className="field-pair">
              <label className="field">
                <span>{t("designer.symbol.startAngle")}</span>
                <input inputMode="numeric" value={graphic.start_deg} onChange={(event) => setGraphic({ ...graphic, start_deg: Math.round(Number(event.target.value) || 0) })} />
              </label>
              <label className="field">
                <span>{t("designer.symbol.endAngle")}</span>
                <input inputMode="numeric" value={graphic.end_deg} onChange={(event) => setGraphic({ ...graphic, end_deg: Math.round(Number(event.target.value) || 0) })} />
              </label>
            </div>
          )}
          <p className="muted hint">{t("designer.symbol.shapeHint")}</p>
        </fieldset>
      )}
    </div>
  );
}
