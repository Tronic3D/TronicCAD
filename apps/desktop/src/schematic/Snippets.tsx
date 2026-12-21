// Snippets: parts of a schematic kept as files, to place again in any project
// (docs/specs/snippets.md). The files and all checks are in the backend.
import { FormEvent, useCallback, useEffect, useMemo, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import { backend, Snippet, SnippetFolder, SnippetList } from "../api/backend";
import { Modal } from "../components/dialogs";
import { icons } from "../components/icons";
import { IconTool } from "../components/IconTool";
import { ClipPreview } from "../components/Preview";
import { SymbolDef } from "./types";
import { shownReference } from "./units";

/** Longest name and description, as the backend checks them. */
export const SNIPPET_MAX_NAME = 80;
export const SNIPPET_MAX_DESCRIPTION = 2000;

/** Today as `YYYY-MM-DD` in local time, for the date a snippet was made. */
export function today(now = new Date()): string {
  const two = (n: number) => String(n).padStart(2, "0");
  return `${now.getFullYear()}-${two(now.getMonth() + 1)}-${two(now.getDate())}`;
}

/** The symbols of a snippet by id, as the drawing functions take them. */
export function symbolsOf(snippet: Snippet): Record<string, SymbolDef> {
  return Object.fromEntries(snippet.symbols.map((symbol) => [symbol.id, symbol]));
}

/** Snippets whose name or description contains every word of `search`. */
export function matchSnippets<T extends { snippet: Snippet }>(entries: T[], search: string): T[] {
  const words = search.toLowerCase().split(/\s+/).filter(Boolean);
  if (!words.length) return entries;
  return entries.filter((entry) => {
    const text = `${entry.snippet.name}\n${entry.snippet.description}`.toLowerCase();
    return words.every((word) => text.includes(word));
  });
}

/** References of the parts in a snippet, sorted naturally (R2 before R10). */
export function referencesOf(snippet: Snippet): string[] {
  return snippet.clip.components
    .map(shownReference)
    .filter(Boolean)
    .sort((a, b) => a.localeCompare(b, undefined, { numeric: true }));
}

/** The latest value, for callbacks given anew on every render. */
function useLatest<T>(value: T) {
  const ref = useRef(value);
  ref.current = value;
  return ref;
}

function useSnippets(onError: (error: unknown) => void) {
  const [list, setList] = useState<SnippetList | null>(null);
  const report = useLatest(onError);
  const reload = useCallback(() => {
    backend.snippets.list().then(setList).catch((error) => {
      setList({ snippets: [], unreadable: [] });
      report.current(error);
    });
  }, [report]);
  useEffect(reload, [reload]);
  return { list, reload };
}

/** Date, program, what it holds and its references. */
function SnippetInfo(props: { file: string; snippet: Snippet }) {
  const { t } = useTranslation();
  const { snippet } = props;
  const { clip } = snippet;
  const references = referencesOf(snippet);
  return (
    <dl className="snippet-info">
      <dt>{t("snippet.info.created")}</dt>
      <dd>{snippet.created || t("snippet.info.unknown")}</dd>
      <dt>{t("snippet.info.program")}</dt>
      <dd>{snippet.program || t("snippet.info.unknown")}</dd>
      <dt>{t("snippet.info.content")}</dt>
      <dd>
        {t("snippet.info.counts", {
          parts: clip.components.length,
          wires: clip.wires.length + clip.buses.length,
          labels: clip.labels.length,
        })}
      </dd>
      {references.length > 0 && (
        <>
          <dt>{t("snippet.info.references")}</dt>
          <dd>{references.join(", ")}</dd>
        </>
      )}
      <dt>{t("snippet.info.file")}</dt>
      <dd className="snippet-file">{props.file}</dd>
    </dl>
  );
}

function Unreadable(props: { files: string[] }) {
  const { t } = useTranslation();
  if (!props.files.length) return null;
  return (
    <p className="snippet-warning" role="status">
      {t("snippet.unreadableFiles", { count: props.files.length, files: props.files.join(", ") })}
    </p>
  );
}

/** Name and description for the selected elements. */
export function SnippetSaveDialog(props: {
  count: number;
  onCancel: () => void;
  onSave: (name: string, description: string) => Promise<boolean>;
}) {
  const { t } = useTranslation();
  const [name, setName] = useState("");
  const [description, setDescription] = useState("");
  const [busy, setBusy] = useState(false);
  const submit = (event: FormEvent) => {
    event.preventDefault();
    if (!name.trim() || busy) return;
    setBusy(true);
    void props.onSave(name, description).then((saved) => {
      if (!saved) setBusy(false);
    });
  };
  return (
    <Modal title={t("snippet.saveTitle")} onEscape={props.onCancel}>
      <form onSubmit={submit} data-testid="snippet-save-dialog">
        <p className="muted">{t("snippet.selectedCount", { count: props.count })}</p>
        <label className="field">
          <span>{t("snippet.name")}</span>
          <input autoFocus maxLength={SNIPPET_MAX_NAME} value={name} onChange={(event) => setName(event.target.value)} />
        </label>
        <label className="field">
          <span>{t("snippet.description")}</span>
          <textarea
            rows={4}
            maxLength={SNIPPET_MAX_DESCRIPTION}
            value={description}
            onChange={(event) => setDescription(event.target.value)}
          />
        </label>
        <div className="modal-actions">
          <button type="button" onClick={props.onCancel}>
            {t("common.cancel")}
          </button>
          <button type="submit" className="primary" disabled={!name.trim() || busy}>
            {t("snippet.save")}
          </button>
        </div>
      </form>
    </Modal>
  );
}

/**
 * The list of snippets at the left edge of the schematic editor. Choosing
 * one closes it; the editor then hangs the snippet at the pointer.
 */
export function SnippetPanel(props: {
  onChoose: (file: string, snippet: Snippet) => void;
  onClose: () => void;
  onError: (error: unknown) => void;
}) {
  const { t } = useTranslation();
  const { onClose } = props;
  const { list } = useSnippets(props.onError);
  const [search, setSearch] = useState("");
  const shown = useMemo(() => matchSnippets(list?.snippets ?? [], search), [list, search]);
  useEffect(() => {
    const onKey = (event: KeyboardEvent) => {
      if (event.key === "Escape") onClose();
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [onClose]);
  return (
    <aside className="snippet-panel" aria-label={t("snippet.panelTitle")} data-testid="snippet-panel">
      <div className="snippet-panel-head">
        <h2>{t("snippet.panelTitle")}</h2>
        <IconTool label={t("common.close")} icon={icons.close} onClick={props.onClose} />
      </div>
      <input
        className="library-search"
        type="search"
        autoFocus
        placeholder={t("snippet.search")}
        aria-label={t("snippet.search")}
        value={search}
        onChange={(event) => setSearch(event.target.value)}
      />
      <Unreadable files={list?.unreadable ?? []} />
      <div className="snippet-list">
        {list && list.snippets.length === 0 && <p className="muted">{t("snippet.none")}</p>}
        {list && list.snippets.length > 0 && shown.length === 0 && <p className="muted">{t("snippet.noMatch")}</p>}
        {shown.map(({ file, snippet }) => (
          <button
            key={file}
            type="button"
            className="snippet-card"
            data-testid="snippet-card"
            onClick={() => props.onChoose(file, snippet)}
          >
            <strong>{snippet.name}</strong>
            <ClipPreview clip={snippet.clip} symbols={symbolsOf(snippet)} label={snippet.name} width={268} height={150} />
            {snippet.description && <span className="snippet-description">{snippet.description}</span>}
            <SnippetInfo file={file} snippet={snippet} />
          </button>
        ))}
      </div>
    </aside>
  );
}

/** Where the snippet files are; changeable, or back to the default folder. */
export function SnippetFolderField(props: { onError: (error: unknown) => void; onChanged?: () => void }) {
  const { t } = useTranslation();
  const report = useLatest(props.onError);
  const [folder, setFolder] = useState<SnippetFolder | null>(null);
  useEffect(() => {
    backend.snippets.folder().then(setFolder).catch((error) => report.current(error));
  }, [report]);
  const change = async (path: string | null) => {
    try {
      setFolder(await backend.snippets.setFolder(path));
      props.onChanged?.();
    } catch (error) {
      report.current(error);
    }
  };
  const choose = async () => {
    const path = await backend.pickDirectory();
    if (path) await change(path);
  };
  return (
    <div className="field snippet-folder">
      <span>{t("snippet.folder")}</span>
      <code data-testid="snippet-folder">
        {folder?.path ?? "–"}
        {folder?.default ? ` ${t("snippet.folderDefault")}` : ""}
      </code>
      <div className="snippet-folder-actions">
        <button type="button" onClick={() => void choose()}>
          {t("snippet.chooseFolder")}
        </button>
        <button type="button" disabled={!folder || folder.default} onClick={() => void change(null)}>
          {t("snippet.resetFolder")}
        </button>
      </div>
    </div>
  );
}

/** Werkzeuge → Snippets verwalten: rename, describe, delete, new from the selection. */
export function SnippetManager(props: {
  /** True when the schematic editor is open with something selected. */
  canCreate: boolean;
  onCreate: () => void;
  onClose: () => void;
  onError: (error: unknown) => void;
}) {
  const { t } = useTranslation();
  const { list, reload } = useSnippets(props.onError);
  const [chosen, setChosen] = useState<string | null>(null);
  const [name, setName] = useState("");
  const [description, setDescription] = useState("");
  const [confirming, setConfirming] = useState(false);
  const [search, setSearch] = useState("");
  const entries = useMemo(() => matchSnippets(list?.snippets ?? [], search), [list, search]);
  const entry = list?.snippets.find((item) => item.file === chosen) ?? null;

  const choose = (file: string) => {
    const found = list?.snippets.find((item) => item.file === file);
    setChosen(file);
    setName(found?.snippet.name ?? "");
    setDescription(found?.snippet.description ?? "");
    setConfirming(false);
  };
  const changed = entry !== null && (name !== entry.snippet.name || description !== entry.snippet.description);

  const apply = async () => {
    if (!entry) return;
    try {
      const file = await backend.snippets.rename(entry.file, name, description);
      setChosen(file);
      reload();
    } catch (error) {
      props.onError(error);
    }
  };
  const remove = async () => {
    if (!entry) return;
    try {
      await backend.snippets.remove(entry.file);
      setChosen(null);
      setConfirming(false);
      reload();
    } catch (error) {
      props.onError(error);
    }
  };

  return (
    <Modal title={t("snippet.manageTitle")} onEscape={props.onClose}>
      <div className="snippet-manager" data-testid="snippet-manager">
        <div className="snippet-manager-list">
          <input
            className="library-search"
            type="search"
            placeholder={t("snippet.search")}
            aria-label={t("snippet.search")}
            value={search}
            onChange={(event) => setSearch(event.target.value)}
          />
          <Unreadable files={list?.unreadable ?? []} />
          {list && list.snippets.length === 0 && <p className="muted">{t("snippet.none")}</p>}
          <ul role="listbox" aria-label={t("snippet.manageTitle")}>
            {entries.map((item) => (
              <li key={item.file}>
                <button
                  type="button"
                  role="option"
                  aria-selected={item.file === chosen}
                  className={item.file === chosen ? "active" : ""}
                  onClick={() => choose(item.file)}
                >
                  {item.snippet.name}
                </button>
              </li>
            ))}
          </ul>
          <button type="button" disabled={!props.canCreate} title={props.canCreate ? undefined : t("snippet.newHint")} onClick={props.onCreate}>
            {t("snippet.new")}
          </button>
        </div>
        <div className="snippet-manager-detail">
          {entry ? (
            <>
              <ClipPreview clip={entry.snippet.clip} symbols={symbolsOf(entry.snippet)} label={entry.snippet.name} width={300} height={170} />
              <label className="field">
                <span>{t("snippet.name")}</span>
                <input maxLength={SNIPPET_MAX_NAME} value={name} onChange={(event) => setName(event.target.value)} />
              </label>
              <label className="field">
                <span>{t("snippet.description")}</span>
                <textarea
                  rows={3}
                  maxLength={SNIPPET_MAX_DESCRIPTION}
                  value={description}
                  onChange={(event) => setDescription(event.target.value)}
                />
              </label>
              <SnippetInfo file={entry.file} snippet={entry.snippet} />
              {confirming ? (
                <div className="snippet-confirm" role="alert">
                  <p>{t("snippet.confirmDelete", { name: entry.snippet.name })}</p>
                  <button type="button" onClick={() => setConfirming(false)}>
                    {t("common.cancel")}
                  </button>
                  <button type="button" className="danger" onClick={() => void remove()}>
                    {t("snippet.delete")}
                  </button>
                </div>
              ) : (
                <div className="modal-actions">
                  <button type="button" onClick={() => setConfirming(true)}>
                    {t("snippet.delete")}
                  </button>
                  <button type="button" className="primary" disabled={!changed || !name.trim()} onClick={() => void apply()}>
                    {t("snippet.applyChanges")}
                  </button>
                </div>
              )}
            </>
          ) : (
            <p className="muted">{t("snippet.chooseOne")}</p>
          )}
        </div>
      </div>
      <SnippetFolderField onError={props.onError} onChanged={reload} />
      <div className="modal-actions">
        <button type="button" onClick={props.onClose}>
          {t("common.close")}
        </button>
      </div>
    </Modal>
  );
}
