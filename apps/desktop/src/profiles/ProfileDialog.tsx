import { FormEvent, useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import { backend } from "../api/backend";
import { Modal } from "../components/dialogs";
import { MM } from "../pcb/geometry";
import type { PcbView } from "../pcb/types";
import type { ProfileChange, ProfileEntry, ProfileList, ProfilePlan } from "./types";

type Selected = { id: string; builtin: boolean };

const same = (a: Selected | null, entry: ProfileEntry) =>
  a !== null && a.id === entry.profile.id && a.builtin === entry.builtin;

/** Today as `YYYY-MM-DD`, in local time. */
export function today(now = new Date()): string {
  const pad = (n: number) => String(n).padStart(2, "0");
  return `${now.getFullYear()}-${pad(now.getMonth() + 1)}-${pad(now.getDate())}`;
}

/** Shows a `YYYY-MM-DD` day in the user's language. */
function day(text: string, language: string): string {
  const [y, m, d] = text.split("-").map(Number);
  if (!y || !m || !d) return text;
  return new Intl.DateTimeFormat(language, { dateStyle: "medium" }).format(new Date(y, m - 1, d));
}

/** Choose a manufacturer profile, see what it changes, and apply it. */
export function ProfileDialog(props: {
  onView: (view: PcbView) => void;
  onError: (error: unknown) => void;
  onClose: () => void;
}) {
  const { t, i18n } = useTranslation();
  const { onError } = props;
  const [list, setList] = useState<ProfileList | null>(null);
  const [selected, setSelected] = useState<Selected | null>(null);
  const [plan, setPlan] = useState<ProfilePlan | null>(null);
  const [saving, setSaving] = useState(false);
  const [confirmDelete, setConfirmDelete] = useState(false);

  useEffect(() => {
    backend.profiles
      .list()
      .then((found) => {
        setList(found);
        const current = found.status?.applied;
        if (current) setSelected({ id: current.id, builtin: current.builtin });
      })
      .catch(onError);
  }, [onError]);

  useEffect(() => {
    setPlan(null);
    setConfirmDelete(false);
    if (!selected) return;
    let active = true;
    backend.pcb
      .profilePreview(selected.id, selected.builtin)
      .then((found) => active && setPlan(found))
      .catch(onError);
    return () => {
      active = false;
    };
  }, [selected, onError]);

  const number = (digits: number) => new Intl.NumberFormat(i18n.language, { maximumFractionDigits: digits, useGrouping: false });
  const show = (change: ProfileChange, value: number | null) => {
    if (value === null) return t("profiles.sameAsGeneral");
    if (change.key === "layers") return number(0).format(value);
    return `${number(3).format(value / MM)} mm`;
  };
  const label = (key: ProfileChange["key"]) => (key === "layers" ? t("pcb.rules.layerCount") : t(`pcb.rules.${key}`));
  const entry = list?.profiles.find((item) => same(selected, item)) ?? null;
  const quote = (key: ProfileChange["key"]) => {
    const profile = entry?.profile;
    if (!profile) return "";
    if (key === "thickness") return profile.thickness?.quote ?? "";
    if (key === "layers") return "";
    return profile.rules[key]?.quote ?? "";
  };
  const changed = plan?.changes.filter((change) => change.origin !== "not_stated") ?? [];
  const notStated = plan?.changes.filter((change) => change.origin === "not_stated") ?? [];

  const apply = () => {
    if (!selected) return;
    backend.pcb
      .profileApply(selected.id, selected.builtin)
      .then((result) => {
        props.onView(result.view);
        props.onClose();
      })
      .catch(onError);
  };
  const exportProfile = async () => {
    if (!entry) return;
    const path = await backend.pickSaveFile(t("profiles.fileFilter"), "json", `${entry.profile.id}.json`);
    if (path) backend.profiles.export(entry.profile.id, entry.builtin, path).catch(onError);
  };
  const importProfile = async () => {
    const path = await backend.pickOpenFile(t("profiles.fileFilter"), "json");
    if (path) backend.profiles.import(path).then(setList).catch(onError);
  };
  const remove = () => {
    if (!entry || entry.builtin) return;
    backend.profiles
      .remove(entry.profile.id)
      .then((found) => {
        setList(found);
        setSelected(null);
      })
      .catch(onError);
  };

  const group = (builtin: boolean) => {
    const items = list?.profiles.filter((item) => item.builtin === builtin) ?? [];
    return (
      <section className="profile-group">
        <h3>{t(builtin ? "profiles.builtin" : "profiles.own")}</h3>
        {items.length === 0 ? (
          <p className="muted">{t("profiles.noOwn")}</p>
        ) : (
          <ul className="profile-list">
            {items.map((item) => (
              <li key={`${item.builtin}-${item.profile.id}`}>
                <button
                  type="button"
                  className={same(selected, item) ? "profile-item profile-item-active" : "profile-item"}
                  aria-pressed={same(selected, item)}
                  onClick={() => setSelected({ id: item.profile.id, builtin: item.builtin })}
                >
                  <strong>{item.profile.name}</strong>
                  <small>{item.profile.manufacturer}</small>
                </button>
              </li>
            ))}
          </ul>
        )}
      </section>
    );
  };

  return (
    <Modal title={t("profiles.title")} onEscape={props.onClose}>
      {saving ? (
        <SaveOwn
          onCancel={() => setSaving(false)}
          onSave={(details) =>
            backend.profiles
              .saveOwn(details)
              .then((found) => {
                setList(found);
                setSaving(false);
              })
              .catch(onError)
          }
        />
      ) : (
        <>
          <div className="profile-layout">
            <div className="profile-choices">
              {group(true)}
              {group(false)}
              {list && list.broken.length > 0 && (
                <ul className="review-note profile-broken">
                  {list.broken.map((broken) => (
                    <li key={broken.file}>
                      {t("profiles.broken", { file: broken.file })} {t(`errors.${broken.error.code}`, broken.error.params)}
                    </li>
                  ))}
                </ul>
              )}
            </div>
            <div className="profile-detail" aria-live="polite">
              {!entry ? (
                <p className="muted">{t("profiles.choose")}</p>
              ) : (
                <>
                  <h3>{entry.profile.name}</h3>
                  <dl className="properties">
                    <dt>{t("profiles.manufacturer")}</dt>
                    <dd>{entry.profile.manufacturer}</dd>
                    <dt>{t("profiles.source")}</dt>
                    <dd className="profile-source">{entry.profile.source}</dd>
                    <dt>{t("profiles.retrieved")}</dt>
                    <dd>{day(entry.profile.retrieved, i18n.language)}</dd>
                  </dl>
                  {!entry.profile.reviewed && <p className="review-note">{t("profiles.notReviewed")}</p>}
                  <p className="review-note">{t("profiles.authoritative")}</p>
                  {plan &&
                    (changed.length === 0 ? (
                      <p role="status">{t("profiles.noChange")}</p>
                    ) : (
                      <table className="profile-changes">
                        <thead>
                          <tr>
                            <th>{t("profiles.rule")}</th>
                            <th>{t("profiles.old")}</th>
                            <th>{t("profiles.new")}</th>
                            <th>{t("profiles.basis")}</th>
                          </tr>
                        </thead>
                        <tbody>
                          {changed.map((change) => (
                            <tr key={change.key} data-key={change.key}>
                              <td>{label(change.key)}</td>
                              <td>{show(change, change.old)}</td>
                              <td>{show(change, change.new)}</td>
                              <td>{change.origin === "adjusted" ? t("profiles.adjusted") : quote(change.key)}</td>
                            </tr>
                          ))}
                        </tbody>
                      </table>
                    ))}
                  {notStated.length > 0 && (
                    <p className="muted">
                      {t("profiles.notStated", { rules: notStated.map((change) => label(change.key)).join(", ") })}
                    </p>
                  )}
                </>
              )}
            </div>
          </div>
          <div className="modal-actions">
            <button type="button" onClick={() => void importProfile()}>
              {t("profiles.import")}
            </button>
            <button type="button" onClick={() => setSaving(true)}>
              {t("profiles.saveOwn")}
            </button>
            {entry && (
              <button type="button" onClick={() => void exportProfile()}>
                {t("profiles.export")}
              </button>
            )}
            {entry && !entry.builtin && (
              <button type="button" className="danger" onClick={() => (confirmDelete ? remove() : setConfirmDelete(true))}>
                {confirmDelete ? t("profiles.confirmDelete") : t("profiles.delete")}
              </button>
            )}
            <button type="button" onClick={props.onClose}>
              {t("common.cancel")}
            </button>
            <button type="button" className="primary" disabled={!plan} onClick={apply}>
              {t("profiles.apply")}
            </button>
          </div>
        </>
      )}
    </Modal>
  );
}

/** The open board's rules, layers and thickness as an own profile. */
function SaveOwn(props: {
  onCancel: () => void;
  onSave: (details: { name: string; manufacturer: string; source: string; retrieved: string }) => void;
}) {
  const { t } = useTranslation();
  const [fields, setFields] = useState({ name: "", manufacturer: "", source: "" });
  const valid = Object.values(fields).every((value) => value.trim() !== "");
  const submit = (event: FormEvent) => {
    event.preventDefault();
    if (valid) props.onSave({ ...fields, retrieved: today() });
  };
  const field = (key: keyof typeof fields) => (
    <label className="field">
      <span>{t(`profiles.fields.${key}`)}</span>
      <input
        value={fields[key]}
        aria-invalid={fields[key].trim() === ""}
        onChange={(event) => setFields({ ...fields, [key]: event.target.value })}
      />
    </label>
  );
  return (
    <form onSubmit={submit}>
      <p>{t("profiles.saveOwnHint")}</p>
      {field("name")}
      {field("manufacturer")}
      {field("source")}
      <div className="modal-actions">
        <button type="button" onClick={props.onCancel}>
          {t("common.cancel")}
        </button>
        <button type="submit" className="primary" disabled={!valid}>
          {t("profiles.save")}
        </button>
      </div>
    </form>
  );
}
