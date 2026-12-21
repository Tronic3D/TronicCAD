import { FormEvent, ReactNode, useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import { backend, ImportResult, MissingFile, RecoveryEntry, TranslateMessages } from "../api/backend";
import { errorMessage, foreignPart, formatDate, withParam } from "./format";
import { icons } from "./icons";
import { BoardPreset, presetOutline } from "../pcb/outlines";
import { Point } from "../pcb/types";

export function Modal(props: { title: string; onEscape: () => void; children: ReactNode; wide?: boolean }) {
  const { onEscape } = props;
  useEffect(() => {
    const onKey = (event: KeyboardEvent) => {
      if (event.key === "Escape") onEscape();
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [onEscape]);
  return (
    <div className="modal-backdrop">
      <div className={props.wide ? "modal modal-wide" : "modal"} role="dialog" aria-modal="true" aria-label={props.title}>
        <h2>{props.title}</h2>
        {props.children}
      </div>
    </div>
  );
}

/** Where the project file will be, as the backend will name it; only for showing. */
export function previewProjectPath(location: string, name: string, ownFolder: boolean): string {
  const separator = location.includes("\\") ? "\\" : "/";
  const stem = name
    .trim()
    .replace(/[<>:"/\\|?*\u0000-\u001f]/g, "_")
    .replace(/[. ]+$/, "");
  const base = location.replace(/[\\/]+$/, "");
  return [base, ...(ownFolder ? [stem] : []), `${stem}.tronic`].join(separator);
}

/** What a new project starts from: an example circuit or a board template. */
export interface ProjectStart {
  name?: string;
  description?: string;
  preset?: BoardPreset;
  width?: number;
  height?: number;
  /** Id of an example whose circuit the project starts with. */
  example?: string;
  /** Id of a board template: outline, holes and header come with it. */
  template?: string;
}

export function NewProjectDialog(props: {
  location: string | null;
  ownFolder: boolean;
  start?: ProjectStart;
  onCancel: () => void;
  onCreate: (
    location: string,
    name: string,
    description: string,
    ownFolder: boolean,
    outline: Point[] | null,
    example: string | null,
  ) => Promise<void>;
}) {
  const { t } = useTranslation();
  const start = props.start ?? {};
  const [name, setName] = useState(start.name ?? "");
  const [preset, setPreset] = useState<BoardPreset>(start.preset ?? "rect");
  const [width, setWidth] = useState(String(start.width ?? 100));
  const [height, setHeight] = useState(String(start.height ?? 80));
  const [description, setDescription] = useState(start.description ?? "");
  const [location, setLocation] = useState<string | null>(props.location);
  const [ownFolder, setOwnFolder] = useState(props.ownFolder);
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);

  const chooseLocation = async () => {
    try {
      const chosen = await backend.pickDirectory();
      if (chosen) setLocation(chosen);
    } catch (failure) {
      setError(errorMessage(t, failure));
    }
  };

  const submit = async (event: FormEvent) => {
    event.preventDefault();
    if (!location) {
      setError(t("errors.validation.locationMissing"));
      return;
    }
    setBusy(true);
    try {
      const size = (text: string) => Number(text.replace(",", "."));
      // A template brings its own board; the backend takes it by id.
      if (start.template) await props.onCreate(location, name, description, ownFolder, null, start.template);
      else await props.onCreate(location, name, description, ownFolder, presetOutline(preset, size(width), size(height)), start.example ?? null);
    } catch (failure) {
      setError(errorMessage(t, failure));
      setBusy(false);
    }
  };

  return (
    <Modal title={t("newProject.title")} onEscape={props.onCancel}>
      <form onSubmit={(event) => void submit(event)}>
        {(start.example ?? start.template) && (
          <p className="review-note">{t(`welcome.examples.${start.example ?? start.template}.note`)}</p>
        )}
        <label className="field">
          <span>{t("project.name")}</span>
          <input autoFocus value={name} onChange={(event) => setName(event.target.value)} />
        </label>
        <label className="field">
          <span>{t("project.description")}</span>
          <textarea
            rows={3}
            value={description}
            onChange={(event) => setDescription(event.target.value)}
          />
        </label>
        <div className="field">
          <span>{t("newProject.location")}</span>
          <div className="location-row">
            <span className={location ? "selectable" : "muted"}>{location ?? t("newProject.noLocation")}</span>
            <button type="button" onClick={() => void chooseLocation()}>
              {t("newProject.chooseLocation")}
            </button>
          </div>
        </div>
        <label className="check-row">
          <input type="checkbox" checked={ownFolder} onChange={(event) => setOwnFolder(event.target.checked)} />
          <span>{t("newProject.ownFolder")}</span>
        </label>
        {!start.template && (
          <label className="field">
            <span>{t("newProject.board")}</span>
            <select aria-label={t("newProject.board")} value={preset} onChange={(event) => setPreset(event.target.value as BoardPreset)}>
              {(["rect", "halfEuro", "euro", "rpiHat", "none"] as BoardPreset[]).map((option) => (
                <option key={option} value={option}>
                  {t(`newProject.boardPreset.${option}`)}
                </option>
              ))}
            </select>
          </label>
        )}
        {!start.template && preset === "rect" && (
          <div className="size-row">
            <label className="field">
              <span>{t("newProject.width")}</span>
              <input inputMode="decimal" value={width} onChange={(event) => setWidth(event.target.value)} />
            </label>
            <label className="field">
              <span>{t("newProject.height")}</span>
              <input inputMode="decimal" value={height} onChange={(event) => setHeight(event.target.value)} />
            </label>
          </div>
        )}
        {!start.template && <p className="muted hint">{t("newProject.boardHint")}</p>}
        {location && name.trim() && (
          <p className="muted hint" data-testid="new-project-path">
            {t("newProject.willBe", { path: previewProjectPath(location, name, ownFolder) })}
          </p>
        )}
        {error && (
          <p className="field-error" role="alert">
            {error}
          </p>
        )}
        <div className="modal-actions">
          <button type="button" onClick={props.onCancel}>
            {t("common.cancel")}
          </button>
          <button type="submit" className="primary" disabled={busy}>
            {t("newProject.create")}
          </button>
        </div>
      </form>
    </Modal>
  );
}

export function UnsavedDialog(props: {
  name: string;
  canSave: boolean;
  onSave: () => void;
  onDiscard: () => void;
  onCancel: () => void;
}) {
  const { t } = useTranslation();
  return (
    <Modal title={t("unsaved.title")} onEscape={props.onCancel}>
      <p>{t("unsaved.body", { name: props.name })}</p>
      <div className="modal-actions">
        <button type="button" onClick={props.onCancel}>
          {t("common.cancel")}
        </button>
        <button type="button" onClick={props.onDiscard}>
          {t("unsaved.discard")}
        </button>
        <button type="button" className="primary" disabled={!props.canSave} onClick={props.onSave}>
          {t("unsaved.save")}
        </button>
      </div>
    </Modal>
  );
}

/** Asks before a project of an older version is saved in the current format. */
export function UpgradeDialog(props: { name: string; from: string; to: string; onSave: () => void; onCancel: () => void }) {
  const { t } = useTranslation();
  return (
    <Modal title={t("upgrade.title")} onEscape={props.onCancel}>
      <p>{t("upgrade.body", { name: props.name })}</p>
      <p className="muted hint">{t("upgrade.format", { from: props.from, to: props.to })}</p>
      <div className="modal-actions">
        <button type="button" onClick={props.onCancel}>
          {t("common.cancel")}
        </button>
        <button type="button" className="primary" onClick={props.onSave}>
          {t("upgrade.save")}
        </button>
      </div>
    </Modal>
  );
}

export function ConflictDialog(props: {
  path: string;
  onSaveAs: () => void;
  onOverwrite: () => void;
  onCancel: () => void;
}) {
  const { t } = useTranslation();
  return (
    <Modal title={t("conflict.title")} onEscape={props.onCancel}>
      <p>{t("conflict.body", { path: props.path })}</p>
      <div className="modal-actions">
        <button type="button" onClick={props.onCancel}>
          {t("common.cancel")}
        </button>
        <button type="button" className="danger" onClick={props.onOverwrite}>
          {t("conflict.overwrite")}
        </button>
        <button type="button" className="primary" onClick={props.onSaveAs}>
          {t("conflict.saveAs")}
        </button>
      </div>
    </Modal>
  );
}

/** The provider as the user knows it: its host and model. */
function providerName(baseUrl: string, model: string): string {
  try {
    return `${new URL(baseUrl).host} (${model})`;
  } catch {
    return model;
  }
}

export function ErrorDialog(props: { error: unknown; onClose: () => void }) {
  const { t, i18n } = useTranslation();
  const language = i18n.language;
  const foreign = foreignPart(props.error);
  // Programs and providers write English; an English interface needs nothing.
  const wanted = foreign !== null && !language.startsWith("en");
  const [mode, setMode] = useState<TranslateMessages | null>(null);
  const [provider, setProvider] = useState<string | null>(null);
  const [translated, setTranslated] = useState<string | null>(null);
  const [failure, setFailure] = useState<string | null>(null);
  const [showOriginal, setShowOriginal] = useState(false);

  useEffect(() => {
    if (!wanted) return;
    let current = true;
    Promise.all([backend.settings(), backend.ai.settings()])
      .then(([settings, ai]) => {
        if (!current) return;
        setMode(settings.translateMessages);
        setProvider(ai.config ? providerName(ai.config.base_url, ai.config.model) : null);
      })
      .catch(() => undefined);
    return () => {
      current = false;
    };
  }, [wanted]);

  const text = foreign?.text;
  useEffect(() => {
    if (!wanted || mode !== "yes" || !provider || !text) return;
    let current = true;
    backend.ai
      .translate(text, language)
      .then((result) => {
        if (current) setTranslated(result);
      })
      .catch((error) => {
        if (current) setFailure(errorMessage(t, error));
      });
    return () => {
      current = false;
    };
  }, [wanted, mode, provider, text, language, t]);

  const decide = async (value: TranslateMessages) => {
    try {
      await backend.setSetting("translate_messages", value);
      setMode(value);
    } catch (error) {
      setFailure(errorMessage(t, error));
    }
  };

  const shown =
    foreign && translated && !showOriginal ? withParam(props.error, foreign.param, translated) : props.error;
  return (
    <Modal title={t("errors.title")} onEscape={props.onClose}>
      <p role="alert">{errorMessage(t, shown)}</p>
      {wanted && mode === "yes" && provider && !translated && !failure && (
        <p className="muted">{t("errors.translation.translating")}</p>
      )}
      {translated && (
        <p className="muted" data-testid="translated-note">
          {t("errors.translation.translated")}{" "}
          <button type="button" className="link-button" onClick={() => setShowOriginal((value) => !value)}>
            {t("errors.translation.original")}
          </button>
        </p>
      )}
      {failure && <p className="muted">{t("errors.translation.failed", { reason: failure })}</p>}
      {wanted && mode === "ask" && provider && (
        <div className="review-note" data-testid="translation-offer">
          <p>{t("errors.translation.offer", { provider })}</p>
          <div className="modal-actions">
            <button type="button" onClick={() => void decide("no")}>
              {t("errors.translation.never")}
            </button>
            <button type="button" onClick={() => void decide("yes")}>
              {t("errors.translation.always")}
            </button>
          </div>
        </div>
      )}
      <div className="modal-actions">
        <button type="button" className="primary" autoFocus onClick={props.onClose}>
          {t("common.close")}
        </button>
      </div>
    </Modal>
  );
}

export function RecoveryDialog(props: {
  entries: RecoveryEntry[];
  onRestore: (entry: RecoveryEntry) => void;
  onDiscard: (entry: RecoveryEntry) => void;
  onLater: () => void;
}) {
  const { t, i18n } = useTranslation();
  return (
    <Modal title={t("recovery.title")} onEscape={props.onLater}>
      <p>{t("recovery.body")}</p>
      <ul className="recovery-list">
        {props.entries.map((entry) => (
          <li key={entry.path}>
            <strong>{entry.name}</strong>
            <span className="muted selectable">{entry.path}</span>
            <span className="muted">
              {t("recovery.savedAt", { date: formatDate(entry.savedAt, i18n.language) })}
            </span>
            {entry.diskState !== "unchanged" && (
              <span className="review-note">{t(`recovery.disk.${entry.diskState}`)}</span>
            )}
            <span className="modal-actions">
              <button type="button" className="danger" onClick={() => props.onDiscard(entry)}>
                {t("recovery.discard")}
              </button>
              <button type="button" className="primary" onClick={() => props.onRestore(entry)}>
                {t("recovery.restore")}
              </button>
            </span>
          </li>
        ))}
      </ul>
      <div className="modal-actions">
        <button type="button" onClick={props.onLater}>
          {t("recovery.later")}
        </button>
      </div>
    </Modal>
  );
}

/** Asked when leaving an editor with unsaved changes, if the settings say so. */
export function SwitchSaveDialog(props: {
  name: string;
  onSave: () => void;
  onLater: () => void;
  onCancel: () => void;
}) {
  const { t } = useTranslation();
  return (
    <Modal title={t("unsaved.title")} onEscape={props.onCancel}>
      <p>{t("unsaved.switchBody", { name: props.name })}</p>
      <div className="modal-actions">
        <button type="button" onClick={props.onCancel}>
          {t("common.cancel")}
        </button>
        <button type="button" onClick={props.onLater}>
          {t("unsaved.later")}
        </button>
        <button type="button" className="primary" onClick={props.onSave}>
          {t("unsaved.save")}
        </button>
      </div>
    </Modal>
  );
}

/** Names, the same in every language. */
const COPYRIGHT = "© 2026 TronicCAD";
const WEBSITE = "https://troniccad.de";

export function AboutDialog(props: {
  version: string | null;
  beta: string | null;
  onLicenses: () => void;
  onDonate: () => void;
  onClose: () => void;
}) {
  const { t } = useTranslation();
  return (
    <Modal title={t("about.title")} onEscape={props.onClose}>
      <p>{t("about.summary")}</p>
      <dl className="about-facts">
        <dt>{t("about.version")}</dt>
        <dd data-testid="about-version">
          {props.version ?? "–"}
          {props.beta ? ` (${props.beta})` : ""}
        </dd>
        <dt>{t("about.license")}</dt>
        <dd>{t("about.licenseValue")}</dd>
        <dt>{t("about.copyright")}</dt>
        <dd>{COPYRIGHT}</dd>
        <dt>{t("about.website")}</dt>
        <dd className="selectable">{WEBSITE}</dd>
      </dl>
      <p className="muted hint">{t("about.warranty")}</p>
      <div className="modal-actions">
        <button type="button" className="donate-button" title={t("donate.hint")} onClick={props.onDonate}>
          {icons.donate}
          <span>{t("donate.label")}</span>
        </button>
        <button type="button" onClick={props.onLicenses}>
          {t("about.licenses")}
        </button>
        <button type="button" className="primary" onClick={props.onClose}>
          {t("common.close")}
        </button>
      </div>
    </Modal>
  );
}

/** What archiving wrote or restoring brought back, and which linked files were missing. */
export function ArchiveReportDialog(props: {
  kind: "archived" | "restored";
  files: number;
  missing: MissingFile[];
  path: string;
  onClose: () => void;
}) {
  const { t } = useTranslation();
  return (
    <Modal title={t(`archive.${props.kind}Title`)} onEscape={props.onClose}>
      <p data-testid="archive-summary">{t(`archive.${props.kind}Summary`, { count: props.files })}</p>
      <p className="muted path-text" data-testid="archive-path">
        {props.path}
      </p>
      {props.missing.length > 0 && (
        <>
          <h3>{t("archive.missingTitle", { count: props.missing.length })}</h3>
          <ul className="import-notes" data-testid="archive-missing">
            {props.missing.map((file) => (
              <li key={`${file.kind}:${file.link}`}>
                {t(`archive.kind.${file.kind}`)}: <span className="path-text">{file.link}</span>
              </li>
            ))}
          </ul>
        </>
      )}
      <p className="muted hint">{t(`archive.${props.kind}Hint`)}</p>
      <div className="modal-actions">
        <button type="button" className="primary" onClick={props.onClose}>
          {t("common.ok")}
        </button>
      </div>
    </Modal>
  );
}

/** What an import changed or left out, in plain words. */
export function ImportReportDialog(props: { result: ImportResult; onClose: () => void }) {
  const { t } = useTranslation();
  const notes = Object.entries(props.result.notes).sort(([a], [b]) => a.localeCompare(b));
  const { source, board, sheets } = props.result;
  const easyeda = source === "easyeda";
  const hint = easyeda
    ? sheets === 0
      ? "import.easyedaHint"
      : board
        ? "import.easyedaBothHint"
        : "import.easyedaSchematicHint"
    : board
      ? "import.boardHint"
      : "import.footprintHint";
  const counts = { parts: props.result.parts, sheets, files: props.result.files };
  return (
    <Modal title={t(easyeda ? "import.easyedaTitle" : "import.title")} onEscape={props.onClose}>
      <p data-testid="import-summary">
        {easyeda
          ? sheets === 0
            ? t("import.easyedaSummary")
            : t("import.easyedaSchematicSummary", counts)
          : t("import.summary", counts)}
      </p>
      {props.result.board && (
        <p data-testid="import-board">{t("import.boardSummary", props.result.board)}</p>
      )}
      {notes.length > 0 && (
        <>
          <h3>{t("import.notesTitle")}</h3>
          <ul className="import-notes" data-testid="import-notes">
            {notes.map(([key, count]) => (
              <li key={key}>{t(`import.notes.${key}`, { count, defaultValue: key })}</li>
            ))}
          </ul>
        </>
      )}
      <p className="muted hint">{t(hint)}</p>
      <div className="modal-actions">
        <button type="button" className="primary" onClick={props.onClose}>
          {t("common.ok")}
        </button>
      </div>
    </Modal>
  );
}
