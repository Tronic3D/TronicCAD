// Parts of the project whose library version changed since they were placed:
// old and new side by side, and only what is ticked is taken over.
import { useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import { backend } from "../api/backend";
import { Modal } from "../components/dialogs";
import { SymbolPreview } from "../components/Preview";
import { FootprintPicture } from "../footprint/Pictures";
import type { ChangedPart, LibraryChanges, UpdateReport } from "./types";

const keyOf = (part: { kind: string; id: string }) => `${part.kind} ${part.id}`;

/** Whether the project can take the part over without losing a connection. */
export function updatable(part: ChangedPart): boolean {
  return part.fit === "fits" || part.fit === "renumbered" || part.fit === "moved";
}

/** Ticked at the start: what changes neither pin numbers nor pads. */
export function initialTicks(parts: ChangedPart[]): Set<string> {
  return new Set(parts.filter((part) => part.fit === "fits").map(keyOf));
}

function Look(props: { part: ChangedPart; side: "old" | "new" }) {
  const { t } = useTranslation();
  const { part, side } = props;
  const label = t(side === "old" ? "libraryUpdate.oldPreview" : "libraryUpdate.newPreview", { name: part.name });
  return part.kind === "symbol" ? (
    <SymbolPreview symbol={part[side]} label={label} width={130} height={86} />
  ) : (
    <FootprintPicture pads={part[side].pads} graphics={part[side].graphics} label={label} width={130} height={86} />
  );
}

export function LibraryUpdateDialog(props: { onClose: () => void; onApplied: () => void; onError: (error: unknown) => void }) {
  const { t } = useTranslation();
  const { onError, onClose } = props;
  const [changes, setChanges] = useState<LibraryChanges | null>(null);
  const [ticked, setTicked] = useState<Set<string>>(new Set());
  const [busy, setBusy] = useState(false);
  const [report, setReport] = useState<UpdateReport | null>(null);

  useEffect(() => {
    let live = true;
    backend.libraryCare
      .changes()
      .then((found) => {
        if (!live) return;
        setChanges(found);
        setTicked(initialTicks(found.parts));
      })
      .catch((error) => live && onError(error));
    return () => {
      live = false;
    };
  }, [onError]);

  const chosen = changes?.parts.filter((part) => updatable(part) && ticked.has(keyOf(part))) ?? [];

  const apply = async () => {
    setBusy(true);
    try {
      const done = await backend.libraryCare.apply(chosen.map(({ kind, id }) => ({ kind, id })));
      setReport(done);
      if (done.symbols.length + done.footprints.length > 0) props.onApplied();
    } catch (error) {
      onError(error);
    } finally {
      setBusy(false);
    }
  };

  if (report) {
    const taken = chosen.filter((part) => !report.kept.includes(part.id));
    return (
      <Modal title={t("libraryUpdate.doneTitle")} onEscape={onClose}>
        {report.symbols.length > 0 && <p>{t("libraryUpdate.doneSymbols", { references: report.symbols.join(", ") })}</p>}
        {report.footprints.length > 0 && <p>{t("libraryUpdate.doneFootprints", { references: report.footprints.join(", ") })}</p>}
        {report.kept.length > 0 && <p>{t("libraryUpdate.kept", { names: report.kept.join(", ") })}</p>}
        {taken.some((part) => part.fit === "renumbered") && <p>{t("libraryUpdate.afterRenumbered")}</p>}
        {taken.some((part) => part.fit === "moved") && <p>{t("libraryUpdate.afterMoved")}</p>}
        {report.symbols.length + report.footprints.length > 0 && <p className="hint">{t("libraryUpdate.undoHint")}</p>}
        <div className="modal-actions">
          <button type="button" className="primary" onClick={onClose}>
            {t("common.close")}
          </button>
        </div>
      </Modal>
    );
  }

  const nothing = changes !== null && changes.parts.length === 0;
  return (
    <Modal title={t("libraryUpdate.title")} onEscape={onClose} wide>
      {changes === null ? (
        <p role="status">{t("libraryUpdate.loading")}</p>
      ) : nothing ? (
        <p data-testid="library-update-nothing">{t("libraryUpdate.nothing", { count: changes.compared })}</p>
      ) : (
        <>
          <p>{t("libraryUpdate.intro")}</p>
          <div className="migration-scroll">
            <table className="migration-table">
              <thead>
                <tr>
                  <th className="assign-tick" />
                  <th>{t("libraryUpdate.old")}</th>
                  <th />
                  <th>{t("libraryUpdate.new")}</th>
                  <th>{t("libraryUpdate.change")}</th>
                </tr>
              </thead>
              <tbody>
                {changes.parts.map((part) => {
                  const key = keyOf(part);
                  return (
                    <tr key={key} data-testid="library-update-part" data-fit={part.fit}>
                      <td className="assign-tick">
                        <input
                          type="checkbox"
                          aria-label={t("libraryUpdate.tick", { name: part.name })}
                          checked={ticked.has(key)}
                          disabled={!updatable(part)}
                          onChange={(event) => {
                            const next = new Set(ticked);
                            if (event.target.checked) next.add(key);
                            else next.delete(key);
                            setTicked(next);
                          }}
                        />
                      </td>
                      <td>
                        <Look part={part} side="old" />
                        <strong>{part.name}</strong>
                        <div className="migration-refs" title={part.references.join(", ")}>
                          {t("migration.parts", { count: part.references.length, references: part.references.slice(0, 8).join(", ") })}
                          {part.references.length > 8 ? " …" : ""}
                        </div>
                      </td>
                      <td className="migration-arrow" aria-hidden="true">
                        →
                      </td>
                      <td>
                        <Look part={part} side="new" />
                      </td>
                      <td>
                        <strong>{t(part.kind === "symbol" ? "libraryUpdate.symbol" : "libraryUpdate.footprint")}</strong>
                        <div>{part.changes.map((change) => t(`libraryUpdate.changes.${change}`)).join(", ")}</div>
                        <div className="muted">{t(`libraryUpdate.fit.${part.kind}.${part.fit}`)}</div>
                      </td>
                    </tr>
                  );
                })}
              </tbody>
            </table>
          </div>
        </>
      )}
      {changes !== null && changes.missing.length > 0 && (
        <details className="library-missing">
          <summary>{t("libraryUpdate.missing", { count: changes.missing.length })}</summary>
          <ul>
            {changes.missing.map((part) => (
              <li key={keyOf(part)}>
                {t(part.kind === "symbol" ? "libraryUpdate.symbol" : "libraryUpdate.footprint")} {part.id.slice(part.id.indexOf(":") + 1)} ({part.references.join(", ")})
              </li>
            ))}
          </ul>
        </details>
      )}
      <div className="modal-actions">
        <button type="button" onClick={onClose}>
          {t(nothing ? "common.close" : "common.cancel")}
        </button>
        {!nothing && (
          <button type="button" className="primary" disabled={busy || chosen.length === 0} onClick={() => void apply()}>
            {t("libraryUpdate.apply", { count: chosen.length })}
          </button>
        )}
      </div>
    </Modal>
  );
}
