import { useCallback, useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import { backend, LibraryDownloadView } from "../api/backend";
import { errorMessage } from "../components/format";

const megabytes = (bytes: number) => Math.max(1, Math.ceil(bytes / 1_000_000));

/** Looks for a newer TronicCAD library and fetches it when asked to. */
export function LibraryDownloadCard() {
  const { t, i18n } = useTranslation();
  const [view, setView] = useState<LibraryDownloadView | null>(null);
  const [progress, setProgress] = useState<{ done: number; total: number } | null>(null);
  const [checking, setChecking] = useState(false);
  const [problem, setProblem] = useState<unknown>(null);
  const [notice, setNotice] = useState<string | null>(null);
  const number = new Intl.NumberFormat(i18n.language);

  const reload = useCallback(() => backend.libraryDownload.status().then(setView).catch(setProblem), []);

  useEffect(() => {
    void reload();
    const stops: (() => void)[] = [];
    let gone = false;
    const keep = (stop: () => void) => (gone ? stop() : stops.push(stop));
    void backend.update.onChanged(() => void reload()).then(keep);
    void backend.libraryDownload.onProgress(setProgress).then(keep);
    return () => {
      gone = true;
      stops.forEach((stop) => stop());
    };
  }, [reload]);

  useEffect(() => setNotice(null), [i18n.language]);

  const run = async (work: () => Promise<void>, done?: string) => {
    setProblem(null);
    setNotice(null);
    try {
      await work();
      if (done) setNotice(done);
    } catch (error) {
      setProblem(error);
    }
    await reload();
  };

  const check = async () => {
    setChecking(true);
    await run(() => backend.libraryDownload.check());
    setChecking(false);
  };

  const install = async (version: number) => {
    setProgress(null);
    setView((now) => now && { ...now, working: true });
    await run(() => backend.libraryDownload.install(), t("libraryDownload.done", { version }));
  };

  if (!view) return null;
  if (!view.configured) return <p className="muted hint">{t("libraryDownload.notConfigured")}</p>;

  const offer = view.available;
  const failure = problem ?? view.lastError;
  const loading = progress !== null && progress.total > 0;

  return (
    <div className="source-own" data-testid="library-download" data-working={view.working}>
      {view.version > 0 && <span data-testid="library-version">{t("libraryDownload.version", { version: view.version })}</span>}
      {offer ? (
        <>
          <strong>
            {view.version > 0 || offer.needsApp
              ? t("libraryDownload.available", { version: offer.version })
              : t("libraryDownload.offered", { name: offer.name, version: offer.version })}
          </strong>
          <p className="update-notes">{offer.notes[i18n.language] ?? offer.notes["en-US"] ?? ""}</p>
          {offer.needsApp ? (
            <p className="sim-warning">{t("libraryDownload.needsApp", { version: offer.needsApp })}</p>
          ) : (
            <p className="muted hint">
              {t("libraryDownload.size", {
                fetch: number.format(megabytes(offer.fetch)),
                size: number.format(megabytes(offer.size)),
              })}{" "}
              {t("libraryDownload.projects")}
            </p>
          )}
        </>
      ) : (
        view.lastCheck !== null && !failure && !view.working && <span>{t("libraryDownload.upToDate")}</span>
      )}

      {view.working && (
        <>
          <progress
            aria-label={t("libraryDownload.progress")}
            max={loading ? progress.total : undefined}
            value={loading && progress.done < progress.total ? progress.done : undefined}
          />
          <span role="status">
            {!progress
              ? t("libraryDownload.comparing")
              : progress.done < progress.total
                ? t("libraryDownload.loaded", {
                    done: number.format(Math.floor(progress.done / 1_000_000)),
                    total: number.format(megabytes(progress.total)),
                  })
                : t("libraryDownload.reading")}
          </span>
        </>
      )}
      {failure !== null && !view.working && (
        <p className="sim-warning" role="alert">
          {errorMessage(t, failure)}
        </p>
      )}
      {notice && <p role="status">{notice}</p>}

      <div className="sim-actions">
        {view.working ? (
          <button type="button" onClick={() => void backend.libraryDownload.cancel()}>
            {t("libraryDownload.cancel")}
          </button>
        ) : (
          <>
            {offer && !offer.needsApp && (
              <button type="button" className="primary" onClick={() => void install(offer.version)}>
                {t("libraryDownload.install")}
              </button>
            )}
            <button type="button" disabled={checking} onClick={() => void check()}>
              {t(checking ? "libraryDownload.checking" : "libraryDownload.check")}
            </button>
          </>
        )}
      </div>
      <p className="muted hint">{t("libraryDownload.automatic")}</p>
    </div>
  );
}
