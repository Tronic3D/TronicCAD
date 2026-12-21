// The outline of a pad: rectangle, circle or oblong, the rectangle also with
// rounded corners or sides of different length, all of them at any angle.
// The same rules as `pad_area` in crates/tronic-pcb/src/model.rs.

interface Xy {
  x: number;
  y: number;
}

/** What makes a pad differ from its plain shape; missing means none. */
export interface PadForm {
  /** Radius of the corners in nanometres. */
  corner?: number;
  /** How much wider the bottom is than the top, in nanometres. */
  taper_x?: number;
  /** How much higher the right side is than the left. */
  taper_y?: number;
  /** Turned clockwise, in thousandths of a degree. */
  angle?: number;
  /** Further copper of a composed pad: polygons about its position. They do not turn with the angle. */
  extra?: Xy[][];
}

/** A slot as wide as the drill; the longer side of `size` is its length. */
export interface PadSlot {
  size: Xy;
  /** Turned clockwise, in thousandths of a degree. */
  angle?: number;
}

export interface PadHole {
  drill: number | null;
  slot?: PadSlot | null;
}

export interface PadOutline extends PadForm {
  slot?: PadSlot | null;
  at: Xy;
  size: Xy;
  shape: "rect" | "round" | "oblong";
}

export const PAD_KINDS = ["rect", "rounded", "trapezoid", "round", "oblong"] as const;
/** The shape as a user names it. */
export type PadLook = (typeof PAD_KINDS)[number];

export function padLook(pad: PadOutline): PadLook {
  if (pad.shape !== "rect") return pad.shape;
  if (pad.taper_x || pad.taper_y) return "trapezoid";
  return pad.corner ? "rounded" : "rect";
}

/** A pad without the parts of its form that are nothing. */
export function tidyForm<T extends PadForm>(pad: T): T {
  const next = { ...pad };
  for (const key of ["corner", "taper_x", "taper_y", "angle"] as const) if (!next[key]) delete next[key];
  if (!next.extra?.length) delete next.extra;
  const hole = next as { slot?: unknown };
  if (!hole.slot) delete hole.slot;
  return next;
}

/** The form cut back to what the backend accepts for this size. */
export function fitForm<T extends PadOutline>(pad: T): T {
  const within = (value: number, most: number) => Math.max(-most, Math.min(most, value));
  return tidyForm({
    ...pad,
    corner: pad.shape === "rect" ? Math.max(0, Math.min(pad.corner ?? 0, Math.floor(Math.min(pad.size.x, pad.size.y) / 2))) : 0,
    taper_x: pad.shape === "rect" ? within(pad.taper_x ?? 0, Math.floor(1.8 * pad.size.x)) : 0,
    taper_y: pad.shape === "rect" ? within(pad.taper_y ?? 0, Math.floor(1.8 * pad.size.y)) : 0,
    angle: pad.shape === "round" ? 0 : (pad.angle ?? 0) % 360_000,
  });
}

/** The pad changed to another shape, with usual values to start from. */
export function withLook<T extends PadOutline>(pad: T, look: PadLook): T {
  const bare = { ...pad, corner: 0, taper_x: 0, taper_y: 0 };
  const small = Math.min(pad.size.x, pad.size.y);
  switch (look) {
    case "rounded":
      return fitForm({ ...bare, shape: "rect", corner: Math.min(250_000, Math.round(small / 4)) });
    case "trapezoid":
      return fitForm({ ...bare, shape: "rect", taper_x: Math.round(pad.size.x / 2) });
    default:
      return fitForm({ ...bare, shape: look });
  }
}

const mapExtra = (pad: PadForm, change: (p: Xy) => Xy) => pad.extra?.map((polygon) => polygon.map(change));

/** A quarter turn clockwise: the sides swap. */
export function quarterTurn<T extends PadOutline>(pad: T): T {
  return tidyForm({ ...pad, size: { x: pad.size.y, y: pad.size.x }, taper_x: pad.taper_y ?? 0, taper_y: -(pad.taper_x ?? 0), extra: mapExtra(pad, (p) => ({ x: 0 - p.y, y: p.x })), slot: pad.slot && { ...pad.slot, size: { x: pad.slot.size.y, y: pad.slot.size.x } } });
}

/** Mirrored left to right, about its own middle. */
export function mirrorForm<T extends PadOutline>(pad: T): T {
  return tidyForm({ ...pad, taper_y: -(pad.taper_y ?? 0), angle: -(pad.angle ?? 0), extra: mapExtra(pad, (p) => ({ x: 0 - p.x, y: p.y })), slot: pad.slot && { ...pad.slot, angle: -(pad.slot.angle ?? 0) } });
}

/** The length of the slot, 0 for a round hole. */
export const slotLength = (pad: PadHole): number => (pad.slot ? Math.max(pad.slot.size.x, pad.slot.size.y) : 0);

/** The pad with a slot of this length, or a round hole where it is no longer than the drill. */
export function withSlot<T extends PadOutline & PadHole>(pad: T, length: number): T {
  if (!pad.drill || length <= pad.drill) return tidyForm({ ...pad, slot: undefined });
  const lying = pad.slot ? pad.slot.size.x >= pad.slot.size.y : pad.size.x >= pad.size.y;
  const angle = pad.slot ? pad.slot.angle : pad.angle;
  return { ...pad, slot: { size: lying ? { x: length, y: pad.drill } : { x: pad.drill, y: length }, ...(angle ? { angle } : {}) } };
}

/** The slot kept in step with the drill, which is its width. */
export const fitSlot = <T extends PadOutline & PadHole>(pad: T): T => (pad.slot ? withSlot(pad, slotLength(pad)) : pad);

/** How far each end of the hole lies from its middle, in nanometres. */
export function holeReach(pad: PadHole): Xy {
  const half = Math.max(0, slotLength(pad) - (pad.drill ?? 0)) / 2;
  if (!pad.slot || !half) return { x: 0, y: 0 };
  const angle = ((pad.slot.angle ?? 0) / 1000) * (Math.PI / 180) + (pad.slot.size.y > pad.slot.size.x ? Math.PI / 2 : 0);
  return { x: half * Math.cos(angle), y: half * Math.sin(angle) };
}

/** Adds the hole to the current path: a circle, or a slot. `least` is the smallest radius to draw. */
export function traceHole(ctx: CanvasRenderingContext2D, pad: PadHole, x: number, y: number, scale: number, least = 0) {
  const reach = holeReach(pad);
  traceCapsule(ctx, x - reach.x * scale, y - reach.y * scale, x + reach.x * scale, y + reach.y * scale, Math.max(((pad.drill ?? 0) * scale) / 2, least));
}

/** A circle drawn along the way from a to b. */
export function traceCapsule(ctx: CanvasRenderingContext2D, ax: number, ay: number, bx: number, by: number, r: number) {
  if (ax === bx && ay === by) {
    ctx.arc(ax, ay, r, 0, Math.PI * 2);
    return;
  }
  const along = Math.atan2(by - ay, bx - ax);
  ctx.arc(bx, by, r, along - Math.PI / 2, along + Math.PI / 2);
  ctx.arc(ax, ay, r, along + Math.PI / 2, along + Math.PI * 1.5);
  ctx.closePath();
}

const isPlain = (pad: PadForm) => !pad.corner && !pad.taper_x && !pad.taper_y && !pad.angle;

/** The sharp corners about the middle, and the radius that rounds them. */
function corners(pad: PadOutline): { points: Xy[]; radius: number } {
  const limit = (value: number, side: number) => Math.max(-1.8 * side, Math.min(1.8 * side, value));
  const { x: w, y: h } = pad.size;
  const rect = pad.shape === "rect";
  const tx = rect ? limit(pad.taper_x ?? 0, w) : 0;
  const ty = rect ? limit(pad.taper_y ?? 0, h) : 0;
  const half = Math.min(w, h) / 2;
  const most = tx || ty ? Math.max(0, Math.min(w - Math.abs(tx) / 2, h - Math.abs(ty) / 2) * 0.4) : half;
  const radius = rect ? Math.min(Math.max(pad.corner ?? 0, 0), most) : half;
  const angle = ((pad.angle ?? 0) / 1000) * (Math.PI / 180);
  const [sin, cos] = [Math.sin(angle), Math.cos(angle)];
  const points = [
    { x: -(w / 2 - tx / 4), y: -(h / 2 - ty / 4) },
    { x: w / 2 - tx / 4, y: -(h / 2 + ty / 4) },
    { x: w / 2 + tx / 4, y: h / 2 + ty / 4 },
    { x: -(w / 2 + tx / 4), y: h / 2 - ty / 4 },
  ].map((p) => ({ x: p.x * cos - p.y * sin, y: p.x * sin + p.y * cos }));
  return { points, radius };
}

/** Adds the outline to the current path, its middle at (x, y), `scale` units per nanometre. */
export function tracePad(ctx: CanvasRenderingContext2D, pad: PadOutline, x: number, y: number, scale: number) {
  traceShape(ctx, pad, x, y, scale);
  for (const polygon of pad.extra ?? []) {
    // All the same way round as the shape, so that overlapping copper adds up.
    const area = polygon.reduce((sum, p, i) => {
      const q = polygon[(i + 1) % polygon.length] as Xy;
      return sum + p.x * q.y - p.y * q.x;
    }, 0);
    (area < 0 ? [...polygon].reverse() : polygon).forEach((p, i) => {
      if (i === 0) ctx.moveTo(x + p.x * scale, y + p.y * scale);
      else ctx.lineTo(x + p.x * scale, y + p.y * scale);
    });
    ctx.closePath();
  }
}

function traceShape(ctx: CanvasRenderingContext2D, pad: PadOutline, x: number, y: number, scale: number) {
  const w = pad.size.x * scale;
  const h = pad.size.y * scale;
  if (pad.shape === "round") {
    ctx.arc(x, y, w / 2, 0, Math.PI * 2);
    return;
  }
  if (isPlain(pad)) {
    if (pad.shape === "rect") ctx.rect(x - w / 2, y - h / 2, w, h);
    else ctx.roundRect(x - w / 2, y - h / 2, w, h, Math.min(w, h) / 2);
    return;
  }
  const { points, radius } = corners(pad);
  const at = (i: number) => {
    const p = points[i % 4] as Xy;
    return { x: x + p.x * scale, y: y + p.y * scale };
  };
  // From the middle of one side, so that every corner can be rounded.
  const [first, second] = [at(0), at(1)];
  ctx.moveTo((first.x + second.x) / 2, (first.y + second.y) / 2);
  for (let i = 1; i <= 4; i++) {
    const [corner, next] = [at(i), at(i + 1)];
    if (radius > 0) ctx.arcTo(corner.x, corner.y, (corner.x + next.x) / 2, (corner.y + next.y) / 2, radius * scale);
    else ctx.lineTo(corner.x, corner.y);
  }
  ctx.closePath();
}

/** The box around a pad in nanometres. */
export function padBounds(pad: PadOutline): { minX: number; minY: number; maxX: number; maxY: number } {
  let halfX = pad.size.x / 2;
  let halfY = pad.shape === "round" ? halfX : pad.size.y / 2;
  if (pad.shape !== "round" && !isPlain(pad)) {
    const { points, radius } = corners(pad);
    // Rounded corners of a rectangle reach less far when it stands at an angle.
    const angle = ((pad.angle ?? 0) / 1000) * (Math.PI / 180);
    const less = pad.taper_x || pad.taper_y ? 0 : radius * (Math.abs(Math.sin(angle)) + Math.abs(Math.cos(angle)) - 1);
    halfX = Math.max(...points.map((p) => Math.abs(p.x))) - less;
    halfY = Math.max(...points.map((p) => Math.abs(p.y))) - less;
  }
  const extra = (pad.extra ?? []).flat();
  return {
    minX: pad.at.x + Math.min(-halfX, ...extra.map((p) => p.x)),
    minY: pad.at.y + Math.min(-halfY, ...extra.map((p) => p.y)),
    maxX: pad.at.x + Math.max(halfX, ...extra.map((p) => p.x)),
    maxY: pad.at.y + Math.max(halfY, ...extra.map((p) => p.y)),
  };
}

/** Whether a point lies on the pad or within `tolerance` of its sides. */
export function onPad(pad: PadOutline, p: Xy, tolerance = 0): boolean {
  const angle = (-(pad.angle ?? 0) / 1000) * (Math.PI / 180);
  const [dx, dy] = [p.x - pad.at.x, p.y - pad.at.y];
  const x = dx * Math.cos(angle) - dy * Math.sin(angle);
  const y = dx * Math.sin(angle) + dy * Math.cos(angle);
  const { x: w, y: h } = pad.size;
  const halfX = w / 2 + ((pad.taper_x ?? 0) / 2) * (h ? y / h : 0);
  const halfY = h / 2 + ((pad.taper_y ?? 0) / 2) * (w ? x / w : 0);
  if (Math.abs(x) <= halfX + tolerance && Math.abs(y) <= halfY + tolerance) return true;
  return (pad.extra ?? []).some((polygon) => within(polygon, { x: dx, y: dy }));
}

function within(polygon: Xy[], p: Xy): boolean {
  let inside = false;
  polygon.forEach((a, i) => {
    const b = polygon[(i + 1) % polygon.length] as Xy;
    if (a.y > p.y !== b.y > p.y && p.x < ((b.x - a.x) * (p.y - a.y)) / (b.y - a.y) + a.x) inside = !inside;
  });
  return inside;
}
