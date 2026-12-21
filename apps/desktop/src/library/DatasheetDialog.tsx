// The PDFs in the user's libraries and the parts without a datasheet. The
// program suggests; a link is stored only for what the user ticks.
import { useCallback, useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import { backend } from "../api/backend";
import { Modal } from "../components/dialogs";
import { errorMessage } from "../components/format";
import type { DatasheetOverview, PartWithoutSheet, SheetReport } from "./types";

/** A large library may have thousands of parts; the table shows this many. */
const SHOWN = 200;

const keyOf = (part: PartWithoutSheet) => `${part.library} ${part.id}`;

/** Parts with a suggestion first; the rest can be given a file by hand. */
export function sortedParts(parts: PartWithoutSheet[]): PartWithoutSheet[] {
  return [...parts.filter((part) => part.suggestions.length > 0), ...parts.filter((part) => part.suggestions.length === 0)];
}

export function DatasheetDialog(props: { onClose: () => void; onError: (error: unknown) => void }) {
  const { t } = useTranslation();
  const { onError, onClose } = props;
  const [overview, setOverview] = useState<DatasheetOverview | null>(null);
  const [files, setFiles] = useState<Record<string, string>>({});
  const [ticked, setTicked] = useState<Set<string>>(new Set());
  const [busy, setBusy] = useState(false);
  const [report, setReport] = useState<SheetReport | null>(null);
  const [problem, setProblem] = useState<string | null>(null);

  const load = useCallback(async () => {
    const found = await backend.datasheets.overview();
    setOverview(found);
    setFiles(Object.fromEntries(found.parts.map((part) => [keyOf(part), part.suggestions[0]?.path ?? ""])));
    setTicked(new Set());
  }, []);
  useEffect(() => {
    load().catch(onError);
  }, [load, onError]);

  const open = (path: string) => {
    setProblem(null);
    backend.schematic.openDatasheet(path).catch((error) => setProblem(errorMessage(t, error)));
  };
  const tick = (key: string, on: boolean) =>
    setTicked((current) => {
      const next = new Set(current);
      if (on) next.add(key);
      else next.delete(key);
      return next;
    });

  const chosen = overview?.parts.filter((part) => ticked.has(keyOf(part)) && files[keyOf(part)]) ?? [];
  const assign = async () => {
    setBusy(true);
    setProblem(null);
    try {
      setReport(await backend.datasheets.assign(chosen.map((part) => ({ library: part.library, id: part.id, path: files[keyOf(part)] ?? "" }))));
      await load();
    } catch (error) {
      setProblem(errorMessage(t, error));
    } finally {
      setBusy(false);
    }
  };

  const libraryName = (key: string) => overview?.libraries.find((library) => library.key === key)?.name || t("libraries.own.title");
  const parts = sortedParts(overview?.parts ?? []);
  const unused = overview?.files.filter((file) => file.used === 0) ?? [];
  return (
    <Modal title={t("datasheets.title")} onEscape={onClose} wide>
      <p>{t("datasheets.intro")}</p>
      {report && (
        <p role="status" data-testid="datasheets-done">
          {report.assigned.length > 0 && t("datasheets.done", { names: report.assigned.join(", ") })}
          {report.kept.length > 0 && ` ${t("datasheets.kept", { names: report.kept.join(", ") })}`}
        </p>
      )}
      {problem && (
        <p className="field-error" role="alert">
          {problem}
        </p>
      )}
      {overview === null ? (
        <p role="status">{t("datasheets.loading")}</p>
      ) : overview.files.length === 0 ? (
        <p data-testid="datasheets-empty">{t("datasheets.noFiles")}</p>
      ) : (
        <div className="migration-scroll">
          {parts.length === 0 ? (
            <p className="datasheets-note">{t("datasheets.complete")}</p>
          ) : (
            <table className="migration-table datasheets-table">
              <thead>
                <tr>
                  <th className="assign-tick" />
                  <th>{t("datasheets.part")}</th>
                  <th>{t("schematic.properties.datasheet")}</th>
                  <th />
                </tr>
              </thead>
              <tbody>
                {parts.slice(0, SHOWN).map((part) => {
                  const key = keyOf(part);
                  const file = files[key] ?? "";
                  const suggested = part.suggestions.find((entry) => entry.path === file);
                  const others = overview.files.filter((entry) => !part.suggestions.some((known) => known.path === entry.path));
                  return (
                    <tr key={key} data-testid="datasheet-part">
                      <td className="assign-tick">
                        <input type="checkbox" aria-label={t("datasheets.tick", { name: part.name })} checked={ticked.has(key)} disabled={!file} onChange={(event) => tick(key, event.target.checked)} />
                      </td>
                      <td>
                        <strong>{part.name}</strong>
                        <div className="muted">{libraryName(part.library)}</div>
                        {part.missing && <div className="muted">{t("datasheets.missing", { path: part.missing })}</div>}
                      </td>
                      <td>
                        <select
                          aria-label={t("datasheets.fileFor", { name: part.name })}
                          value={file}
                          onChange={(event) => {
                            const path = event.target.value;
                            setFiles((current) => ({ ...current, [key]: path }));
                            tick(key, path !== "");
                          }}
                        >
                          <option value="">{t("datasheets.none")}</option>
                          {part.suggestions.length > 0 && (
                            <optgroup label={t("datasheets.suggested")}>
                              {part.suggestions.map((entry) => (
                                <option key={entry.path} value={entry.path}>
                                  {entry.name}
                                </option>
                              ))}
                            </optgroup>
                          )}
                          {others.length > 0 && (
                            <optgroup label={t("datasheets.others")}>
                              {others.map((entry) => (
                                <option key={entry.path} value={entry.path}>
                                  {entry.name}
                                </option>
                              ))}
                            </optgroup>
                          )}
                        </select>
                        {suggested && <div className="muted">{t(`datasheets.evidence.${suggested.evidence}.${suggested.exact ? "exact" : "variant"}`)}</div>}
                      </td>
                      <td>
                        <button type="button" disabled={!file} aria-label={t("datasheets.viewFor", { name: part.name })} onClick={() => open(file)}>
                          {t("datasheets.view")}
                        </button>
                      </td>
                    </tr>
                  );
                })}
              </tbody>
            </table>
          )}
          {parts.length > SHOWN && <p className="muted datasheets-note">{t("libraryCheck.more", { count: parts.length - SHOWN })}</p>}
          {unused.length > 0 && (
            <section className="library-check" data-testid="datasheets-unused">
              <h4>{t("datasheets.unused", { count: unused.length })}</h4>
              <ul>
                {unused.map((file) => (
                  <li key={file.path}>
                    <span>
                      {file.name} <span className="muted">{libraryName(file.library)}</span>
                      {file.text !== "read" && <span className="muted"> – {t(`datasheets.text.${file.text}`)}</span>}
                    </span>
                    <button type="button" aria-label={t("datasheets.viewFor", { name: file.name })} onClick={() => open(file.path)}>
                      {t("datasheets.view")}
                    </button>
                  </li>
                ))}
              </ul>
            </section>
          )}
        </div>
      )}
      <div className="modal-actions">
        <button type="button" onClick={onClose}>
          {t("common.close")}
        </button>
        {overview !== null && overview.files.length > 0 && parts.length > 0 && (
          <button type="button" className="primary" disabled={busy || chosen.length === 0} onClick={() => void assign()}>
            {t("datasheets.apply", { count: chosen.length })}
          </button>
        )}
      </div>
    </Modal>
  );
}
