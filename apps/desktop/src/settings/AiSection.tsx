import { useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import { backend } from "../api/backend";
import { ProviderForm } from "../ai/ProviderForm";
import { AiSettings } from "../ai/types";
import { errorMessage } from "../components/format";

/** The AI provider, set once here and used by the assistant, the datasheet and translations. */
export function AiSection(props: { onFailure: (message: string | null) => void }) {
  const { t } = useTranslation();
  const { onFailure } = props;
  const [settings, setSettings] = useState<AiSettings | null>(null);

  useEffect(() => {
    backend.ai
      .settings()
      .then(setSettings)
      .catch((error) => onFailure(errorMessage(t, error)));
  }, [onFailure, t]);

  return (
    <>
      <p className="muted hint">{t("settings.ai.hint")}</p>
      {settings && <ProviderForm settings={settings} onChanged={setSettings} onFailure={onFailure} />}
    </>
  );
}
