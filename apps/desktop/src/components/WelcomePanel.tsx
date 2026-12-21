import { useTranslation } from "react-i18next";
import { RecentEntry } from "../api/backend";
import { ProjectStart } from "./dialogs";
import { formatDate } from "./format";
import { icons } from "./icons";

/** Examples and board templates on the start page. */
const STARTS: { id: string; start: ProjectStart }[] = [
  // Finished projects: they come with their board, so they ask for no size.
  { id: "ne555_wechselblinker", start: { template: "ne555_wechselblinker" } },
  { id: "atmega328_isp", start: { template: "atmega328_isp" } },
  { id: "uno_kompatibel", start: { template: "uno_kompatibel" } },
  { id: "arduino_uno_shield", start: { template: "arduino_uno_shield" } },
  { id: "rpi_hat", start: { template: "rpi_hat" } },
  { id: "pico_carrier", start: { template: "pico_carrier" } },
  { id: "eurocard", start: { template: "eurocard" } },
];

/** The picture above an example or template card. */
const PICTURES: Record<string, keyof typeof icons> = {
  ne555_wechselblinker: "schematic",
  atmega328_isp: "schematic",
  uno_kompatibel: "schematic",
  arduino_uno_shield: "pcb",
  rpi_hat: "pcb",
  pico_carrier: "pcb",
  eurocard: "pcb",
};

export function WelcomePanel(props: {
  recent: RecentEntry[];
  onNew: () => void;
  /** A new project from an example or a board template. */
  onStart: (start: ProjectStart) => void;
  onOpen: () => void;
  onOpenRecent: (path: string) => void;
  onRemoveRecent: (path: string) => void;
  /** Imports of other formats; the cards are left out when absent. */
  onImportKicad?: () => void;
  onImportEasyeda?: () => void;
}) {
  const { t, i18n } = useTranslation();
  const card = (icon: keyof typeof icons, title: string, hint: string, onClick: () => void, primary = false) => (
    <button type="button" className={`start-card${primary ? " start-card-primary" : ""}`} onClick={onClick}>
      <span className={`start-card-icon start-card-icon-${icon}`}>{icons[icon]}</span>
      <span className="start-card-text">
        <strong>{title}</strong>
        <span>{hint}</span>
      </span>
    </button>
  );
  return (
    <div className="welcome">
      <h1>{t("welcome.title")}</h1>
      <p className="muted">{t("welcome.subtitle")}</p>
      <section aria-labelledby="new-heading">
        <h2 id="new-heading">{t("welcome.new")}</h2>
        <div className="start-actions">
          {card("newFile", t("welcome.newProject"), t("welcome.newProjectHint"), props.onNew, true)}
          {card("open", t("welcome.openProject"), t("welcome.openProjectHint"), props.onOpen)}
          {props.onImportKicad && card("schematic", t("welcome.importKicad"), t("welcome.importKicadHint"), props.onImportKicad)}
          {props.onImportEasyeda && card("pcb", t("welcome.importEasyeda"), t("welcome.importEasyedaHint"), props.onImportEasyeda)}
        </div>
      </section>
      <section aria-labelledby="recent-heading">
        <h2 id="recent-heading">{t("welcome.recent")}</h2>
        {props.recent.length === 0 ? (
          <p className="muted">{t("welcome.noRecent")}</p>
        ) : (
          <ul className="recent-list">
            {props.recent.map((entry) => (
              <li key={entry.path}>
                <button type="button" className="recent-open" onClick={() => props.onOpenRecent(entry.path)}>
                  <span className="recent-icon">{icons.project}</span>
                  <strong>{entry.name}</strong>
                  <span className="recent-path">{entry.path}</span>
                  <span className="muted recent-date">
                    {t(entry.found ? "welcome.foundAt" : "welcome.openedAt", {
                      date: formatDate(entry.openedAt, i18n.language),
                    })}
                  </span>
                </button>
                {/* The same room in every row, so the columns line up. */}
                <span className="recent-remove">
                  {!entry.found && (
                    <button
                      type="button"
                      className="icon-button"
                      aria-label={t("welcome.removeRecent", { name: entry.name })}
                      title={t("welcome.removeRecent", { name: entry.name })}
                      onClick={() => props.onRemoveRecent(entry.path)}
                    >
                      {icons.close}
                    </button>
                  )}
                </span>
              </li>
            ))}
          </ul>
        )}
      </section>
      <section aria-labelledby="start-heading">
        <h2 id="start-heading">{t("welcome.startFrom")}</h2>
        <div className="start-templates">
          {STARTS.map(({ id, start }) => (
            <button
              key={id}
              type="button"
              className="start-card start-template"
              onClick={() =>
                props.onStart({
                  ...start,
                  name: t(`welcome.examples.${id}.name`),
                  description: t(`welcome.examples.${id}.description`),
                })
              }
            >
              <span className="start-picture" aria-hidden="true">
                {icons[PICTURES[id] ?? "pcb"]}
              </span>
              <span className="start-card-text">
                <strong>{t(`welcome.examples.${id}.title`)}</strong>
                <span>{t(`welcome.examples.${id}.hint`)}</span>
              </span>
            </button>
          ))}
        </div>
      </section>
    </div>
  );
}
