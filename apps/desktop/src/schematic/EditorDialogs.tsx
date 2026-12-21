import { FormEvent, useState } from "react";
import { useTranslation } from "react-i18next";
import { Modal } from "../components/dialogs";
import { LabelKind } from "./types";

export function TextPromptDialog(props: {
  title: string;
  label: string;
  initial: string;
  onCancel: () => void;
  onConfirm: (value: string) => void;
}) {
  const { t } = useTranslation();
  const [value, setValue] = useState(props.initial);
  const submit = (event: FormEvent) => {
    event.preventDefault();
    if (value.trim()) props.onConfirm(value);
  };
  return (
    <Modal title={props.title} onEscape={props.onCancel}>
      <form onSubmit={submit}>
        <label className="field">
          <span>{props.label}</span>
          <input autoFocus value={value} onChange={(event) => setValue(event.target.value)} />
        </label>
        <div className="modal-actions">
          <button type="button" onClick={props.onCancel}>
            {t("common.cancel")}
          </button>
          <button type="submit" className="primary" disabled={!value.trim()}>
            {t("common.ok")}
          </button>
        </div>
      </form>
    </Modal>
  );
}

export function LabelDialog(props: {
  onCancel: () => void;
  onConfirm: (name: string, kind: LabelKind) => void;
}) {
  const { t } = useTranslation();
  const [name, setName] = useState("");
  const [kind, setKind] = useState<LabelKind>("local");
  const submit = (event: FormEvent) => {
    event.preventDefault();
    if (name.trim()) props.onConfirm(name, kind);
  };
  return (
    <Modal title={t("schematic.newLabel")} onEscape={props.onCancel}>
      <form onSubmit={submit}>
        <label className="field">
          <span>{t("schematic.labelName")}</span>
          <input autoFocus value={name} onChange={(event) => setName(event.target.value)} />
        </label>
        <label className="field">
          <span>{t("schematic.labelKind")}</span>
          <select value={kind} onChange={(event) => setKind(event.target.value as LabelKind)}>
            <option value="local">{t("schematic.labelKinds.local")}</option>
            <option value="global">{t("schematic.labelKinds.global")}</option>
            <option value="hierarchical">{t("schematic.labelKinds.hierarchical")}</option>
          </select>
        </label>
        <p className="muted hint">{t("schematic.labelHint")}</p>
        <div className="modal-actions">
          <button type="button" onClick={props.onCancel}>
            {t("common.cancel")}
          </button>
          <button type="submit" className="primary" disabled={!name.trim()}>
            {t("common.ok")}
          </button>
        </div>
      </form>
    </Modal>
  );
}
