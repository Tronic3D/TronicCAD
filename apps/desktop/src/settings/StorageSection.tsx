import { useCallback, useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import { backend } from "../api/backend";
import { AddTarget, describe, STORAGE_KINDS } from "../cloud/CloudPanel";
import { Target } from "../cloud/types";
import { errorMessage } from "../components/format";

/**
 * Storage targets (folder, WebDAV, S3) or, with `team`, accounts at a TronicCAD
 * cloud service. They are kept on this computer and offered in every project.
 */
export function StorageSection(props: { team: boolean; onFailure: (message: string | null) => void }) {
  const { t } = useTranslation();
  const { team, onFailure } = props;
  const [targets, setTargets] = useState<Target[]>([]);
  const [device, setDevice] = useState("");

  const load = useCallback(() => {
    backend.cloud
      .overview()
      .then((overview) => {
        setTargets(overview.targets);
        setDevice(overview.device);
      })
      .catch((error) => onFailure(errorMessage(t, error)));
  }, [onFailure, t]);

  useEffect(load, [load]);

  const shown = targets.filter((target) => (target.kind === "cloud") === team);

  const remove = async (target: Target) => {
    onFailure(null);
    try {
      setTargets(await backend.cloud.removeTarget(target.id));
    } catch (error) {
      onFailure(errorMessage(t, error));
    }
  };

  return (
    <>
      <p className="muted hint">{t(team ? "settings.team.hint" : "settings.cloud.hint")}</p>
      <h3>{t(team ? "settings.team.accounts" : "cloud.targets")}</h3>
      {shown.length === 0 && <p className="muted hint">{t(team ? "settings.team.none" : "cloud.noTargets")}</p>}
      <ul className="ai-findings" data-testid={team ? "team-accounts" : "storage-targets"}>
        {shown.map((target) => (
          <li className="ai-finding" key={target.id}>
            <strong>{target.name}</strong>
            <div className="muted hint">{t(`cloud.kinds.${target.kind}`)}</div>
            <div className="muted hint cloud-address">{describe(target)}</div>
            <div className="sim-actions">
              <button type="button" onClick={() => void remove(target)}>
                {t("cloud.remove")}
              </button>
            </div>
          </li>
        ))}
      </ul>
      <AddTarget kinds={team ? ["cloud"] : STORAGE_KINDS} onAdded={setTargets} onFailure={onFailure} />
      {!team && (
        <label className="field">
          <span>{t("cloud.device")}</span>
          <input
            value={device}
            onChange={(event) => setDevice(event.target.value)}
            onBlur={() => void backend.cloud.setDevice(device).catch((error) => onFailure(errorMessage(t, error)))}
          />
        </label>
      )}
    </>
  );
}
