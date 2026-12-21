// Moving an older project onto the symbols of the TronicCAD library: the
// plan "alt → neu" first, then one undo step. Nothing changes before
// "Umstellen".
import { useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import { backend, MigrationGroup, MigrationReport, MigrationTarget, SourceHit } from "../api/backend";
import { Modal } from "../components/dialogs";
import { SymbolPreview } from "../components/Preview";

const SKIP_KEY = "troniccad.migration.skip";

/** The user asked not to be asked again for this project. */
export function migrationSkipped(path: string): boolean {
  try {
    return (JSON.parse(localStorage.getItem(SKIP_KEY) ?? "[]") as string[]).includes(path);
  } catch {
    return false;
  }
}

export function skipMigration(path: string) {
  try {
    const list = JSON.parse(localStorage.getItem(SKIP_KEY) ?? "[]") as string[];
    if (!list.includes(path)) localStorage.setItem(SKIP_KEY, JSON.stringify([...list, path].slice(-200)));
  } catch {
    localStorage.setItem(SKIP_KEY, JSON.stringify([path]));
  }
}

/** A group can be swapped when it has a target whose pins all fit. */
export function swappable(group: MigrationGroup): boolean {
  return group.target !== null && group.target.pins.length > 0;
}

/** The groups ticked at the start: every one that fits, but no guess by name and no part that would be split into its units. */
export function initialTicks(groups: MigrationGroup[]): Set<string> {
  return new Set(groups.filter((group) => swappable(group) && !group.guessed && !group.split).map((group) => group.symbol));
}

function Choose(props: {
  group: MigrationGroup;
  onChosen: (target: MigrationTarget) => void;
  onError: (error: unknown) => void;
}) {
  const { t } = useTranslation();
  const { onError } = props;
  const [query, setQuery] = useState("");
  const [hits, setHits] = useState<SourceHit[]>([]);
  useEffect(() => {
    if (query.trim().length < 2) {
      setHits([]);
      return;
    }
    let live = true;
    const timer = window.setTimeout(() => {
      backend.sources
        .search(query)
        .then((found) => live && setHits(found.filter((hit) => hit.id.startsWith("lib:") && !hit.skipped).slice(0, 30)))
        .catch(onError);
    }, 200);
    return () => {
      live = false;
      window.clearTimeout(timer);
    };
  }, [query, onError]);
  return (
    <div className="migration-choose">
      <input
        type="search"
        value={query}
        autoFocus
        placeholder={t("migration.searchPlaceholder")}
        aria-label={t("migration.search", { name: props.group.name })}
        onChange={(event) => setQuery(event.target.value)}
      />
      <ul className="migration-hits">
        {hits.map((hit) => (
          <li key={hit.id}>
            <button
              type="button"
              title={hit.description}
              onClick={() => backend.migration.check(props.group.symbol, hit.id).then(props.onChosen).catch(onError)}
            >
              {hit.name}
            </button>
          </li>
        ))}
      </ul>
    </div>
  );
}

export function MigrationDialog(props: {
  onClose: () => void;
  onApplied: () => void;
  onAssign: () => void;
  onError: (error: unknown) => void;
}) {
  const { t } = useTranslation();
  const { onError } = props;
  const [groups, setGroups] = useState<MigrationGroup[] | null>(null);
  const [ticked, setTicked] = useState<Set<string>>(new Set());
  const [choosing, setChoosing] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const [report, setReport] = useState<MigrationReport | null>(null);

  useEffect(() => {
    backend.migration
      .plan()
      .then((plan) => {
        setGroups(plan);
        setTicked(initialTicks(plan));
      })
      .catch(onError);
  }, [onError]);

  const choose = (group: MigrationGroup, target: MigrationTarget) => {
    setGroups((current) => current?.map((g) => (g.symbol === group.symbol ? { ...g, target } : g)) ?? null);
    setTicked((current) => {
      const next = new Set(current);
      if (target.pins.length > 0) next.add(group.symbol);
      else next.delete(group.symbol);
      return next;
    });
    setChoosing(null);
  };

  const apply = async () => {
    if (!groups) return;
    setBusy(true);
    try {
      const choices = groups
        .filter((group) => ticked.has(group.symbol) && swappable(group))
        .map((group) => ({ old: group.symbol, new: group.target?.symbol ?? "" }));
      const done = await backend.migration.apply(choices);
      setReport(done);
      if (done.replaced.length + done.split.length > 0) props.onApplied();
    } catch (error) {
      onError(error);
    } finally {
      setBusy(false);
    }
  };

  if (report) {
    return (
      <Modal title={t("migration.doneTitle")} onEscape={props.onClose}>
        {(report.replaced.length > 0 || report.split.length === 0) && <p>{t("migration.replaced", { count: report.replaced.length })}</p>}
        {report.split.length > 0 && <p data-testid="migration-split">{t("migration.splitDone", { references: report.split.join(", ") })}</p>}
        {report.kept.length > 0 && (
          <>
            <p>{t("migration.keptIntro")}</p>
            <ul className="migration-kept">
              {report.kept.map((kept) => (
                <li key={kept.reference}>{t(`migration.kept.${kept.reason}`, { reference: kept.reference })}</li>
              ))}
            </ul>
          </>
        )}
        {report.footprint_cleared.length > 0 && (
          <p>{t("migration.footprintCleared", { references: report.footprint_cleared.join(", ") })}</p>
        )}
        {report.replaced.length + report.split.length > 0 && <p className="hint">{t("migration.undoHint")}</p>}
        <div className="modal-actions">
          <button type="button" onClick={props.onClose}>
            {t("common.close")}
          </button>
          {report.replaced.length > 0 && (
            <button type="button" className="primary" onClick={props.onAssign}>
              {t("migration.toAssign")}
            </button>
          )}
        </div>
      </Modal>
    );
  }

  const count = groups?.filter((group) => ticked.has(group.symbol) && swappable(group)).reduce((n, g) => n + g.references.length, 0) ?? 0;
  return (
    <Modal title={t("migration.title")} onEscape={props.onClose} wide>
      {groups === null ? (
        <p>{t("migration.loading")}</p>
      ) : groups.length === 0 ? (
        <p>{t("migration.nothing")}</p>
      ) : (
        <>
          <p>{t("migration.intro")}</p>
          <div className="migration-scroll">
            <table className="migration-table">
              <thead>
                <tr>
                  <th className="assign-tick" />
                  <th>{t("migration.old")}</th>
                  <th />
                  <th>{t("migration.new")}</th>
                  <th>{t("migration.status")}</th>
                </tr>
              </thead>
              <tbody>
                {groups.map((group) => {
                  const target = group.target;
                  const fits = swappable(group);
                  return (
                    <tr key={group.symbol}>
                      <td className="assign-tick">
                        <input
                          type="checkbox"
                          aria-label={t("migration.tick", { name: group.name })}
                          checked={ticked.has(group.symbol)}
                          disabled={!fits}
                          onChange={(event) =>
                            setTicked((current) => {
                              const next = new Set(current);
                              if (event.target.checked) next.add(group.symbol);
                              else next.delete(group.symbol);
                              return next;
                            })
                          }
                        />
                      </td>
                      <td>
                        <SymbolPreview symbol={group.definition} label={t("migration.oldPreview", { name: group.name })} width={120} height={80} />
                        <strong>{group.name}</strong>
                        <div className="migration-refs" title={group.references.join(", ")}>
                          {t("migration.parts", { count: group.references.length, references: group.references.slice(0, 8).join(", ") })}
                          {group.references.length > 8 ? " …" : ""}
                        </div>
                      </td>
                      <td className="migration-arrow" aria-hidden="true">
                        →
                      </td>
                      <td>
                        {target ? (
                          <>
                            <SymbolPreview symbol={target.definition} label={t("migration.newPreview", { name: target.name })} width={120} height={80} />
                            <strong title={target.description}>{target.name}</strong>
                          </>
                        ) : (
                          <span>{t("migration.noProposal")}</span>
                        )}
                        {!group.split && <div>
                          {choosing === group.symbol ? (
                            <Choose group={group} onChosen={(chosen) => choose(group, chosen)} onError={onError} />
                          ) : (
                            <button type="button" onClick={() => setChoosing(group.symbol)}>
                              {t("migration.choose")}
                            </button>
                          )}
                        </div>}
                      </td>
                      <td>
                        {group.split
                          ? t("migration.state.split", { count: target?.definition.units?.length ?? 0 })
                          : !target
                          ? t("migration.state.none")
                          : !fits
                            ? t("migration.state.pins")
                            : target.renumbered
                              ? t("migration.state.renumbered")
                              : t("migration.state.fits")}
                        {target && fits && group.guessed && <div className="muted">{t("migration.state.guessed")}</div>}
                      </td>
                    </tr>
                  );
                })}
              </tbody>
            </table>
          </div>
        </>
      )}
      <div className="modal-actions">
        <button type="button" onClick={props.onClose}>
          {t("common.cancel")}
        </button>
        <button type="button" className="primary" disabled={busy || count === 0} onClick={() => void apply()}>
          {t("migration.apply", { count })}
        </button>
      </div>
    </Modal>
  );
}
