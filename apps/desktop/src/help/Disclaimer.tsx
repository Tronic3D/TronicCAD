// The limitation of liability: shown on first start until confirmed, and in the help.
import { useState } from "react";
import { useTranslation } from "react-i18next";
import { Modal } from "../components/dialogs";
import disclaimer from "./disclaimer.json";

type Texts = (typeof disclaimer.texts)["de-DE"];

/** The version the user must have confirmed, as stored in the settings. */
export const DISCLAIMER_VERSION = String(disclaimer.version);

/** The text in the language of the interface; German where there is none. */
export function disclaimerTexts(language: string): Texts {
  const texts = disclaimer.texts as Record<string, Texts>;
  return texts[language] ?? disclaimer.texts["de-DE"];
}

function versionLine(texts: Texts, language: string): string {
  const date = new Intl.DateTimeFormat(language, { dateStyle: "long" }).format(new Date(`${disclaimer.date}T12:00:00Z`));
  return texts.version.replace("{{version}}", DISCLAIMER_VERSION).replace("{{date}}", date);
}

export function DisclaimerText(props: { language: string }) {
  const texts = disclaimerTexts(props.language);
  return (
    <article data-testid="disclaimer-text">
      <h2>{texts.title}</h2>
      <p>{texts.intro}</p>
      {texts.sections.map((section) => (
        <section key={section.heading}>
          <h3>{section.heading}</h3>
          <p>{section.text}</p>
        </section>
      ))}
      <p className="muted">{versionLine(texts, props.language)}</p>
    </article>
  );
}

/** Asked on first start and after the text changed; nothing else can be used before. */
export function DisclaimerDialog(props: { onAccept: () => void; onDecline: () => void }) {
  const { i18n } = useTranslation();
  const texts = disclaimerTexts(i18n.language);
  const [read, setRead] = useState(false);
  return (
    <Modal title={texts.title} onEscape={() => undefined}>
      <div className="disclaimer-scroll" data-testid="disclaimer" tabIndex={0}>
        <p>{texts.intro}</p>
        {texts.sections.map((section) => (
          <section key={section.heading}>
            <h3>{section.heading}</h3>
            <p>{section.text}</p>
          </section>
        ))}
        <p className="muted">{versionLine(texts, i18n.language)}</p>
      </div>
      <label className="check-row">
        <input type="checkbox" checked={read} onChange={(event) => setRead(event.target.checked)} />
        <span>{texts.accept}</span>
      </label>
      <div className="modal-actions">
        <button type="button" onClick={props.onDecline}>
          {texts.decline}
        </button>
        <button type="button" className="primary" disabled={!read} onClick={props.onAccept}>
          {texts.agree}
        </button>
      </div>
    </Modal>
  );
}
