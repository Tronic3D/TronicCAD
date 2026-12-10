import type { PadDef } from "../designer/model";
import { drawBodyPicture, drawFootprintPicture } from "./draw";
import type { BodySpec, FootprintGraphic } from "./types";

function Picture(props: { width: number; height: number; label: string; testId: string; draw: (ctx: CanvasRenderingContext2D) => void }) {
  const draw = (element: HTMLCanvasElement | null) => {
    const ctx = element?.getContext("2d");
    if (!element || !ctx) return;
    const ratio = window.devicePixelRatio || 1;
    element.width = props.width * ratio;
    element.height = props.height * ratio;
    ctx.setTransform(ratio, 0, 0, ratio, 0, 0);
    props.draw(ctx);
  };
  return <canvas ref={draw} className="part-preview" style={{ width: props.width, height: props.height }} role="img" aria-label={props.label} data-testid={props.testId} />;
}

/** The pads and the print of a footprint from above. */
export function FootprintPicture(props: { pads: PadDef[]; graphics: FootprintGraphic[]; label: string; width?: number; height?: number }) {
  const width = props.width ?? 220;
  const height = props.height ?? 140;
  return <Picture width={width} height={height} label={props.label} testId="footprint-picture" draw={(ctx) => drawFootprintPicture(ctx, width, height, props.pads, props.graphics)} />;
}

/** The 3D body over the pads, seen at an angle. */
export function BodyPicture(props: { pads: PadDef[]; body: BodySpec; label: string; width?: number; height?: number }) {
  const width = props.width ?? 220;
  const height = props.height ?? 140;
  return <Picture width={width} height={height} label={props.label} testId="body-picture" draw={(ctx) => drawBodyPicture(ctx, width, height, props.pads, props.body)} />;
}
