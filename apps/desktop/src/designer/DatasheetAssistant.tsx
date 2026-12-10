import { useEffect, useMemo, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import { backend, DatasheetOpened, DatasheetPrepared, DatasheetProgress, DatasheetReply } from "../api/backend";
import { ConsentDialog } from "../ai/AiPanel";
import { Modal } from "../components/dialogs";
import { errorMessage } from "../components/format";
import { packageFamilies, suggestPages } from "./model";
import { PinoutResult } from "./pinouts";

type Stage =
  | { kind: "pages"; opened: DatasheetOpened; chosen: Set<number> }
  | { kind: "consent"; prepared: DatasheetPrepared }
  | { kind: "sending"; prepared: DatasheetPrepared; text: string };

/**
 * Reads a datasheet chosen by the user and asks the configured model for a
 * part. The pages are read on this computer; the user picks which go out,
 * sees exactly what is sent and, for an external provider, agrees to this
 * one request. The answer only fills the designer.
 */
export function DatasheetAssistant(props: {
  configured: boolean;
  onReply: (reply: DatasheetReply) => void;
  /** Pinout drawings found in the datasheet, with the name the model proposed. */
  onPinouts: (result: PinoutResult, proposedName: string | null) => void;
  /** The file that was chosen, to keep as the part's datasheet. */
  onFile?: (path: string) => void;
}) {
  const { t, i18n } = useTranslation();
  const [stage, setStage] = useState<Stage | null>(null);
  const [problem, setProblem] = useState<string | null>(null);
  const [reading, setReading] = useState(false);
  const activeId = useRef<number | null>(null);
  // The drawings are read on this computer while the model answers.
  const pinouts = useRef<Promise<PinoutResult | null> | null>(null);

  // How far reading the drawings is; null while nothing is read.
  const [progress, setProgress] = useState<DatasheetProgress | null>(null);
  useEffect(() => {
    const pending = backend.designer.datasheet.onProgress(setProgress);
    return () => {
      void pending.then((unlisten) => unlisten());
    };
  }, []);

  useEffect(() => {
    const pending = backend.ai.onText((id, piece) => {
      if (id !== activeId.current) return;
      setStage((current) => (current?.kind === "sending" ? { ...current, text: current.text + piece } : current));
    });
    return () => {
      void pending.then((unlisten) => unlisten());
    };
  }, []);

  const choose = async () => {
    setProblem(null);
    try {
      const path = await backend.pickOpenFile(t("fileFilter.pdf"), "pdf");
      if (!path) return;
      props.onFile?.(path);
      setReading(true);
      const opened = await backend.designer.datasheet.open(path).finally(() => setReading(false));
      pinouts.current = backend.designer.datasheet
        .pinouts(path)
        .catch(() => null)
        .finally(() => setProgress(null));
      setStage({ kind: "pages", opened, chosen: new Set(suggestPages(opened.pages, opened.limit)) });
    } catch (error) {
      setProblem(errorMessage(t, error));
    }
  };

  const send = async (prepared: DatasheetPrepared, consent: "none" | "once") => {
    activeId.current = prepared.id;
    setStage({ kind: "sending", prepared, text: "" });
    try {
      const reply = await backend.designer.datasheet.send(prepared.id, consent);
      if (activeId.current !== prepared.id) return;
      if (reply.stop === "cancelled") setStage(null);
      else {
        setStage(null);
        props.onReply(reply);
        const found = await pinouts.current;
        if (found && found.pinouts.length > 0) props.onPinouts(found, reply.proposal?.name ?? null);
      }
    } catch (error) {
      if (activeId.current === prepared.id) {
        setStage(null);
        setProblem(errorMessage(t, error));
      }
    } finally {
      if (activeId.current === prepared.id) activeId.current = null;
    }
  };

  const prepare = async (chosen: Set<number>) => {
    try {
      const prepared = await backend.designer.datasheet.prepare([...chosen].sort((a, b) => a - b), i18n.language);
      if (prepared.needs_consent) setStage({ kind: "consent", prepared });
      else await send(prepared, "none");
    } catch (error) {
      setProblem(errorMessage(t, error));
    }
  };

  const stop = () => {
    activeId.current = null;
    setStage(null);
    void backend.ai.cancel();
  };

  // Without a model: only the drawings, read here.
  const readLocally = async () => {
    setProblem(null);
    try {
      const path = await backend.pickOpenFile(t("fileFilter.pdf"), "pdf");
      if (!path) return;
      props.onFile?.(path);
      setReading(true);
      const found = await backend.designer.datasheet.pinouts(path);
      if (found.pinouts.length === 0) setProblem(t("designer.pinouts.none"));
      else props.onPinouts(found, null);
    } catch (error) {
      setProblem(errorMessage(t, error));
    } finally {
      setReading(false);
      setProgress(null);
    }
  };

  return (
    <div className="datasheet-assistant">
      <button type="button" disabled={!props.configured || stage !== null} onClick={() => void choose()}>
        {t("designer.datasheet.start")}
      </button>
      <button type="button" disabled={reading || stage !== null} onClick={() => void readLocally()}>
        {reading ? t("designer.pinouts.reading") : t("designer.pinouts.start")}
      </button>
      {!props.configured && <p className="muted hint">{t("designer.datasheet.noProvider")}</p>}
      {(reading || progress) && <ReadingProgress progress={progress} />}
      {problem && (
        <p className="field-error" role="alert">
          {problem}
        </p>
      )}
      {stage?.kind === "pages" && (
        <PagePicker
          stage={stage}
          onChange={(chosen) => setStage({ ...stage, chosen })}
          onCancel={() => setStage(null)}
          onPrepare={() => void prepare(stage.chosen)}
        />
      )}
      {stage?.kind === "consent" && (
        <ConsentDialog
          prepared={stage.prepared}
          title={t("designer.datasheet.consentTitle")}
          allowProject={false}
          onAnswer={(consent) => {
            const prepared = stage.prepared;
            if (consent === "once") void send(prepared, "once");
            else setStage(null);
          }}
        />
      )}
      {stage?.kind === "sending" && (
        <Modal title={t("designer.datasheet.waiting")} onEscape={stop}>
          <p className="muted">{t("designer.datasheet.waitingHint", { model: stage.prepared.model })}</p>
          <pre className="sim-deck ai-payload" data-testid="datasheet-stream">
            {stage.text}
          </pre>
          <div className="modal-actions">
            <button type="button" onClick={stop}>
              {t("ai.chat.stop")}
            </button>
          </div>
        </Modal>
      )}
    </div>
  );
}

/** A bar for reading a datasheet: open while the text is read, then page by page. */
export function ReadingProgress(props: { progress: DatasheetProgress | null }) {
  const { t } = useTranslation();
  const { progress } = props;
  const counted = (progress?.stage === "drawings" || progress?.stage === "tables") && progress.total > 0;
  const label = counted ? t(`designer.progress.${progress.stage}`, { done: progress.done, total: progress.total }) : t("designer.progress.text");
  return (
    <div className="reading-progress" role="status" aria-live="polite" data-testid="datasheet-progress">
      <span>{label}</span>
      {counted ? <progress max={progress.total} value={progress.done} aria-label={label} /> : <progress aria-label={label} />}
    </div>
  );
}

function PagePicker(props: {
  stage: Extract<Stage, { kind: "pages" }>;
  onChange: (chosen: Set<number>) => void;
  onCancel: () => void;
  onPrepare: () => void;
}) {
  const { t } = useTranslation();
  const { opened, chosen } = props.stage;
  const total = useMemo(
    () => opened.pages.filter((page) => chosen.has(page.number)).reduce((sum, page) => sum + page.chars, 0),
    [opened, chosen],
  );
  const tooMuch = total > opened.limit;
  const families = useMemo(() => packageFamilies(opened.pages), [opened]);
  const toggle = (number: number) => {
    const next = new Set(chosen);
    if (next.has(number)) next.delete(number);
    else next.add(number);
    props.onChange(next);
  };
  return (
    <Modal title={t("designer.datasheet.pagesTitle", { name: opened.name })} onEscape={props.onCancel}>
      <p>{t("designer.datasheet.pagesHint")}</p>
      {families.length > 1 && (
        <p className="sim-warning" data-testid="datasheet-packages">
          {t("designer.datasheet.choosePackage", { families: families.join(", ") })}
        </p>
      )}
      <ul className="datasheet-pages" aria-label={t("designer.datasheet.pages")}>
        {opened.pages.map((page) => (
          <li key={page.number}>
            <label>
              <input type="checkbox" checked={chosen.has(page.number)} onChange={() => toggle(page.number)} />
              <strong>{t("designer.datasheet.page", { number: page.number })}</strong>
              <span className="muted"> · {t("designer.datasheet.chars", { count: page.chars })}</span>
              {page.topic && (
                <span className="datasheet-topic">
                  {page.topic === "pins"
                    ? t("designer.datasheet.topicPins")
                    : page.package
                      ? t("designer.datasheet.topicPackageNamed", { name: page.package })
                      : t("designer.datasheet.topicPackage")}
                </span>
              )}
              <span className="datasheet-excerpt muted">{page.excerpt || t("designer.datasheet.emptyPage")}</span>
            </label>
          </li>
        ))}
      </ul>
      <p className={tooMuch ? "field-error" : "muted"} data-testid="datasheet-total">
        {t("designer.datasheet.total", { count: total, limit: opened.limit })}
      </p>
      <div className="modal-actions">
        <button type="button" onClick={props.onCancel}>
          {t("common.cancel")}
        </button>
        <button type="button" className="primary" disabled={chosen.size === 0 || tooMuch} onClick={props.onPrepare}>
          {t("designer.datasheet.prepare")}
        </button>
      </div>
    </Modal>
  );
}
