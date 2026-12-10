import { FormEvent, useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import { backend, UserProfile } from "../api/backend";
import { errorMessage } from "../components/format";

const FIELDS: (keyof UserProfile)[] = ["company", "department", "firstName", "lastName", "street", "postalCode", "city", "country", "email", "phone"];
/** Longest value the backend takes, in characters. */
const MAX = 200;

/** The user's own details for the title block of drawing sheets. All optional, kept only on this computer. */
export function ProfileSection(props: { onFailure: (message: string | null) => void }) {
  const { t } = useTranslation();
  const { onFailure } = props;
  const [profile, setProfile] = useState<UserProfile | null>(null);
  const [saved, setSaved] = useState(false);

  useEffect(() => {
    backend.profile
      .get()
      .then(setProfile)
      .catch((error) => onFailure(errorMessage(t, error)));
  }, [onFailure, t]);

  if (!profile) return null;

  const submit = async (event: FormEvent) => {
    event.preventDefault();
    onFailure(null);
    try {
      setProfile(await backend.profile.set(profile));
      setSaved(true);
    } catch (error) {
      onFailure(errorMessage(t, error));
    }
  };

  return (
    <form onSubmit={(event) => void submit(event)}>
      <p className="muted hint">{t("settings.profile.hint")}</p>
      {FIELDS.map((field) => (
        <label className="field" key={field}>
          <span>{t(`settings.profile.${field}`)}</span>
          <input
            value={profile[field]}
            maxLength={MAX}
            autoComplete="off"
            onChange={(event) => {
              setSaved(false);
              setProfile({ ...profile, [field]: event.target.value });
            }}
          />
        </label>
      ))}
      <div className="sim-actions">
        <button type="submit" className="primary">
          {t("settings.profile.save")}
        </button>
      </div>
      {saved && (
        <p role="status" className="muted hint">
          {t("settings.profile.saved")}
        </p>
      )}
    </form>
  );
}
