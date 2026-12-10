// Sharing own parts with everyone (docs/specs/sharing.md): switched on
// here, a part chosen and shown exactly as it goes out, sent only with the
// consent to CC BY-SA 4.0, then followed until it is accepted.
import { useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import { backend, OwnPartEntry, ShareSettings, SharePreview, SubmissionView } from "../api/backend";
import { errorMessage } from "../components/format";
import { FootprintPreview, SymbolPreview } from "../components/Preview";
import type { SymbolDef } from "../schematic/types";

const statusOf = (entry: SubmissionView) => entry.status?.status ?? "submitted";

export function ShareSection(props: { onFailure: (message: string | null) => void }) {
  const { t } = useTranslation();
  const { onFailure } = props;
  const [settings, setSettings] = useState<ShareSettings | null>(null);
  const [server, setServer] = useState("");
  const [parts, setParts] = useState<OwnPartEntry[]>([]);
  const [chosen, setChosen] = useState("");
  const [ownModel, setOwnModel] = useState(false);
  const [anonymous, setAnonymous] = useState(false);
  const [name, setName] = useState("");
  const [contact, setContact] = useState("");
  const [consent, setConsent] = useState(false);
  const [preview, setPreview] = useState<SharePreview | null>(null);
  const [previewProblem, setPreviewProblem] = useState<string | null>(null);
  const [submissions, setSubmissions] = useState<SubmissionView[]>([]);
  const [busy, setBusy] = useState(false);
  const [notice, setNotice] = useState<string | null>(null);

  useEffect(() => {
    Promise.all([backend.share.settings(), backend.designer.list(), backend.share.submissions()])
      .then(([found, own, sent]) => {
        setSettings(found);
        setServer(found.server);
        setParts(own);
        setSubmissions(sent);
      })
      .catch((error: unknown) => onFailure(errorMessage(t, error)));
  }, [onFailure, t]);

  const part = parts.find((entry) => `${entry.library}/${entry.id}` === chosen);
  useEffect(() => {
    setPreview(null);
    setPreviewProblem(null);
    if (!part) return;
    let live = true;
    backend.share
      .preview(part.id, part.library, ownModel)
      .then((found) => live && setPreview(found))
      .catch((error: unknown) => live && setPreviewProblem(errorMessage(t, error)));
    return () => {
      live = false;
    };
  }, [part?.id, part?.library, ownModel, t]);

  const saveSettings = async (enabled: boolean) => {
    onFailure(null);
    const before = settings;
    // The box follows the click at once and goes back if saving fails.
    if (settings) setSettings({ ...settings, enabled });
    try {
      const saved = await backend.share.setSettings(server, enabled);
      setSettings(saved);
      setServer(saved.server);
    } catch (error) {
      setSettings(before);
      onFailure(errorMessage(t, error));
    }
  };

  const send = async () => {
    if (!part) return;
    setBusy(true);
    setNotice(null);
    onFailure(null);
    try {
      const list = await backend.share.submit({
        id: part.id,
        library: part.library,
        ownModel,
        attribution: anonymous ? null : name.trim() || null,
        contact: contact.trim() || null,
        consent,
      });
      setSubmissions(list);
      setConsent(false);
      setNotice(t("share.sent", { name: part.name }));
    } catch (error) {
      onFailure(errorMessage(t, error));
    } finally {
      setBusy(false);
    }
  };

  const refresh = async () => {
    onFailure(null);
    try {
      setSubmissions(await backend.share.refresh());
    } catch (error) {
      onFailure(errorMessage(t, error));
    }
  };

  const withdraw = async (id: string) => {
    onFailure(null);
    try {
      setSubmissions(await backend.share.withdraw(id));
    } catch (error) {
      onFailure(errorMessage(t, error));
    }
  };

  if (!settings) return <p className="muted">{t("share.loading")}</p>;
  const ready = settings.enabled && preview !== null && consent && (anonymous || name.trim() !== "") && !busy;

  return (
    <div className="share-section" data-testid="share-section">
      <p className="muted hint">{t("share.intro")}</p>
      <fieldset>
        <legend>{t("share.server.title")}</legend>
        <label className="field">
          <span>{t("share.server.address")}</span>
          <input value={server} maxLength={300} onChange={(event) => setServer(event.target.value)} />
        </label>
        <label className="check-row">
          <input type="checkbox" checked={settings.enabled} onChange={(event) => void saveSettings(event.target.checked)} />
          <span>{t("share.server.enabled")}</span>
        </label>
        <button type="button" onClick={() => void saveSettings(settings.enabled)}>
          {t("share.server.save")}
        </button>
        <p className="muted hint">{t("share.server.hint", { address: settings.defaultServer })}</p>
      </fieldset>

      <fieldset>
        <legend>{t("share.part.title")}</legend>
        <label className="field">
          <span>{t("share.part.choose")}</span>
          <select value={chosen} onChange={(event) => setChosen(event.target.value)}>
            <option value="">–</option>
            {parts.map((entry) => (
              <option key={`${entry.library}/${entry.id}`} value={`${entry.library}/${entry.id}`}>
                {entry.name}
              </option>
            ))}
          </select>
        </label>
        {parts.length === 0 && <p className="muted hint">{t("share.part.none")}</p>}
        {previewProblem && (
          <p className="sim-warning" role="alert">
            {previewProblem}
          </p>
        )}
        {preview && (
          <div className="share-preview" data-testid="share-preview">
            <div className="review-pictures">
              <SymbolPreview symbol={preview.symbol as unknown as SymbolDef} label={t("share.part.symbol")} width={150} height={110} />
              {preview.footprint && (
                <FootprintPreview footprint={preview.footprint} label={t("share.part.footprint")} width={150} height={110} />
              )}
            </div>
            <ul className="share-contents">
              <li>{t("share.contents.symbol", { name: preview.summary.name, pins: preview.summary.pins })}</li>
              <li>
                {preview.footprint
                  ? t("share.contents.footprint", { pads: preview.summary.pads, bodies: preview.summary.bodyParts })
                  : t("share.contents.noFootprint")}
              </li>
              <li>{preview.summary.model ? t("share.contents.model", { name: preview.summary.model }) : t("share.contents.noModel")}</li>
              {preview.summary.modelLeftOut && <li>{t("share.contents.modelLeftOut")}</li>}
              <li>{preview.summary.datasheet ? t("share.contents.datasheet", { link: preview.summary.datasheet }) : t("share.contents.noDatasheet")}</li>
              {preview.summary.datasheetLeftOut && <li>{t("share.contents.datasheetLeftOut")}</li>}
              <li>{t("share.contents.size", { size: Math.max(1, Math.round(preview.summary.bytes / 1024)) })}</li>
            </ul>
            <label className="check-row">
              <input type="checkbox" checked={ownModel} onChange={(event) => setOwnModel(event.target.checked)} />
              <span>{t("share.part.ownModel")}</span>
            </label>
          </div>
        )}
      </fieldset>

      <fieldset>
        <legend>{t("share.credit.title")}</legend>
        <label className="check-row">
          <input type="checkbox" checked={anonymous} onChange={(event) => setAnonymous(event.target.checked)} />
          <span>{t("share.credit.anonymous")}</span>
        </label>
        {!anonymous && (
          <label className="field">
            <span>{t("share.credit.name")}</span>
            <input value={name} maxLength={80} onChange={(event) => setName(event.target.value)} />
          </label>
        )}
        <label className="field">
          <span>{t("share.credit.contact")}</span>
          <input type="email" value={contact} maxLength={120} onChange={(event) => setContact(event.target.value)} />
        </label>
        <p className="muted hint">{t("share.credit.hint")}</p>
        <label className="check-row">
          <input type="checkbox" checked={consent} onChange={(event) => setConsent(event.target.checked)} />
          <span>{t("share.consent")}</span>
        </label>
        <p className="muted hint">{t("share.recipient", { address: settings.server })}</p>
        {!settings.enabled && <p className="muted hint">{t("share.off")}</p>}
        <button type="button" className="primary" disabled={!ready} onClick={() => void send()}>
          {t("share.send")}
        </button>
        {notice && (
          <p className="muted hint" role="status">
            {notice}
          </p>
        )}
      </fieldset>

      <fieldset>
        <legend>{t("share.list.title")}</legend>
        {submissions.length === 0 ? (
          <p className="muted hint">{t("share.list.empty")}</p>
        ) : (
          <>
            <button type="button" onClick={() => void refresh()}>
              {t("share.list.refresh")}
            </button>
            <ul className="share-list" data-testid="share-list">
              {submissions.map((entry) => (
                <li key={entry.id}>
                  <strong>{entry.name}</strong> · {entry.sentAt.slice(0, 10)} ·{" "}
                  <span className={`share-status status-${statusOf(entry)}`}>{t(`share.status.${statusOf(entry)}`)}</span>
                  {entry.status?.status === "accepted" && entry.status.link && <> · {entry.status.link}</>}
                  {entry.status?.status === "rejected" && entry.status.reason && <> · {entry.status.reason}</>}
                  {entry.problem && <span className="field-error"> · {t(`errors.${entry.problem}`)}</span>}
                  {(statusOf(entry) === "submitted" || statusOf(entry) === "in_review") && (
                    <button type="button" className="link-button" onClick={() => void withdraw(entry.id)}>
                      {t("share.list.withdraw")}
                    </button>
                  )}
                </li>
              ))}
            </ul>
          </>
        )}
      </fieldset>
    </div>
  );
}
