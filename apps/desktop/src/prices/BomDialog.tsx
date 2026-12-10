import { FormEvent, useCallback, useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import { backend } from "../api/backend";
import { Modal } from "../components/dialogs";
import type { BomLine, BomView, PriceSettings, PriceSetup, ProviderState, Secrets } from "./types";

/** Where a provider's data comes from, as its terms ask it to be named. */
function attribution(provider: ProviderState, t: (key: string, options?: Record<string, unknown>) => string): string {
  if (provider.kind === "own") return t("prices.attribution.own", { name: provider.name });
  return t(`prices.attribution.${provider.kind}`);
}

function age(fetched: number, language: string, now = Date.now()): string {
  const minutes = Math.round((now / 1000 - fetched) / 60);
  const format = new Intl.RelativeTimeFormat(language, { numeric: "auto" });
  if (Math.abs(minutes) < 60) return format.format(-minutes, "minute");
  const hours = Math.round(minutes / 60);
  if (Math.abs(hours) < 48) return format.format(-hours, "hour");
  return format.format(-Math.round(hours / 24), "day");
}

/** One part number field per line; it sets the number on all parts of the line. */
function PartNumber(props: { line: BomLine; onSave: (line: BomLine, manufacturer: string, partNumber: string) => void }) {
  const { t } = useTranslation();
  const [manufacturer, setManufacturer] = useState(props.line.manufacturer ?? "");
  const [number, setNumber] = useState(props.line.part_number ?? "");
  useEffect(() => {
    setManufacturer(props.line.manufacturer ?? "");
    setNumber(props.line.part_number ?? "");
  }, [props.line.manufacturer, props.line.part_number]);
  const changed = manufacturer !== (props.line.manufacturer ?? "") || number !== (props.line.part_number ?? "");
  const save = () => changed && props.onSave(props.line, manufacturer, number);
  return (
    <span className="bom-part-number">
      <input
        aria-label={t("prices.manufacturer", { references: props.line.references.join(" ") })}
        placeholder={t("prices.manufacturerPlaceholder")}
        value={manufacturer}
        onChange={(event) => setManufacturer(event.target.value)}
        onBlur={save}
      />
      <input
        aria-label={t("prices.partNumber", { references: props.line.references.join(" ") })}
        placeholder={t("prices.partNumberPlaceholder")}
        value={number}
        onChange={(event) => setNumber(event.target.value)}
        onBlur={save}
        onKeyDown={(event) => event.key === "Enter" && save()}
      />
    </span>
  );
}

const SECRET_FIELDS: Record<string, string[]> = {
  mouser: ["key"],
  digikey: ["client_id", "client_secret"],
  tme: ["token", "secret"],
};

/** Keys and settings of the providers. Keys go to the key store and are never shown again. */
function Access(props: { setup: PriceSetup; onSave: (settings: PriceSettings, secrets: Secrets) => void }) {
  const { t } = useTranslation();
  const [settings, setSettings] = useState<PriceSettings>(props.setup.settings);
  const [secrets, setSecrets] = useState<Secrets>({});
  const secret = (provider: string, field: string) => (
    <label className="field" key={`${provider}-${field}`}>
      <span>{t(`prices.fields.${field}`)}</span>
      <input
        type="password"
        autoComplete="off"
        placeholder={props.setup.providers.find((p) => p.id === provider)?.ready ? t("prices.stored") : ""}
        value={secrets[provider]?.[field] ?? ""}
        onChange={(event) => setSecrets({ ...secrets, [provider]: { ...secrets[provider], [field]: event.target.value } })}
      />
    </label>
  );
  const text = (key: keyof Omit<PriceSettings, "own">) => (
    <label className="field" key={key}>
      <span>{t(`prices.fields.${key}`)}</span>
      <input value={settings[key]} onChange={(event) => setSettings({ ...settings, [key]: event.target.value })} />
    </label>
  );
  const submit = (event: FormEvent) => {
    event.preventDefault();
    props.onSave(settings, secrets);
    setSecrets({});
  };
  const name = (id: string) => props.setup.providers.find((provider) => provider.id === id)?.name ?? id;
  const own = (index: number, change: Partial<PriceSettings["own"][number]>) =>
    setSettings({ ...settings, own: settings.own.map((source, i) => (i === index ? { ...source, ...change } : source)) });
  return (
    <form onSubmit={submit} className="bom-access">
      <fieldset>
        <legend>{name("mouser")}</legend>
        {SECRET_FIELDS.mouser!.map((field) => secret("mouser", field))}
      </fieldset>
      <fieldset>
        <legend>{name("digikey")}</legend>
        {SECRET_FIELDS.digikey!.map((field) => secret("digikey", field))}
        {text("digikey_account_id")}
        {text("digikey_site")}
        {text("digikey_currency")}
      </fieldset>
      <fieldset>
        <legend>{name("tme")}</legend>
        {SECRET_FIELDS.tme!.map((field) => secret("tme", field))}
        {text("tme_country")}
        {text("tme_currency")}
      </fieldset>
      <fieldset>
        <legend>{t("prices.ownSources")}</legend>
        <p className="muted">{t("prices.ownHint")}</p>
        {settings.own.map((source, index) => (
          <div key={source.id || index} className="bom-own">
            <label className="field">
              <span>{t("prices.fields.name")}</span>
              <input value={source.name} onChange={(event) => own(index, { name: event.target.value })} />
            </label>
            <label className="field">
              <span>{t("prices.fields.url")}</span>
              <input value={source.url} onChange={(event) => own(index, { url: event.target.value })} />
            </label>
            {source.id && secret(`own:${source.id}`, "key")}
            <button type="button" onClick={() => setSettings({ ...settings, own: settings.own.filter((_, i) => i !== index) })}>
              {t("prices.removeSource")}
            </button>
          </div>
        ))}
        <button type="button" onClick={() => setSettings({ ...settings, own: [...settings.own, { id: "", name: "", url: "https://" }] })}>
          {t("prices.addSource")}
        </button>
      </fieldset>
      <p className="review-note">{t("prices.keysNote")}</p>
      <div className="modal-actions">
        <button type="submit" className="primary">
          {t("prices.saveAccess")}
        </button>
      </div>
    </form>
  );
}

/** Bill of materials with prices, stock and lead time per distributor. */
export function BomDialog(props: { onError: (error: unknown) => void; onClose: () => void }) {
  const { t, i18n } = useTranslation();
  const { onError } = props;
  const [boards, setBoards] = useState(1);
  const [view, setView] = useState<BomView | null>(null);
  const [setup, setSetup] = useState<PriceSetup | null>(null);
  const [asking, setAsking] = useState<ProviderState | null>(null);
  const [busy, setBusy] = useState<string | null>(null);
  const [showAccess, setShowAccess] = useState(false);

  const load = useCallback(() => {
    backend.prices.bom(boards).then(setView).catch(onError);
  }, [boards, onError]);
  useEffect(load, [load]);
  useEffect(() => {
    backend.prices.setup().then(setSetup).catch(onError);
  }, [onError]);

  const fetchFrom = async (provider: ProviderState) => {
    setBusy(provider.id);
    try {
      setView(await backend.prices.fetch(provider.id, boards));
    } catch (error) {
      onError(error);
    } finally {
      setBusy(null);
    }
  };
  const agreeAndFetch = async (provider: ProviderState) => {
    try {
      setSetup(await backend.prices.consent(provider.id, true));
      setAsking(null);
      await fetchFrom(provider);
    } catch (error) {
      onError(error);
    }
  };
  const revoke = async (provider: ProviderState) => {
    try {
      setSetup(await backend.prices.consent(provider.id, false));
      load();
    } catch (error) {
      onError(error);
    }
  };
  const savePartNumber = async (line: BomLine, manufacturer: string, partNumber: string) => {
    try {
      for (const [sheet, id] of line.parts) {
        await backend.schematic.apply(sheet, {
          type: "set_part_number",
          sheet,
          id,
          manufacturer: manufacturer.trim() || null,
          part_number: partNumber.trim() || null,
        });
      }
      load();
    } catch (error) {
      onError(error);
    }
  };

  const money = (value: number, currency: string) => {
    try {
      return new Intl.NumberFormat(i18n.language, { style: "currency", currency, maximumFractionDigits: 4 }).format(value);
    } catch {
      return `${value.toFixed(4)} ${currency}`;
    }
  };
  const providers = setup?.providers ?? [];
  const shown = providers.filter((p) => p.consent && view && Object.keys(view.totals).includes(p.id));

  if (asking && view) {
    return (
      <Modal title={t("prices.consentTitle", { name: asking.name })} onEscape={() => setAsking(null)}>
        <p>{t("prices.consentWhat", { name: asking.name })}</p>
        <ul className="bom-outgoing" data-testid="outgoing">
          {view.outgoing.map((part) => (
            <li key={part.part_number}>
              {part.part_number} · {part.quantity}
            </li>
          ))}
        </ul>
        <p>{t("prices.consentNot")}</p>
        <p className="review-note">{t(`prices.terms.${asking.kind}`, { name: asking.name })}</p>
        <p className="muted">{t("prices.consentRevoke")}</p>
        <div className="modal-actions">
          <button type="button" onClick={() => setAsking(null)}>
            {t("common.cancel")}
          </button>
          <button type="button" className="primary" onClick={() => void agreeAndFetch(asking)}>
            {t("prices.consentAgree")}
          </button>
        </div>
      </Modal>
    );
  }

  return (
    <Modal title={t("prices.title")} onEscape={props.onClose}>
      <div className="bom-head">
        <label className="field bom-boards">
          <span>{t("prices.boards")}</span>
          <input
            type="number"
            min={1}
            value={boards}
            onChange={(event) => setBoards(Math.max(1, Math.floor(Number(event.target.value) || 1)))}
          />
        </label>
        <div className="bom-providers">
          {providers.map((provider) => (
            <span key={provider.id} className="bom-provider" data-provider={provider.id}>
              {!provider.ready ? (
                <button type="button" onClick={() => setShowAccess(true)}>
                  {t("prices.setUp", { name: provider.name })}
                </button>
              ) : (
                <button
                  type="button"
                  disabled={busy !== null || !view || view.outgoing.length === 0}
                  onClick={() => (provider.consent ? void fetchFrom(provider) : setAsking(provider))}
                >
                  {busy === provider.id ? t("prices.asking", { name: provider.name }) : t("prices.ask", { name: provider.name })}
                </button>
              )}
              {provider.consent && (
                <button type="button" className="link-button" onClick={() => void revoke(provider)}>
                  {t("prices.revoke")}
                </button>
              )}
            </span>
          ))}
          <button type="button" onClick={() => setShowAccess(!showAccess)}>
            {t("prices.access")}
          </button>
        </div>
      </div>
      {showAccess && setup && (
        <Access
          setup={setup}
          onSave={(settings, secrets) =>
            backend.prices
              .configure(settings, secrets)
              .then((next) => {
                setSetup(next);
                setShowAccess(false);
              })
              .catch(onError)
          }
        />
      )}
      {view && view.rows.length === 0 && <p className="muted">{t("prices.empty")}</p>}
      {view && view.rows.length > 0 && (
        <div className="bom-table-wrap">
          <table className="bom-table">
            <thead>
              <tr>
                <th>{t("prices.columns.references")}</th>
                <th>{t("prices.columns.value")}</th>
                <th>{t("prices.columns.partNumber")}</th>
                <th>{t("prices.columns.quantity")}</th>
                {shown.map((provider) => (
                  <th key={provider.id}>{provider.name}</th>
                ))}
              </tr>
            </thead>
            <tbody>
              {view.rows.map(({ line, quotes }) => (
                <tr key={line.references.join(" ")} data-references={line.references.join(" ")}>
                  <td>{line.references.join(", ")}</td>
                  <td>
                    {line.value}
                    {line.footprint && <small className="muted"> {line.footprint}</small>}
                  </td>
                  <td>
                    <PartNumber line={line} onSave={(l, m, n) => void savePartNumber(l, m, n)} />
                  </td>
                  <td>{line.quantity * view.boards}</td>
                  {shown.map((provider) => {
                    const quote = quotes[provider.id];
                    return (
                      <td key={provider.id} data-provider={provider.id}>
                        {!line.part_number ? (
                          <span className="muted">{t("prices.noPartNumber")}</span>
                        ) : !quote ? (
                          <span className="muted">—</span>
                        ) : !quote.found ? (
                          <span className="muted">{t("prices.notFound")}</span>
                        ) : quote.cost ? (
                          <>
                            <strong>{money(quote.cost.total, quote.cost.currency)}</strong>
                            <small>
                              {" "}
                              {t("prices.each", { price: money(quote.cost.unit_price, quote.cost.currency), ordered: quote.cost.ordered })}
                            </small>
                            <br />
                            <small className={quote.cost.in_stock === false ? "erc-error" : "muted"}>
                              {quote.offer?.stock !== null && quote.offer?.stock !== undefined
                                ? t("prices.stock", { stock: quote.offer.stock })
                                : t("prices.stockUnknown")}
                              {quote.offer?.lead_time && ` · ${t("prices.leadTime", { time: quote.offer.lead_time })}`}
                              {` · ${age(quote.fetched, i18n.language)}`}
                            </small>
                          </>
                        ) : (
                          <span className="muted">{t("prices.noPrice")}</span>
                        )}
                      </td>
                    );
                  })}
                </tr>
              ))}
            </tbody>
            {shown.length > 0 && (
              <tfoot>
                <tr>
                  <th colSpan={4}>{t("prices.total", { boards: view.boards })}</th>
                  {shown.map((provider) => {
                    const total = view.totals[provider.id];
                    return (
                      <td key={provider.id} data-total={provider.id}>
                        {total && !total.mixed && total.currency ? <strong>{money(total.total, total.currency)}</strong> : "—"}
                        {total && total.missing > 0 && <small className="muted"> {t("prices.missing", { missing: total.missing })}</small>}
                        {total?.mixed && <small className="muted"> {t("prices.mixed")}</small>}
                      </td>
                    );
                  })}
                </tr>
              </tfoot>
            )}
          </table>
        </div>
      )}
      {shown.length > 0 && (
        <ul className="bom-attribution">
          {shown.map((provider) => (
            <li key={provider.id}>{attribution(provider, t)}</li>
          ))}
        </ul>
      )}
      <p className="review-note">{t("prices.note")}</p>
      <div className="modal-actions">
        <button type="button" onClick={props.onClose}>
          {t("common.close")}
        </button>
      </div>
    </Modal>
  );
}
