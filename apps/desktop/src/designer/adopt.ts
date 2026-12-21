import { TFunction } from "i18next";
import type { AdoptReport } from "../api/backend";

/** What moving the project onto the saved copy did, as one sentence or two; a footprint also names how the board follows. */
export function adoptNotice(t: TFunction, report: AdoptReport, footprint = false): string {
  const parts = [report.replaced.length > 0 ? t("adopt.done", { references: report.replaced.join(", ") }) : t("adopt.unused")];
  if (report.kept.length > 0) {
    parts.push(t("adopt.kept", { references: report.kept.map((kept) => kept.reference).join(", ") }));
  }
  if (footprint && report.replaced.length > 0) parts.push(t("adopt.board"));
  return parts.join(" ");
}
