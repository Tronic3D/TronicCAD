import { FormEvent, useState } from "react";
import { useTranslation } from "react-i18next";
import { backend } from "../api/backend";
import { errorMessage } from "../components/format";
import { AiSettings, AiStatus, ProviderConfig, ProviderKind } from "./types";

// The provider of the assistant, set in the settings and used by every part of
// the program that asks it: the assistant, the datasheet and the translation.

const PRESETS: Record<string, ProviderConfig | null> = {
  rules: null,
  local: { kind: "open_ai_compatible", base_url: "http://localhost:11434", model: "", max_tokens: null },
  anthropic: { kind: "anthropic", base_url: "https://api.anthropic.com", model: "claude-opus-5-5", max_tokens: null },
  custom: { kind: "open_ai_compatible", base_url: "https://", model: "", max_tokens: null },
};

const gigabytes = (bytes: number, language: string) =>
  new Intl.NumberFormat(language, { maximumFractionDigits: 1 }).format(bytes / 1024 ** 3);

export function ProviderForm(props: {
  settings: AiSettings;
  onChanged: (settings: AiSettings) => void;
  onFailure: (message: string | null) => void;
}) {
  const { t, i18n } = useTranslation();
  const { settings, onChanged, onFailure } = props;
  const [preset, setPreset] = useState(() => {
    const config = settings.config;
    if (!config) return "rules";
    if (settings.locality === "local") return "local";
    return config.kind === "anthropic" ? "anthropic" : "custom";
  });
  const [form, setForm] = useState<ProviderConfig>(settings.config ?? (PRESETS.local as ProviderConfig));
  const [limit, setLimit] = useState(settings.config?.max_tokens?.toString() ?? "");
  const [key, setKey] = useState("");
  const [status, setStatus] = useState<AiStatus | null>(null);
  const [saved, setSaved] = useState(false);

  const run = async (action: () => Promise<AiSettings>) => {
    try {
      onFailure(null);
      onChanged(await action());
      return true;
    } catch (error) {
      onFailure(errorMessage(t, error));
      return false;
    }
  };

  const choosePreset = (name: string) => {
    setPreset(name);
    setSaved(false);
    setStatus(null);
    const next = PRESETS[name];
    if (next) setForm(next);
    else void run(() => backend.ai.setProvider(null));
  };

  const parsedLimit = limit.trim() === "" ? null : Number(limit);
  const limitValid = parsedLimit === null || (Number.isInteger(parsedLimit) && parsedLimit > 0);

  const submit = async (event: FormEvent) => {
    event.preventDefault();
    if (!limitValid) return;
    setSaved(await run(() => backend.ai.setProvider({ ...form, max_tokens: parsedLimit })));
  };

  const probe = async () => {
    try {
      onFailure(null);
      setStatus(await backend.ai.status());
    } catch (error) {
      onFailure(errorMessage(t, error));
    }
  };

  const update = (change: Partial<ProviderConfig>) => {
    setSaved(false);
    setForm({ ...form, ...change });
  };

  return (
    <>
      <label className="field">
        <span>{t("ai.provider.mode")}</span>
        <select value={preset} onChange={(event) => choosePreset(event.target.value)}>
          {Object.keys(PRESETS).map((name) => (
            <option key={name} value={name}>
              {t(`ai.provider.presets.${name}`)}
            </option>
          ))}
        </select>
      </label>
      {preset === "rules" && <p className="muted hint">{t("ai.provider.rulesHint")}</p>}
      {preset === "local" && <p className="muted hint">{t("ai.provider.localHint")}</p>}
      {preset !== "rules" && (
        <form onSubmit={(event) => void submit(event)}>
          {preset === "custom" && (
            <label className="field">
              <span>{t("ai.provider.protocol")}</span>
              <select value={form.kind} onChange={(event) => update({ kind: event.target.value as ProviderKind })}>
                <option value="open_ai_compatible">{t("ai.provider.openAi")}</option>
                <option value="anthropic">{t("ai.provider.anthropic")}</option>
              </select>
            </label>
          )}
          <label className="field">
            <span>{t("ai.provider.url")}</span>
            <input value={form.base_url} spellCheck={false} onChange={(event) => update({ base_url: event.target.value })} />
          </label>
          <label className="field">
            <span>{t("ai.provider.model")}</span>
            <input
              value={form.model}
              list="ai-models"
              spellCheck={false}
              onChange={(event) => update({ model: event.target.value })}
            />
            <datalist id="ai-models">
              {status?.models.map((model) => <option key={model} value={model} />)}
            </datalist>
          </label>
          <label className="field">
            <span>{t("ai.provider.maxTokens")}</span>
            <input
              value={limit}
              inputMode="numeric"
              placeholder={t("ai.provider.maxTokensDefault")}
              aria-invalid={!limitValid}
              onChange={(event) => {
                setSaved(false);
                setLimit(event.target.value);
              }}
            />
          </label>
          <div className="sim-actions">
            <button type="submit" className="primary" disabled={!limitValid}>
              {t("ai.provider.save")}
            </button>
            <button type="button" disabled={!settings.config} onClick={() => void probe()}>
              {t("ai.provider.test")}
            </button>
          </div>
          {saved && <p role="status" className="muted hint">{t("ai.provider.saved")}</p>}
        </form>
      )}
      {settings.config && settings.locality && (
        <p className={settings.locality === "local" ? "ai-badge ai-badge-local" : "ai-badge ai-badge-external"}>
          {t(`ai.provider.locality.${settings.locality}`)}
        </p>
      )}
      {settings.config && preset !== "rules" && (
        <div className="ai-key">
          <h3>{t("ai.key.title")}</h3>
          {!settings.key_store_available && <p className="sim-warning">{t("ai.key.unavailable")}</p>}
          <p className="muted hint">{settings.has_key ? t("ai.key.stored") : t("ai.key.none")}</p>
          <label className="field">
            <span>{t("ai.key.label")}</span>
            <input
              type="password"
              value={key}
              autoComplete="off"
              spellCheck={false}
              onChange={(event) => setKey(event.target.value)}
            />
          </label>
          <div className="sim-actions">
            <button
              type="button"
              disabled={key.trim() === ""}
              onClick={() =>
                void run(() => backend.ai.setKey(key)).then((done) => {
                  if (done) setKey("");
                })
              }
            >
              {t("ai.key.save")}
            </button>
            {settings.has_key && (
              <button type="button" onClick={() => void run(() => backend.ai.deleteKey())}>
                {t("ai.key.delete")}
              </button>
            )}
          </div>
        </div>
      )}
      {status && (
        <div className="ai-status" role="status">
          {status.reachable === true && <p>{t("ai.status.reachable", { count: status.models.length })}</p>}
          {status.reachable === false && status.error && <p className="sim-warning">{errorMessage(t, status.error)}</p>}
          <p className="muted hint">
            {t("ai.status.memory", {
              available: gigabytes(status.memory_available, i18n.language),
              total: gigabytes(status.memory_total, i18n.language),
            })}
          </p>
          {status.loaded.map((model) => (
            <p className="muted hint" key={model.name}>
              {t("ai.status.loaded", {
                name: model.name,
                size: gigabytes(model.bytes, i18n.language),
                gpu: gigabytes(model.gpu_bytes, i18n.language),
                interpolation: { escapeValue: false },
              })}
            </p>
          ))}
          {status.reachable === true && status.loaded.length === 0 && settings.locality === "local" && (
            <p className="muted hint">{t("ai.status.notReported")}</p>
          )}
        </div>
      )}
    </>
  );
}
