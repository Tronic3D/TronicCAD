import { useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import { backend } from "../api/backend";
import { errorMessage } from "../components/format";
import handbook from "./handbook.json";
import { DisclaimerText } from "./Disclaimer";
import { ThirdPartyPanel } from "./ThirdPartyPanel";

export interface SupportInfo {
  version: string;
  platform: string;
  settings_persistent: boolean;
  contact: string | null;
}

interface Section {
  id: string;
  title: string;
  text: string[];
  /** Caption of the picture `images/<language>/<id>.jpg`, if the section has one. */
  image?: string;
  /** A guide in numbered steps, each with its picture `images/<language>/<image>.jpg` if named. */
  steps?: { title: string; text: string; image?: string }[];
}

const SECTIONS = handbook as Record<string, Section[]>;

// Screenshots of the program, one set per language, made by scripts/handbook_images.mjs.
const IMAGES = import.meta.glob<string>("./images/*/*.jpg", { eager: true, query: "?url", import: "default" });

/** The picture of a section in the language, or in German if that one is missing. */
export function sectionImage(language: string, id: string): string | undefined {
  return IMAGES[`./images/${language}/${id}.jpg`] ?? IMAGES[`./images/de-DE/${id}.jpg`];
}

// Only **bold** exists in the handbook, and it is rendered as elements, never as HTML.
function Paragraph(props: { text: string }) {
  const parts = props.text.split("**");
  return <p>{parts.map((part, index) => (index % 2 === 1 ? <strong key={index}>{part}</strong> : part))}</p>;
}

/** Keyboard shortcuts, grouped by where they work. Labels come from the translations. */
const SHORTCUTS: [string, [string, string][]][] = [
  [
    "general",
    [
      ["Ctrl+N", "new"],
      ["Ctrl+O", "open"],
      ["Ctrl+S", "save"],
      ["Ctrl+Shift+S", "saveAs"],
      ["Ctrl+Z", "undo"],
      ["Ctrl+Y", "redo"],
      ["Esc", "cancel"],
    ],
  ],
  [
    "schematic",
    [
      ["S", "select"],
      ["W", "wire"],
      ["B", "bus"],
      ["L", "label"],
      ["Q", "noConnect"],
      ["J", "junction"],
      ["R", "rotate"],
      ["M", "mirror"],
      ["Ctrl+C / Ctrl+X / Ctrl+V", "clipboard"],
      ["Ctrl+A", "selectAll"],
      ["F", "fit"],
    ],
  ],
  [
    "pcb",
    [
      ["X", "route"],
      ["V", "via"],
      ["R", "rotate"],
      ["F", "flip"],
      ["Enter", "close"],
      ["Pos1 / Home", "fit"],
    ],
  ],
];

export type HelpSection = "handbook" | "shortcuts" | "support" | "third-party" | "disclaimer";

export function HelpPanel(props: { section?: HelpSection }) {
  const { t, i18n } = useTranslation();
  const sections = SECTIONS[i18n.language] ?? SECTIONS["en-US"] ?? [];
  const [active, setActive] = useState(
    props.section && props.section !== "handbook" ? props.section : (sections[0]?.id ?? ""),
  );
  const [info, setInfo] = useState<SupportInfo | null>(null);
  const [problem, setProblem] = useState<string | null>(null);
  const [copied, setCopied] = useState(false);
  const shown = sections.find((section) => section.id === active);

  useEffect(() => {
    backend.supportInfo().then(setInfo).catch((error) => setProblem(errorMessage(t, error)));
  }, [t]);

  const report = info
    ? [`TronicCAD ${info.version}`, `${t("help.platform")}: ${info.platform}`].join("\n")
    : "";

  return (
    <div className="sim">
      <nav className="sim-form" aria-label={t("help.contents")}>
        <h3>{t("help.title")}</h3>
        {sections.map((section) => (
          <button
            key={section.id}
            type="button"
            className={`help-link${section.id === active ? " help-link-active" : ""}`}
            aria-current={section.id === active ? "true" : undefined}
            onClick={() => setActive(section.id)}
          >
            {section.title}
          </button>
        ))}
        <button
          type="button"
          className={`help-link${active === "shortcuts" ? " help-link-active" : ""}`}
          aria-current={active === "shortcuts" ? "true" : undefined}
          onClick={() => setActive("shortcuts")}
        >
          {t("help.shortcuts.title")}
        </button>
        <button
          type="button"
          className={`help-link${active === "support" ? " help-link-active" : ""}`}
          aria-current={active === "support" ? "true" : undefined}
          onClick={() => setActive("support")}
        >
          {t("help.support")}
        </button>
        <button
          type="button"
          className={`help-link${active === "third-party" ? " help-link-active" : ""}`}
          aria-current={active === "third-party" ? "true" : undefined}
          onClick={() => setActive("third-party")}
        >
          {t("help.thirdParty")}
        </button>
        <button
          type="button"
          className={`help-link${active === "disclaimer" ? " help-link-active" : ""}`}
          aria-current={active === "disclaimer" ? "true" : undefined}
          onClick={() => setActive("disclaimer")}
        >
          {t("help.disclaimer")}
        </button>
      </nav>
      <div className="sim-results help-text">
        {shown && (
          <article>
            <h2>{shown.title}</h2>
            {shown.image && sectionImage(i18n.language, shown.id) && (
              <figure className="handbook-figure">
                <img src={sectionImage(i18n.language, shown.id)} alt={shown.image} />
                <figcaption>{shown.image}</figcaption>
              </figure>
            )}
            {shown.text.map((text) => (
              <Paragraph key={text} text={text} />
            ))}
            {shown.steps && (
              <ol className="handbook-steps">
                {shown.steps.map((step) => (
                  <li key={step.title}>
                    <h3>{step.title}</h3>
                    <Paragraph text={step.text} />
                    {step.image && sectionImage(i18n.language, step.image) && (
                      <figure className="handbook-figure">
                        <img src={sectionImage(i18n.language, step.image)} alt={step.title} loading="lazy" />
                      </figure>
                    )}
                  </li>
                ))}
              </ol>
            )}
          </article>
        )}
        {active === "third-party" && <ThirdPartyPanel />}
        {active === "disclaimer" && <DisclaimerText language={i18n.language} />}
        {active === "shortcuts" && (
          <article>
            <h2>{t("help.shortcuts.title")}</h2>
            {SHORTCUTS.map(([group, keys]) => (
              <section key={group}>
                <h3>{t(`help.shortcuts.group.${group}`)}</h3>
                <table className="shortcut-table">
                  <tbody>
                    {keys.map(([key, action]) => (
                      <tr key={`${group}-${action}`}>
                        <td>
                          <kbd>{key}</kbd>
                        </td>
                        <td>{t(`help.shortcuts.action.${action}`)}</td>
                      </tr>
                    ))}
                  </tbody>
                </table>
              </section>
            ))}
          </article>
        )}
        {active === "support" && (
          <article>
            <h2>{t("help.support")}</h2>
            {problem && (
              <p className="sim-warning" role="alert">
                {problem}
              </p>
            )}
            {info?.contact ? (
              <p data-testid="support-contact">{t("help.contact", { contact: info.contact })}</p>
            ) : (
              <p className="sim-warning" data-testid="support-contact">
                {t("help.noContact")}
              </p>
            )}
            <p>{t("help.reportHint")}</p>
            <pre data-testid="support-report">{report}</pre>
            <p className="muted hint">{t("help.reportPrivacy")}</p>
            <p className="muted hint">{t("help.notices")}</p>
            <div className="sim-actions">
              <button
                type="button"
                disabled={!info}
                onClick={() => {
                  void navigator.clipboard
                    .writeText(report)
                    .then(() => setCopied(true))
                    .catch((error) => setProblem(String(error)));
                }}
              >
                {copied ? t("help.copied") : t("help.copy")}
              </button>
            </div>
          </article>
        )}
      </div>
    </div>
  );
}
