import { useCallback, useEffect, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import { backend, BaseLibraryView, LibrarySource, OwnLibraryInfo } from "../api/backend";
import { errorMessage } from "../components/format";
import { LibraryDownloadCard } from "../library/LibraryDownloadCard";
import { ChosenFolder, LibrarySetupDialog } from "./LibrarySetupDialog";

/** What a folder chosen in a dialog is for, while the setup question is open. */
type Purpose = "source" | "create" | "own";

/**
 * The libraries: the own TronicCAD library, and folders with libraries of
 * TronicCAD or other programs. Foreign libraries are only read.
 */
export function SourcesSection() {
  const { t, i18n } = useTranslation();
  const [sources, setSources] = useState<LibrarySource[]>([]);
  const [found, setFound] = useState<string[]>([]);
  const [own, setOwn] = useState<OwnLibraryInfo | null>(null);
  const [base, setBase] = useState<BaseLibraryView | null>(null);
  const [problem, setProblem] = useState<string | null>(null);
  const [notice, setNotice] = useState<string | null>(null);
  const [asking, setAsking] = useState<(ChosenFolder & { purpose: Purpose }) | null>(null);
  const count = new Intl.NumberFormat(i18n.language);

  // Answers can overtake each other: an older one must not bring "being read"
  // back after the newest said "ready".
  const asked = useRef(0);
  const reload = useCallback(() => {
    const question = ++asked.current;
    backend.sources.list().then((list) => {
      if (question === asked.current) setSources(list);
    }).catch((error) => setProblem(errorMessage(t, error)));
    backend.sources.detect().then(setFound).catch(() => setFound([]));
    backend.libraries.own().then(setOwn).catch((error) => setProblem(errorMessage(t, error)));
    backend.sources.base().then(setBase).catch(() => setBase(null));
  }, [t]);

  useEffect(() => {
    reload();
    let stop: (() => void) | undefined;
    void backend.sources.onChanged(reload).then((unlisten) => {
      stop = unlisten;
    });
    return () => stop?.();
  }, [reload]);

  const attempt = async (action: () => Promise<unknown>) => {
    setProblem(null);
    setNotice(null);
    try {
      await action();
    } catch (error) {
      setProblem(errorMessage(t, error));
    }
    reload();
  };

  const run = (action: () => Promise<LibrarySource[]>) =>
    attempt(async () => {
      setSources(await action());
    });

  const takeOwnInfo = (info: OwnLibraryInfo) => {
    setOwn(info);
    if (info.previousKept) setNotice(t("libraries.own.previousKept", { path: info.previousKept }));
  };

  /** Asks for a folder and what it is; null if the dialog was closed. */
  const choose = async (): Promise<ChosenFolder | null> => {
    const path = await backend.pickDirectory().catch(() => null);
    if (!path) return null;
    try {
      return { path, inspection: await backend.sources.inspect(path) };
    } catch (error) {
      setProblem(errorMessage(t, error));
      return null;
    }
  };

  const addFolder = async () => {
    const folder = await choose();
    if (!folder) return;
    if (folder.inspection.kind === "empty" || folder.inspection.kind === "other") setAsking({ ...folder, purpose: "source" });
    else await run(() => backend.sources.add(folder.path));
  };

  const createLibrary = async () => {
    const folder = await choose();
    if (!folder) return;
    if (folder.inspection.kind === "kicad") setProblem(t("errors.library.kicadFolder", { path: folder.path }));
    else if (folder.inspection.kind === "other") setAsking({ ...folder, purpose: "create" });
    else await attempt(() => backend.libraries.create(folder.path, folder.inspection.name));
  };

  const moveOwn = async () => {
    const folder = await choose();
    if (!folder) return;
    if (folder.inspection.kind === "other") setAsking({ ...folder, purpose: "own" });
    else await attempt(async () => takeOwnInfo(await backend.libraries.setOwnPath(folder.path, false)));
  };

  const setUp = async () => {
    if (!asking) return;
    const { path, inspection, purpose } = asking;
    setAsking(null);
    if (purpose === "own") await attempt(async () => takeOwnInfo(await backend.libraries.setOwnPath(path, true)));
    else await attempt(() => backend.libraries.create(path, inspection.name));
  };

  const readOnly = async () => {
    if (!asking) return;
    const { path } = asking;
    setAsking(null);
    await run(() => backend.sources.add(path));
  };

  const openFolder = (key: string) =>
    attempt(async () => {
      await backend.libraries.openFolder(key);
    });

  return (
    <>
      <p className="muted hint">{t("sources.intro")}</p>
      {problem && (
        <p className="sim-warning" role="alert">
          {problem}
        </p>
      )}
      {notice && (
        <p className="designer-notice" role="status">
          {notice}
        </p>
      )}

      <h3>{t("libraries.own.title")}</h3>
      {own && (
        <div className="source-own" data-testid="own-library">
          <span className="muted selectable" data-testid="own-library-path">
            {own.path ?? t("libraries.own.noPath")}
          </span>
          <span>
            {own.present
              ? t("libraries.own.counts", { symbols: count.format(own.symbols), footprints: count.format(own.footprints) })
              : t("libraries.own.notYet")}
            {own.unreadable > 0 && ` ${t("sources.unreadable", { count: own.unreadable })}`}
          </span>
          {own.migrated !== null && own.legacyFile && (
            <span className="muted">{t("libraries.own.migrated", { count: own.migrated, file: own.legacyFile })}</span>
          )}
          <div className="sim-actions">
            <button type="button" disabled={!own.path} onClick={() => void openFolder("own")}>
              {t("libraries.openFolder")}
            </button>
            <button type="button" onClick={() => void moveOwn()}>
              {t("libraries.own.change")}
            </button>
            {own.path !== own.defaultPath && own.defaultPath && (
              <button
                type="button"
                onClick={() => void attempt(async () => takeOwnInfo(await backend.libraries.setOwnPath(null, false)))}
              >
                {t("libraries.own.useDefault")}
              </button>
            )}
          </div>
        </div>
      )}

      <h3>{t("libraries.base.title")}</h3>
      <div className="source-own" data-testid="base-library" data-status={base?.status ?? "missing"}>
        {base?.status === "ready" ? (
          <>
            <strong>{base.name}</strong>
            <span>{t("libraries.own.counts", { symbols: count.format(base.symbols), footprints: count.format(base.footprints) })}</span>
            <span>{t("libraries.base.readOnly")}</span>
            <span>{t("sources.license", { license: base.license })}</span>
          </>
        ) : (
          <span className="muted">{t(base?.status === "indexing" ? "libraries.base.indexing" : "libraries.base.missing")}</span>
        )}
      </div>
      <LibraryDownloadCard />

      <h3>{t("sources.title")}</h3>
      {found.map((path) => (
        <div key={path} className="source-found">
          <span>{t("sources.found", { path })}</span>
          <button type="button" className="primary" onClick={() => void run(() => backend.sources.add(path))}>
            {t("sources.addFound")}
          </button>
        </div>
      ))}
      <ul className="source-list" aria-label={t("sources.title")}>
        {sources.map((source) => (
          <li key={source.id} data-testid="library-source" data-kind={source.kind}>
            <div className="source-head">
              <strong>{source.name}</strong>
              <span className="source-kind">{t(`sources.kind.${source.kind}`)}</span>
              <span className={`source-status source-status-${source.status}`}>{t(`sources.status.${source.status}`)}</span>
            </div>
            <span className="muted selectable">{source.path}</span>
            {source.status === "ready" && source.kind === "tronic" && (
              <span>
                {t("libraries.own.counts", { symbols: count.format(source.symbols), footprints: count.format(source.footprints) })}
                {source.unreadable > 0 && ` ${t("sources.unreadable", { count: source.unreadable })}`}
              </span>
            )}
            {source.status === "ready" && source.kind === "kicad" && (
              <span>
                {t("sources.counts", {
                  usable: count.format(source.usable),
                  symbols: count.format(source.symbols),
                  footprints: count.format(source.footprints),
                  usableFootprints: count.format(source.usableFootprints),
                })}
                {source.unreadable > 0 && ` ${t("sources.unreadable", { count: source.unreadable })}`}
              </span>
            )}
            {source.status === "ready" &&
              source.kind === "kicad" &&
              (source.usable < source.symbols || source.usableFootprints < source.footprints) && (
                <span className="muted">{t("sources.notUsable")}</span>
              )}
            <span>{source.license ? t("sources.license", { license: source.license }) : t("sources.licenseNotSet")}</span>
            <div className="sim-actions">
              {source.kind === "tronic" && (
                <button type="button" disabled={source.status !== "ready"} onClick={() => void openFolder(source.id)}>
                  {t("libraries.openFolder")}
                </button>
              )}
              <button type="button" disabled={source.status === "indexing"} onClick={() => void run(() => backend.sources.reindex(source.id))}>
                {t(source.kind === "tronic" ? "sources.reread" : "sources.reindex")}
              </button>
              <button type="button" onClick={() => void run(() => backend.sources.remove(source.id))}>
                {t("sources.remove")}
              </button>
            </div>
          </li>
        ))}
      </ul>
      {sources.length === 0 && <p className="muted">{t("sources.none")}</p>}
      <div className="sim-actions">
        <button type="button" onClick={() => void addFolder()}>
          {t("sources.addFolder")}
        </button>
        <button type="button" onClick={() => void createLibrary()}>
          {t("libraries.create")}
        </button>
      </div>
      {asking && (
        <LibrarySetupDialog
          folder={asking}
          onSetUp={() => void setUp()}
          onReadOnly={asking.purpose === "source" ? () => void readOnly() : undefined}
          onCancel={() => setAsking(null)}
        />
      )}
    </>
  );
}

