import { useEffect, useMemo, useState } from "react";
import { useTranslation } from "react-i18next";
import { backend } from "../api/backend";
import { Modal } from "../components/dialogs";
import { errorMessage } from "../components/format";
import type { SupportInfo } from "../help/HelpPanel";

export type ReportKind = "bug" | "feature" | "question";

/** An error message shown in this session, as the report names it. */
export interface ShownError {
  code: string;
  message: string;
}

const KINDS: ReportKind[] = ["bug", "feature", "question"];
/** As the backend counts it: the fixed address and the label take the rest. */
const MAX_ENCODED = 7900;

/** Length after percent-encoding as the backend does it (it also encodes !'()*). */
export function encodedLength(text: string): number {
  return encodeURIComponent(text).length + 2 * (text.match(/[!'()*]/g)?.length ?? 0);
}

/** The text of the draft: the description, then what the person chose to attach. */
export function reportBody(
  parts: { description: string; system: string[] | null; errors: ShownError[] },
  heads: { system: string; errors: string },
): string {
  const blocks = [parts.description.trim()];
  if (parts.system) blocks.push(`### ${heads.system}\n${parts.system.map((line) => `- ${line}`).join("\n")}`);
  if (parts.errors.length) blocks.push(`### ${heads.errors}\n${parts.errors.map((error) => `- \`${error.code}\`: ${error.message}`).join("\n")}`);
  return blocks.filter(Boolean).join("\n\n");
}

/**
 * "Fehler melden", built after SolidCraft's form: type, title, description and what
 * goes with it, each attachment a checkbox, shown before it goes. Until troniccad.de
 * has its own tracker it opens a public GitHub issue draft in the browser
 * (decided 14.12.2026); the program sends nothing by itself.
 */
export function ReportDialog(props: { errors: ShownError[]; initial?: { kind?: ReportKind; title?: string }; onClose: () => void }) {
  const { t, i18n } = useTranslation();
  const [kind, setKind] = useState<ReportKind>(props.initial?.kind ?? "bug");
  const [title, setTitle] = useState(props.initial?.title ?? "");
  const [description, setDescription] = useState("");
  const [withSystem, setWithSystem] = useState(true);
  const [withErrors, setWithErrors] = useState(props.errors.length > 0);
  const [info, setInfo] = useState<SupportInfo | null>(null);
  const [problem, setProblem] = useState<string | null>(null);
  const [copied, setCopied] = useState(false);
  const [opened, setOpened] = useState(false);

  useEffect(() => {
    backend.supportInfo().then(setInfo).catch(() => setInfo(null));
  }, []);

  const system = useMemo(
    () =>
      info
        ? [`TronicCAD ${info.version}`, t("report.lineSystem", { platform: info.platform }), t("report.lineLanguage", { language: i18n.language })]
        : null,
    [info, t, i18n.language],
  );
  const body = reportBody(
    { description, system: withSystem ? system : null, errors: withErrors ? props.errors : [] },
    { system: t("report.headSystem"), errors: t("report.headErrors") },
  );
  const tooLong = encodedLength(title) + encodedLength(body) > MAX_ENCODED;
  const empty = !title.trim() && !description.trim();

  const open = async () => {
    setProblem(null);
    try {
      await backend.report.open(kind, title, body);
      setOpened(true);
    } catch (error) {
      setProblem(errorMessage(t, error));
    }
  };

  if (opened) {
    return (
      <Modal title={t("report.title")} onEscape={props.onClose}>
        <p role="status">{t("report.opened")}</p>
        <div className="modal-actions">
          <button type="button" className="primary" autoFocus onClick={props.onClose}>
            {t("common.close")}
          </button>
        </div>
      </Modal>
    );
  }

  return (
    <Modal title={t("report.title")} onEscape={props.onClose} wide>
      <form
        className="report-form"
        onSubmit={(event) => {
          event.preventDefault();
          if (!empty && !tooLong) void open();
        }}
      >
        <label className="field">
          <span>{t("report.kind")}</span>
          <select value={kind} onChange={(event) => setKind(event.target.value as ReportKind)}>
            {KINDS.map((value) => (
              <option key={value} value={value}>
                {t(`report.kinds.${value}`)}
              </option>
            ))}
          </select>
        </label>
        <label className="field">
          <span>{t("report.subject")}</span>
          <input autoFocus value={title} maxLength={200} onChange={(event) => setTitle(event.target.value)} />
        </label>
        <label className="field">
          <span>{t("report.description")}</span>
          <textarea value={description} placeholder={t(`report.placeholder.${kind}`)} onChange={(event) => setDescription(event.target.value)} />
        </label>
        <fieldset className="report-attach">
          <legend>{t("report.attach")}</legend>
          <label>
            <input type="checkbox" checked={withSystem} onChange={(event) => setWithSystem(event.target.checked)} /> {t("report.system")}
          </label>
          <label>
            <input type="checkbox" checked={withErrors} disabled={props.errors.length === 0} onChange={(event) => setWithErrors(event.target.checked)} />{" "}
            {props.errors.length ? t("report.errors", { count: props.errors.length }) : t("report.noErrors")}
          </label>
        </fieldset>
        <details className="report-preview">
          <summary>{t("report.preview")}</summary>
          <pre data-testid="report-preview">{body}</pre>
        </details>
        <p className="muted hint">{t("report.privacy")}</p>
        {tooLong && (
          <p className="sim-warning" role="alert">
            {t("report.tooLong")}
          </p>
        )}
        {problem && (
          <p className="sim-warning" role="alert">
            {problem}
          </p>
        )}
        <div className="modal-actions">
          <button type="button" onClick={props.onClose}>
            {t("common.cancel")}
          </button>
          <button
            type="button"
            disabled={empty}
            onClick={() => {
              void navigator.clipboard
                .writeText(`${title.trim()}\n\n${body}`)
                .then(() => setCopied(true))
                .catch((error) => setProblem(String(error)));
            }}
          >
            {copied ? t("report.copied") : t("report.copy")}
          </button>
          <button type="submit" className="primary" disabled={empty || tooLong}>
            {t("report.open")}
          </button>
        </div>
      </form>
    </Modal>
  );
}
