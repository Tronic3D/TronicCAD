// A small 3D picture of a package for the check list, drawn with Canvas 2D:
// the triangles of the backend's body, turned by the user, seen from above
// at an angle, far faces first, each shaded by its normal. Pure functions.
import type { ColoredMesh } from "../api/backend";

/** A triangle as it is drawn: corners on the canvas, depth and colour. */
export interface DrawnFace {
  points: [number, number][];
  depth: number;
  color: string;
}

/** Light from the upper left front, in view space. */
const LIGHT = (() => {
  const l = [-0.35, 0.5, 0.8];
  const length = Math.hypot(l[0]!, l[1]!, l[2]!);
  return l.map((v) => v / length) as [number, number, number];
})();

/**
 * The faces of the meshes as seen with the given turn about the vertical
 * (`yaw`) and tilt from straight above (`pitch`), both in radians, fitted
 * into `width` × `height`. Faces turned away are left out.
 */
export function projectMeshes(meshes: ColoredMesh[], yaw: number, pitch: number, width: number, height: number, margin = 8): DrawnFace[] {
  const [cy, sy, cp, sp] = [Math.cos(yaw), Math.sin(yaw), Math.cos(pitch), Math.sin(pitch)];
  // World (x, y up on the board, z up from it) into view: x right, y up, z towards the viewer.
  const view = (x: number, y: number, z: number): [number, number, number] => {
    const rx = x * cy - y * sy;
    const ry = x * sy + y * cy;
    return [rx, ry * cp + z * sp, -ry * sp + z * cp];
  };
  const corners: [number, number, number][] = [];
  for (const { mesh } of meshes) {
    for (let i = 0; i + 2 < mesh.positions.length; i += 3) {
      corners.push(view(mesh.positions[i]!, mesh.positions[i + 1]!, mesh.positions[i + 2]!));
    }
  }
  if (corners.length === 0) return [];
  const xs = corners.map((c) => c[0]);
  const ys = corners.map((c) => c[1]);
  const [minX, maxX, minY, maxY] = [Math.min(...xs), Math.max(...xs), Math.min(...ys), Math.max(...ys)];
  const scale = Math.min((width - 2 * margin) / Math.max(maxX - minX, 1e-6), (height - 2 * margin) / Math.max(maxY - minY, 1e-6));
  const ox = width / 2 - ((minX + maxX) / 2) * scale;
  const oy = height / 2 + ((minY + maxY) / 2) * scale;
  const faces: DrawnFace[] = [];
  let index = 0;
  for (const { color, mesh } of meshes) {
    for (let i = 0; i + 8 < mesh.positions.length; i += 9) {
      const a = corners[index]!;
      const b = corners[index + 1]!;
      const c = corners[index + 2]!;
      index += 3;
      // The face normal in view space, from its corners.
      const u = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
      const v = [c[0] - a[0], c[1] - a[1], c[2] - a[2]];
      const n = [u[1]! * v[2]! - u[2]! * v[1]!, u[2]! * v[0]! - u[0]! * v[2]!, u[0]! * v[1]! - u[1]! * v[0]!];
      const length = Math.hypot(n[0]!, n[1]!, n[2]!);
      if (length === 0 || n[2]! <= 0) continue;
      const light = Math.max(0, (n[0]! * LIGHT[0] + n[1]! * LIGHT[1] + n[2]! * LIGHT[2]) / length);
      const shade = 0.4 + 0.6 * light;
      const [r, g, bl] = color.map((channel) => Math.round(Math.min(255, channel * shade)));
      faces.push({
        points: [a, b, c].map(([x, y]) => [ox + x * scale, oy - y * scale]),
        depth: (a[2] + b[2] + c[2]) / 3,
        color: `rgb(${r},${g},${bl})`,
      });
    }
  }
  return faces.sort((p, q) => p.depth - q.depth);
}
