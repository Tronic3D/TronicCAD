import { describe, expect, it } from "vitest";
import { MM } from "./geometry";
import { CURRENT_TABLE, currentFor, routeCorner } from "./traces";

const p = (x: number, y: number) => ({ x: x * MM, y: y * MM });

describe("track current", () => {
  it("has the published rows from 0.1 to 10 mm", () => {
    expect(CURRENT_TABLE).toHaveLength(20);
    expect(CURRENT_TABLE[0]?.amps[10]).toBe(0.4);
    expect(CURRENT_TABLE[9]?.amps[20]).toBe(2.8);
    expect(CURRENT_TABLE[19]?.amps[60]).toBe(20.9);
  });

  it("gives the table value for a width of the table", () => {
    expect(currentFor(1 * MM, 20)).toBe(2.8);
    expect(currentFor(0.3 * MM, 10)).toBe(0.9);
  });

  it("lies between the neighbouring rows for a width between them", () => {
    const amps = currentFor(0.25 * MM, 10) as number;
    expect(amps).toBeGreaterThan(0.7);
    expect(amps).toBeLessThan(0.9);
  });

  it("says nothing outside the table", () => {
    expect(currentFor(0.05 * MM, 10)).toBeNull();
    expect(currentFor(12 * MM, 10)).toBeNull();
  });
});

describe("track corners", () => {
  it("goes straight when the target is in line, whatever the corner", () => {
    for (const corner of ["45", "90", "arc"] as const) {
      expect(routeCorner(p(0, 0), p(5, 0), corner, MM)).toEqual([p(5, 0)]);
      expect(routeCorner(p(0, 0), p(0, 0), corner, MM)).toEqual([]);
    }
  });

  it("turns at 45 degrees after the longer straight", () => {
    expect(routeCorner(p(0, 0), p(10, 4), "45", MM)).toEqual([p(6, 0), p(10, 4)]);
    expect(routeCorner(p(0, 0), p(-4, -10), "45", MM)).toEqual([p(0, -6), p(-4, -10)]);
    expect(routeCorner(p(0, 0), p(5, 5), "45", MM)).toEqual([p(5, 5)]);
  });

  it("turns at a right angle in x first", () => {
    expect(routeCorner(p(0, 0), p(10, 4), "90", MM)).toEqual([p(10, 0), p(10, 4)]);
    expect(routeCorner(p(0, 0), p(-3, -7), "90", MM)).toEqual([p(-3, 0), p(-3, -7)]);
  });

  it("rounds the right angle on a quarter circle and ends at the target", () => {
    const points = routeCorner(p(0, 0), p(10, 4), "arc", 2 * MM);
    expect(points[0]).toEqual(p(8, 0));
    expect(points[points.length - 1]).toEqual(p(10, 4));
    // Every arc point is the radius away from the centre at (8, 2).
    for (const point of points.slice(1, -1)) {
      expect(Math.hypot(point.x - 8 * MM, point.y - 2 * MM)).toBeCloseTo(2 * MM, -2);
    }
    // No segment turns by more than 90 degrees in total, and none goes back.
    for (let i = 1; i < points.length; i++) {
      const a = points[i - 1] as { x: number; y: number };
      const b = points[i] as { x: number; y: number };
      expect(b.x).toBeGreaterThanOrEqual(a.x);
      expect(b.y).toBeGreaterThanOrEqual(a.y);
    }
  });

  it("never rounds wider than the shorter leg", () => {
    const points = routeCorner(p(0, 0), p(10, 1), "arc", 5 * MM);
    expect(points[0]).toEqual(p(9, 0));
    expect(points[points.length - 1]).toEqual(p(10, 1));
  });
});
