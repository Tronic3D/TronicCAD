// The manufacturing files as the export writes them, read back with
// TronicCAD's own reader and drawn layer by layer. What is shown comes from
// the files, not from the board. Specification: docs/specs/next-version.md, N3.
import { PointerEvent, useCallback, useEffect, useLayoutEffect, useRef, useState, WheelEvent } from "react";
import { useTranslation } from "react-i18next";
import { backend } from "../api/backend";
import { traceCapsule } from "../pcb/padShape";
import type { Point } from "../schematic/types";
import {
  Camera,
  distanceMm,
  extent,
  layerColor,
  layerTitle,
  NM_PER_MM,
  paintObject,
  paintOrder,
  toBoard,
  toScreen,
  ViewSide,
  visibleAtStart,
} from "./draw";
import type { GerberPreview, Layer, Mismatch } from "./types";

const BACKGROUND = "#0b1014";

export function GerberViewer(props: { onClose: () => void; onError: (error: unknown) => void }) {
  const { t } = useTranslation();
  const { onClose, onError } = props;
  const [preview, setPreview] = useState<GerberPreview | null>(null);
  const [side, setSide] = useState<ViewSide>("top");
  const [shown, setShown] = useState<ReadonlySet<string>>(new Set());
  const [measuring, setMeasuring] = useState(false);
  const [measure, setMeasure] = useState<{ a: Point; b: Point | null } | null>(null);
  const [marked, setMarked] = useState<Point | null>(null);
  const canvasRef = useRef<HTMLCanvasElement>(null);
  const camera = useRef<Camera>({ scale: 8, ox: 0, oy: 0 });
  const size = useRef({ width: 800, height: 500 });
  const drag = useRef<{ x: number; y: number; ox: number; oy: number } | null>(null);
  const [, redraw] = useState(0);
  const sideRef = useRef(side);
  sideRef.current = side;
  const fitted = useRef(false);

  useEffect(() => {
    backend.pcb
      .gerberPreview()
      .then((result) => {
        setPreview(result);
        setShown(new Set(result.layers.filter((layer) => visibleAtStart(layer, "top")).map((layer) => layer.name)));
      })
      .catch((error) => {
        onError(error);
        onClose();
      });
  }, [onClose, onError]);

  useEffect(() => {
    const onKey = (event: KeyboardEvent) => {
      if (event.key !== "Escape") return;
      if (measure) setMeasure(null);
      else onClose();
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [measure, onClose]);

  const fit = useCallback(() => {
    const box = preview ? extent(preview.layers) : null;
    const { width, height } = size.current;
    if (!box) return;
    const w = (box.max.x - box.min.x) / NM_PER_MM || 1;
    const h = (box.max.y - box.min.y) / NM_PER_MM || 1;
    const scale = Math.min((width - 40) / w, (height - 40) / h);
    const cx = (box.min.x + box.max.x) / 2 / NM_PER_MM;
    const cy = (box.min.y + box.max.y) / 2 / NM_PER_MM;
    camera.current = {
      scale,
      ox: sideRef.current === "bottom" ? width / 2 + cx * scale : width / 2 - cx * scale,
      oy: height / 2 - cy * scale,
    };
    redraw((n) => n + 1);
  }, [preview]);

  // Size of the drawing area, and fitting once the files are there.
  useLayoutEffect(() => {
    const canvas = canvasRef.current;
    if (!canvas || typeof ResizeObserver === "undefined") return;
    const observe = new ResizeObserver(() => {
      const box = canvas.getBoundingClientRect();
      size.current = { width: box.width, height: box.height };
      const ratio = window.devicePixelRatio || 1;
      canvas.width = Math.round(box.width * ratio);
      canvas.height = Math.round(box.height * ratio);
      if (!fitted.current && box.width > 0) {
        fitted.current = true;
        fit();
      } else redraw((n) => n + 1);
    });
    observe.observe(canvas);
    return () => observe.disconnect();
  }, [preview, fit]);

  // Painting: each layer on its own surface, so that clear objects only
  // remove material of their own layer.
  useEffect(() => {
    const canvas = canvasRef.current;
    const ctx = canvas?.getContext("2d");
    if (!canvas || !ctx || !preview) return;
    const ratio = window.devicePixelRatio || 1;
    const { width, height } = size.current;
    ctx.setTransform(ratio, 0, 0, ratio, 0, 0);
    ctx.globalCompositeOperation = "source-over";
    ctx.globalAlpha = 1;
    ctx.fillStyle = BACKGROUND;
    ctx.fillRect(0, 0, width, height);
    const surface = document.createElement("canvas");
    surface.width = canvas.width;
    surface.height = canvas.height;
    const own = surface.getContext("2d");
    if (!own) return;
    for (const layer of paintOrder(preview.layers, side)) {
      if (!shown.has(layer.name)) continue;
      const content = layer.content;
      const color = layerColor(layer);
      if (content.format === "drill") {
        // Holes go through everything.
        ctx.globalAlpha = 1;
        for (const hole of content.holes) {
          const [x, y] = toScreen(camera.current, side, hole.at);
          const [toX, toY] = hole.to ? toScreen(camera.current, side, hole.to) : [x, y];
          ctx.beginPath();
          traceCapsule(ctx, x, y, toX, toY, Math.max((hole.diameter / 2 / NM_PER_MM) * camera.current.scale, 1));
          ctx.fillStyle = BACKGROUND;
          ctx.fill();
          ctx.lineWidth = 1;
          ctx.strokeStyle = color;
          ctx.stroke();
        }
        continue;
      }
      if (content.format !== "gerber") continue;
      own.setTransform(ratio, 0, 0, ratio, 0, 0);
      own.globalCompositeOperation = "source-over";
      own.clearRect(0, 0, width, height);
      own.fillStyle = color;
      own.strokeStyle = color;
      for (const object of content.objects) paintObject(own, camera.current, side, content.apertures, object);
      ctx.setTransform(1, 0, 0, 1, 0, 0);
      ctx.globalAlpha = layer.kind === "copper" || layer.kind === "mask" || layer.kind === "paste" ? 0.72 : 1;
      ctx.drawImage(surface, 0, 0);
      ctx.setTransform(ratio, 0, 0, ratio, 0, 0);
    }
    ctx.globalAlpha = 1;
    if (marked) {
      const [x, y] = toScreen(camera.current, side, marked);
      ctx.beginPath();
      ctx.arc(x, y, 14, 0, Math.PI * 2);
      ctx.lineWidth = 2;
      ctx.strokeStyle = "#ff4d4d";
      ctx.stroke();
    }
    if (measure) {
      const [ax, ay] = toScreen(camera.current, side, measure.a);
      ctx.fillStyle = "#ffffff";
      ctx.fillRect(ax - 3, ay - 3, 6, 6);
      if (measure.b) {
        const [bx, by] = toScreen(camera.current, side, measure.b);
        ctx.beginPath();
        ctx.moveTo(ax, ay);
        ctx.lineTo(bx, by);
        ctx.lineWidth = 1.5;
        ctx.strokeStyle = "#ffffff";
        ctx.setLineDash([6, 4]);
        ctx.stroke();
        ctx.setLineDash([]);
        ctx.fillRect(bx - 3, by - 3, 6, 6);
      }
    }
    canvas.dataset.camera = JSON.stringify(camera.current);
  });

  const point = (event: PointerEvent<HTMLCanvasElement>): Point => {
    const box = event.currentTarget.getBoundingClientRect();
    return toBoard(camera.current, side, event.clientX - box.left, event.clientY - box.top);
  };

  const onPointerDown = (event: PointerEvent<HTMLCanvasElement>) => {
    if (measuring && event.button === 0) {
      const p = point(event);
      setMeasure((last) => (!last || last.b ? { a: p, b: null } : { a: last.a, b: p }));
      return;
    }
    event.currentTarget.setPointerCapture(event.pointerId);
    drag.current = { x: event.clientX, y: event.clientY, ox: camera.current.ox, oy: camera.current.oy };
  };

  const onPointerMove = (event: PointerEvent<HTMLCanvasElement>) => {
    const start = drag.current;
    if (!start) return;
    camera.current = { ...camera.current, ox: start.ox + event.clientX - start.x, oy: start.oy + event.clientY - start.y };
    redraw((n) => n + 1);
  };

  const onWheel = (event: WheelEvent<HTMLCanvasElement>) => {
    const box = event.currentTarget.getBoundingClientRect();
    const x = event.clientX - box.left;
    const y = event.clientY - box.top;
    const factor = Math.exp(-event.deltaY * 0.0015);
    const { scale, ox, oy } = camera.current;
    const next = Math.min(Math.max(scale * factor, 0.5), 400);
    const k = next / scale;
    camera.current = { scale: next, ox: x - (x - ox) * k, oy: y - (y - oy) * k };
    redraw((n) => n + 1);
  };

  const show = (mismatch: Mismatch) => {
    const at = mismatch.at;
    if (!at) return;
    const { width, height } = size.current;
    const scale = Math.max(camera.current.scale, 20);
    const x = (at.x / NM_PER_MM) * scale;
    camera.current = { scale, ox: side === "bottom" ? width / 2 + x : width / 2 - x, oy: height / 2 - (at.y / NM_PER_MM) * scale };
    setMarked(at);
  };

  const switchSide = (next: ViewSide) => {
    if (next === side || !preview) return;
    // Keep what is in the middle of the view where it is.
    const { width, height } = size.current;
    const middle = toBoard(camera.current, side, width / 2, height / 2);
    const x = (middle.x / NM_PER_MM) * camera.current.scale;
    camera.current = { ...camera.current, ox: next === "bottom" ? width / 2 + x : width / 2 - x };
    setShown((current) => {
      const updated = new Set(current);
      for (const layer of preview.layers) {
        if (layer.kind !== "silk") continue;
        if (layer.side === next) updated.add(layer.name);
        else updated.delete(layer.name);
      }
      return updated;
    });
    setSide(next);
  };

  const toggle = (layer: Layer) =>
    setShown((current) => {
      const updated = new Set(current);
      if (updated.has(layer.name)) updated.delete(layer.name);
      else updated.add(layer.name);
      return updated;
    });

  const distance = measure?.b ? distanceMm(measure.a, measure.b) : null;
  const fixed = (value: number) => value.toFixed(3);

  return (
    <div className="modal-backdrop">
      <div className="modal gerber-viewer" role="dialog" aria-modal="true" aria-label={t("gerberView.title")}>
        <div className="gerber-head">
          <h2>{t("gerberView.title")}</h2>
          <p className="muted">{t("gerberView.intro")}</p>
        </div>
        {!preview ? (
          <p role="status">{t("gerberView.loading")}</p>
        ) : (
          <div className="gerber-body">
            <aside className="gerber-layers" aria-label={t("gerberView.layers")}>
              <ul>
                {preview.layers.map((layer) => (
                  <li key={layer.name}>
                    <label title={layer.name}>
                      <input
                        type="checkbox"
                        checked={shown.has(layer.name)}
                        disabled={layer.content.format === "error"}
                        onChange={() => toggle(layer)}
                      />
                      <span className="gerber-swatch" style={{ background: layerColor(layer) }} aria-hidden="true" />
                      <span>{layerTitle(t, layer)}</span>
                    </label>
                    {layer.content.format === "error" && (
                      <p className="gerber-error" role="alert">
                        {t(`gerberView.errors.${layer.content.code}`, { line: layer.content.line, detail: layer.content.detail })}
                      </p>
                    )}
                  </li>
                ))}
              </ul>
              <section className="gerber-mismatches" aria-label={t("gerberView.mismatchesTitle")}>
                <h3>{t("gerberView.mismatchesTitle")}</h3>
                {preview.mismatches.length === 0 ? (
                  <p className="gerber-clean" data-testid="gerber-clean">
                    {t("gerberView.noMismatch")}
                  </p>
                ) : (
                  <ul className="erc-list">
                    {preview.mismatches.map((mismatch, index) => (
                      <li key={index}>
                        <button type="button" className="erc-item erc-error" disabled={!mismatch.at} onClick={() => show(mismatch)}>
                          <span>{t(`gerberView.mismatch.${mismatch.code}`, { ...mismatch.params, file: mismatch.file })}</span>
                        </button>
                      </li>
                    ))}
                  </ul>
                )}
              </section>
            </aside>
            <div className="gerber-stage">
              <div className="gerber-tools" role="toolbar" aria-label={t("gerberView.tools")}>
                <div className="segmented" role="radiogroup" aria-label={t("gerberView.viewFrom")}>
                  {(["top", "bottom"] as const).map((option) => (
                    <button
                      key={option}
                      type="button"
                      role="radio"
                      aria-checked={side === option}
                      className={side === option ? "active" : ""}
                      onClick={() => switchSide(option)}
                    >
                      {t(`gerberView.from.${option}`)}
                    </button>
                  ))}
                </div>
                <button
                  type="button"
                  aria-pressed={measuring}
                  className={measuring ? "active" : ""}
                  onClick={() => {
                    setMeasuring((on) => !on);
                    setMeasure(null);
                  }}
                >
                  {t("gerberView.measure")}
                </button>
                <button type="button" onClick={fit}>
                  {t("gerberView.fit")}
                </button>
                <span className="gerber-readout" role="status" data-testid="gerber-distance">
                  {distance
                    ? t("gerberView.distance", { d: fixed(distance.d), dx: fixed(distance.dx), dy: fixed(distance.dy) })
                    : measuring
                      ? t("gerberView.measureHint")
                      : ""}
                </span>
              </div>
              <canvas
                ref={canvasRef}
                className="gerber-canvas"
                data-side={side}
                style={{ cursor: measuring ? "crosshair" : "grab" }}
                onPointerDown={onPointerDown}
                onPointerMove={onPointerMove}
                onPointerUp={() => (drag.current = null)}
                onWheel={onWheel}
              />
            </div>
          </div>
        )}
        <div className="modal-actions">
          <button type="button" className="primary" autoFocus onClick={onClose}>
            {t("common.close")}
          </button>
        </div>
      </div>
    </div>
  );
}
