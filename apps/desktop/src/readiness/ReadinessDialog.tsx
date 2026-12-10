// The check list before ordering a board: one line per check, green, yellow
// or red; each finding jumps to its place. Specification: docs/specs/next-version.md, N1.
import { TFunction } from "i18next";
import { useTranslation } from "react-i18next";
import { Modal } from "../components/dialogs";
import { describeDeviation } from "../pcb/deviations";
import { Finding, FocusTarget, ReadinessReport, overall } from "./types";

/** One finding in words, with the texts of ERC, DRC and the deviations. */
export function describeFinding(t: TFunction, finding: Finding): string {
  switch (finding.source) {
    case "erc":
      return t(`erc.${finding.detail.code}`, finding.detail.params);
    case "drc":
      return t(`drc.${finding.detail.code}`, finding.detail.params);
    case "deviation":
      return describeDeviation(t, finding.detail);
    case "silk_on_pad":
      return t("readiness.silkOnPad", {
        reference: finding.detail.reference,
        padOf: finding.detail.pad_of,
        pad: finding.detail.pad,
      });
    case "missing_value":
      return t("readiness.missingValue", { reference: finding.detail.reference });
  }
}

export function ReadinessDialog(props: {
  report: ReadinessReport;
  /** Shown before the export: offers to export anyway. */
  forExport: boolean;
  onJump: (target: FocusTarget) => void;
  onRecheck: () => void;
  onExport: () => void;
  /** Opens the Gerber view of the files the export would write. */
  onGerber?: () => void;
  onClose: () => void;
}) {
  const { t } = useTranslation();
  const status = overall(props.report);
  const count = (severity: "error" | "warning") => props.report.checks.filter((check) => check.status === severity).length;
  return (
    <Modal title={t("readiness.title")} onEscape={props.onClose}>
      <p className={`readiness-summary readiness-${status}`} role="status">
        {status === "ok" ? t("readiness.allGreen") : t("readiness.open", { errors: count("error"), warnings: count("warning") })}
      </p>
      <p className="readiness-profile" data-profile={props.report.profile?.applied.id ?? ""}>
        {props.report.profile
          ? t("readiness.profile", {
              name: props.report.profile.applied.name,
              retrieved: props.report.profile.applied.retrieved,
            })
          : t("readiness.noProfile")}
        {props.report.profile?.changed && ` ${t("readiness.profileChanged")}`}
      </p>
      <ul className="readiness-list">
        {props.report.checks.map((check) => (
          <li key={check.id} className={`readiness-line readiness-${check.status}`} data-check={check.id} data-status={check.status}>
            {check.findings.length === 0 ? (
              <div className="readiness-head">
                <span className="readiness-mark" aria-hidden="true" />
                <strong>{t(`readiness.checks.${check.id}`)}</strong>
                <span>{t("readiness.status.ok")}</span>
              </div>
            ) : (
              <details open={check.status === "error"}>
                <summary className="readiness-head">
                  <span className="readiness-mark" aria-hidden="true" />
                  <strong>{t(`readiness.checks.${check.id}`)}</strong>
                  <span>
                    {t(`readiness.status.${check.status}`)} · {t("readiness.findings", { count: check.findings.length })}
                  </span>
                </summary>
                <ul className="readiness-findings">
                  {check.findings.map((finding, index) => {
                    const text = describeFinding(t, finding);
                    const target = finding.target;
                    return (
                      <li key={index}>
                        {target ? (
                          <button
                            type="button"
                            className={`erc-item erc-${finding.severity === "error" ? "error" : "warning"}`}
                            title={t(target.view === "board" ? "readiness.jumpBoard" : "readiness.jumpSchematic")}
                            onClick={() => props.onJump(target)}
                          >
                            <span>{text}</span>
                            <small>{t(target.view === "board" ? "readiness.jumpBoard" : "readiness.jumpSchematic")}</small>
                          </button>
                        ) : (
                          <span className={`erc-item erc-${finding.severity === "error" ? "error" : "warning"}`}>{text}</span>
                        )}
                      </li>
                    );
                  })}
                </ul>
              </details>
            )}
          </li>
        ))}
      </ul>
      {props.forExport && status !== "ok" && <p className="review-note">{t("readiness.exportNote")}</p>}
      <div className="modal-actions">
        <button type="button" onClick={props.onRecheck}>
          {t("readiness.recheck")}
        </button>
        {props.onGerber && (
          <button type="button" onClick={props.onGerber}>
            {t("gerberView.open")}
          </button>
        )}
        {props.forExport ? (
          <>
            <button type="button" className="primary" onClick={props.onClose}>
              {t("common.cancel")}
            </button>
            <button type="button" className={status === "error" ? "danger" : ""} onClick={props.onExport}>
              {status === "ok" ? t("readiness.export") : t("readiness.exportAnyway")}
            </button>
          </>
        ) : (
          <button type="button" className="primary" autoFocus onClick={props.onClose}>
            {t("common.close")}
          </button>
        )}
      </div>
    </Modal>
  );
}
