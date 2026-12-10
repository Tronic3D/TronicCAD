// Says in words where the board differs from the schematic.
import { TFunction } from "i18next";

/** A difference as the backend reports it. */
export type Deviation =
  | { kind: "missing_footprint"; reference: string; footprint: string | null }
  | { kind: "extra_footprint"; reference: string }
  | { kind: "value_differs"; reference: string }
  | { kind: "pin_net_differs"; reference: string; pin: string; expected: string; actual: string | null }
  | { kind: "extra_pad_net"; reference: string; pad: string; net: string };

/** One line per difference, in the order the backend gives them. */
export function describeDeviation(t: TFunction, deviation: Deviation): string {
  switch (deviation.kind) {
    case "missing_footprint":
      return deviation.footprint
        ? t("pcb.deviation.notPlaced", {
            reference: deviation.reference,
            footprint: deviation.footprint.replace(/^kicad:/, ""),
          })
        : t("pcb.deviation.noFootprint", { reference: deviation.reference });
    case "extra_footprint":
      return t("pcb.deviation.extra", { reference: deviation.reference });
    case "value_differs":
      return t("pcb.deviation.value", { reference: deviation.reference });
    case "pin_net_differs":
      return deviation.actual
        ? t("pcb.deviation.net", {
            reference: deviation.reference,
            pin: deviation.pin,
            expected: deviation.expected,
            actual: deviation.actual,
          })
        : t("pcb.deviation.netMissing", { reference: deviation.reference, pin: deviation.pin, expected: deviation.expected });
    case "extra_pad_net":
      return t("pcb.deviation.extraNet", { reference: deviation.reference, pin: deviation.pad, net: deviation.net });
  }
}
