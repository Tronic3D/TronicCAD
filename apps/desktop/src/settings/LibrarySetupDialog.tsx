import { useTranslation } from "react-i18next";
import { FolderInspection } from "../api/backend";
import { Modal } from "../components/dialogs";

/** A folder chosen for a library, with what it is. */
export interface ChosenFolder {
  path: string;
  inspection: FolderInspection;
}

/**
 * Asks before a folder becomes a TronicCAD library: says what will be created
 * and that files already there stay. For a folder with other files it can
 * also offer to add it only for reading, as KiCad libraries in subfolders.
 */
export function LibrarySetupDialog(props: {
  folder: ChosenFolder;
  onSetUp: () => void;
  onReadOnly?: () => void;
  onCancel: () => void;
}) {
  const { t } = useTranslation();
  const { path, inspection } = props.folder;
  return (
    <Modal title={t("libraries.setup.title")} onEscape={props.onCancel}>
      <p>{t(inspection.kind === "empty" ? "libraries.setup.empty" : "libraries.setup.other", { path })}</p>
      <p className="muted">{t("libraries.setup.creates")}</p>
      <ul className="setup-list" data-testid="setup-list">
        {inspection.missing.map((item) => (
          <li key={item}>
            <code>{item}</code>
          </li>
        ))}
      </ul>
      {inspection.kind === "other" && <p className="muted hint">{t("libraries.setup.kept")}</p>}
      <div className="modal-actions">
        <button type="button" onClick={props.onCancel}>
          {t("common.cancel")}
        </button>
        {props.onReadOnly && inspection.kind === "other" && (
          <button type="button" onClick={props.onReadOnly}>
            {t("libraries.setup.readOnly")}
          </button>
        )}
        <button type="button" className="primary" onClick={props.onSetUp}>
          {t("libraries.setup.confirm")}
        </button>
      </div>
    </Modal>
  );
}
