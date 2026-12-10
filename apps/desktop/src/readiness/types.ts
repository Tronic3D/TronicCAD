// The check list before ordering a board, as the backend reports it
// (crate tronic-readiness).
import type { Deviation } from "../pcb/deviations";
import type { DrcViolation } from "../pcb/types";
import type { Point, Violation } from "../schematic/types";
import type { AppliedProfile } from "../profiles/types";

export type ReadinessStatus = "ok" | "warning" | "error";

export type CheckId = "erc" | "sync" | "footprints" | "outline" | "unrouted" | "drc" | "drills" | "silkscreen" | "values";

/** Where a finding is. */
export type FocusTarget =
  | { view: "schematic"; sheet: number; at: Point; elements: number[] }
  | { view: "board"; at: Point; layer: number | null; elements: number[] };

export type Finding = { severity: ReadinessStatus; target: FocusTarget | null } & (
  | { source: "erc"; detail: Violation }
  | { source: "drc"; detail: DrcViolation }
  | { source: "deviation"; detail: Deviation }
  | { source: "silk_on_pad"; detail: { reference: string; pad_of: string; pad: string } }
  | { source: "missing_value"; detail: { reference: string } }
);

export interface ReadinessCheck {
  id: CheckId;
  status: ReadinessStatus;
  findings: Finding[];
}

export interface ReadinessReport {
  checks: ReadinessCheck[];
  /** The manufacturer profile the rules come from, if any. */
  profile: { applied: AppliedProfile; changed: boolean } | null;
}

/** A request to show a place, counted so that the same place can be asked again. */
export interface FocusRequest {
  target: FocusTarget;
  seq: number;
}

/** The worst status of all lines. */
export function overall(report: ReadinessReport): ReadinessStatus {
  const order: ReadinessStatus[] = ["ok", "warning", "error"];
  return report.checks.reduce<ReadinessStatus>(
    (worst, check) => (order.indexOf(check.status) > order.indexOf(worst) ? check.status : worst),
    "ok",
  );
}
