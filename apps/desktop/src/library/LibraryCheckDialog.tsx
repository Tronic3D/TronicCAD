// The check of the user's own libraries: what is missing or does not fit,
// with a way to the editor that puts it right. It changes nothing.
import { useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import { backend } from "../api/backend";
import { Modal } from "../components/dialogs";
import type { CheckedLibrary, Finding } from "./types";

/** A large library may have thousands of findings; a list shows this many of a kind. */
const SHOWN = 200;

function byKind(findings: Finding[]): [Finding["kind"], Finding[]][] {
  const groups = new Map<Finding["kind"], Finding[]>();
  for (const finding of findings) {
    const group = groups.get(finding.kind);
    if (group) group.push(finding);
    else groups.set(finding.kind, [finding]);
  }
  return [...groups];
}

export function LibraryCheckDialog(props: {
  onClose: () => void;
  onEdit: (kind: "symbol" | "footprint", id: string) => void;
  onError: (error: unknown) => void;
}) {
  const { t, i18n } = useTranslation();
  const { onError, onClose } = props;
  const [libraries, setLibraries] = useState<CheckedLibrary[] | null>(null);
  const count = new Intl.NumberFormat(i18n.language);

  useEffect(() => {
    let live = true;
    backend.libraryCare
      .check()
      .then((found) => live && setLibraries(found))
      .catch((error) => live && onError(error));
    return () => {
      live = false;
    };
  }, [onError]);

  return (
    <Modal title={t("libraryCheck.title")} onEscape={onClose} wide>
      <p>{t("libraryCheck.intro")}</p>
      {libraries === null ? (
        <p role="status">{t("libraryCheck.loading")}</p>
      ) : libraries.length === 0 ? (
        <p>{t("libraryCheck.noLibrary")}</p>
      ) : (
        <div className="migration-scroll library-check">
          {libraries.map((library) => (
            <section key={library.key} data-testid="checked-library">
              <h3>{library.name || t("libraries.own.title")}</h3>
              <p className="muted">{t("libraries.own.counts", { symbols: count.format(library.symbols), footprints: count.format(library.footprints) })}</p>
              {library.findings.length === 0 && <p>{t("libraryCheck.clean")}</p>}
              {byKind(library.findings).map(([kind, findings]) => (
                <div key={kind} data-testid={`finding-${kind}`}>
                  <h4>
                    <span className={findings[0]?.error ? "library-check-error" : "library-check-hint"}>
                      {t(findings[0]?.error ? "libraryCheck.error" : "libraryCheck.hint")}
                    </span>{" "}
                    {t(`libraryCheck.kind.${kind}`)} ({count.format(findings.length)})
                  </h4>
                  <ul>
                    {findings.slice(0, SHOWN).map((finding, index) => {
                      const { subject } = finding;
                      return (
                        <li key={`${finding.id}${finding.name}${index}`}>
                          <span>
                            <strong>{finding.name}</strong>
                            {finding.detail && <span className="muted"> {t(`libraryCheck.detail.${kind}`, { detail: finding.detail })}</span>}
                          </span>
                          {subject === "library" ? (
                            <button type="button" onClick={() => backend.libraries.openFolder(library.key).catch(onError)}>
                              {t("libraries.openFolder")}
                            </button>
                          ) : (
                            <button type="button" aria-label={t("libraryCheck.editPart", { name: finding.name })} onClick={() => props.onEdit(subject, finding.id)}>
                              {t("libraryCheck.edit")}
                            </button>
                          )}
                        </li>
                      );
                    })}
                  </ul>
                  {findings.length > SHOWN && <p className="muted">{t("libraryCheck.more", { count: findings.length - SHOWN })}</p>}
                </div>
              ))}
            </section>
          ))}
        </div>
      )}
      <div className="modal-actions">
        <button type="button" className="primary" onClick={onClose}>
          {t("common.close")}
        </button>
      </div>
    </Modal>
  );
}
