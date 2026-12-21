import { ReactNode, useEffect, useMemo, useRef, useState } from "react";
import { MM } from "../pcb/geometry";
import type { BoardView } from "../pcb/types";
import { boundsOf, Camera, eyePosition, fitted, panned, radiusOf, rotated, viewProjection, zoomed } from "./camera";
import { Renderer } from "./renderer";
import { faceRect, paintFace } from "./texture";
import type { Scene } from "./types";

const NO_HIGHLIGHTS: ReadonlySet<number> = new Set();

/**
 * A small 3D view of a scene, turned with the mouse and zoomed with the
 * wheel, such as one footprint with its model in the footprint editor.
 * Without graphics support it shows `fallback`.
 */
export function ScenePreview(props: { scene: Scene; board: BoardView; label: string; fallback?: ReactNode; className?: string }) {
  const { scene, board } = props;
  const canvas = useRef<HTMLCanvasElement | null>(null);
  const renderer = useRef<Renderer | null>(null);
  const [usable, setUsable] = useState(true);
  const [generation, setGeneration] = useState(0);
  const [size, setSize] = useState({ width: 1, height: 1 });
  const [camera, setCamera] = useState<Camera | null>(null);

  const bounds = useMemo(
    () => boundsOf([scene.board.positions, ...scene.parts.flatMap((part) => part.meshes.map((item) => item.mesh.positions))]),
    [scene],
  );
  const radius = radiusOf(bounds);
  const aspect = size.width / Math.max(size.height, 1);

  useEffect(() => {
    const element = canvas.current;
    if (!element) return;
    const create = () => {
      const gl = element.getContext("webgl2", { antialias: true, preserveDrawingBuffer: true, stencil: true });
      if (!gl) {
        setUsable(false);
        return;
      }
      try {
        renderer.current = new Renderer(gl);
        setUsable(true);
        setGeneration((count) => count + 1);
      } catch {
        setUsable(false);
      }
    };
    const onLost = (event: Event) => {
      event.preventDefault();
      renderer.current = null;
    };
    element.addEventListener("webglcontextlost", onLost);
    element.addEventListener("webglcontextrestored", create);
    create();
    return () => {
      element.removeEventListener("webglcontextlost", onLost);
      element.removeEventListener("webglcontextrestored", create);
      renderer.current = null;
    };
  }, []);

  useEffect(() => {
    const element = canvas.current;
    if (!element || typeof ResizeObserver === "undefined") return;
    const observer = new ResizeObserver(() => {
      const ratio = window.devicePixelRatio || 1;
      const width = Math.max(Math.round(element.clientWidth * ratio), 1);
      const height = Math.max(Math.round(element.clientHeight * ratio), 1);
      element.width = width;
      element.height = height;
      setSize({ width, height });
    });
    observer.observe(element);
    return () => observer.disconnect();
  }, []);

  // A first camera once the size is known; a changed footprint keeps the view.
  const hasSize = size.width > 1;
  useEffect(() => {
    if (hasSize) setCamera((current) => current ?? fitted(bounds, aspect, "iso", true));
  }, [bounds, hasSize, aspect]);

  useEffect(() => {
    renderer.current?.setScene(scene);
  }, [scene, generation]);

  // The pads and print go on the plate that stands in for a board.
  useEffect(() => {
    if (!renderer.current) return;
    const face = { ...board, outline: scene.outline.map(([x, y]) => ({ x: Math.round(x * MM), y: Math.round(-y * MM) })) };
    const rect = faceRect(face);
    if (rect) renderer.current.setFaces(rect, paintFace(face, rect, false), paintFace(face, rect, true));
    else renderer.current.setFaces(null, null, null);
  }, [board, scene, generation]);

  useEffect(() => {
    if (!camera || !renderer.current) return;
    renderer.current.setHighlights(null, NO_HIGHLIGHTS);
    renderer.current.render(viewProjection(camera, aspect, radius), eyePosition(camera), true);
  }, [camera, aspect, radius, scene, board, size, generation]);

  const drag = useRef<{ x: number; y: number; pan: boolean } | null>(null);
  useEffect(() => {
    const element = canvas.current;
    if (!element) return;
    const onWheel = (event: WheelEvent) => {
      event.preventDefault();
      setCamera((current) => current && zoomed(current, Math.exp(event.deltaY * 0.001), radius));
    };
    element.addEventListener("wheel", onWheel, { passive: false });
    return () => element.removeEventListener("wheel", onWheel);
  }, [radius]);

  if (!usable) return <>{props.fallback ?? null}</>;
  return (
    <canvas
      ref={canvas}
      className={props.className ?? "scene-preview"}
      role="img"
      aria-label={props.label}
      tabIndex={0}
      onPointerDown={(event) => {
        event.currentTarget.setPointerCapture(event.pointerId);
        drag.current = { x: event.clientX, y: event.clientY, pan: event.button !== 0 || event.shiftKey };
      }}
      onPointerMove={(event) => {
        const state = drag.current;
        if (!state) return;
        const dx = event.clientX - state.x;
        const dy = event.clientY - state.y;
        drag.current = { ...state, x: event.clientX, y: event.clientY };
        const height = event.currentTarget.clientHeight;
        setCamera((current) => current && (state.pan ? panned(current, dx, dy, height) : rotated(current, dx, dy)));
      }}
      onPointerUp={() => {
        drag.current = null;
      }}
      onDoubleClick={() => setCamera(fitted(bounds, aspect, "iso", true))}
    />
  );
}
