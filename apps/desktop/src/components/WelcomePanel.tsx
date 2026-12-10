import { useTranslation } from "react-i18next";
import { RecentEntry } from "../api/backend";
import { ProjectStart } from "./dialogs";
import { formatDate } from "./format";
import { icons } from "./icons";

/** Examples and board templates on the start page. */
const STARTS: { id: string; start: ProjectStart }[] = [
  {
    id: "ne555_blinker",
    start: { example: "ne555_blinker", preset: "rect", width: 50, height: 40 },
  },
  { id: "arduino_uno_shield", start: { template: "arduino_uno_shield" } },
  { id: "rpi_hat", start: { template: "rpi_hat" } },
  { id: "pico_carrier", start: { template: "pico_carrier" } },
  { id: "eurocard", start: { template: "eurocard" } },
];

export function WelcomePanel(props: {
  recent: RecentEntry[];
  onNew: () => void;
  /** A new project from an example or a board template. */
  onStart: (start: ProjectStart) => void;
  onOpen: () => void;
  onOpenRecent: (path: string) => void;
  onRemoveRecent: (path: string) => void;
}) {
  const { t, i18n } = useTranslation();
  return (
    <div className="welcome">
      <h1>{t("welcome.title")}</h1>
      <p className="muted">{t("welcome.subtitle")}</p>
      <div className="start-actions">
        <button type="button" className="start-card" onClick={props.onNew}>
          {icons.newFile}
          <strong>{t("welcome.newProject")}</strong>
          <span>{t("welcome.newProjectHint")}</span>
        </button>
        <button type="button" className="start-card" onClick={props.onOpen}>
          {icons.open}
          <strong>{t("welcome.openProject")}</strong>
          <span>{t("welcome.openProjectHint")}</span>
        </button>
      </div>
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
              <strong>{t(`welcome.examples.${id}.title`)}</strong>
              <span>{t(`welcome.examples.${id}.hint`)}</span>
            </button>
          ))}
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
                <button
                  type="button"
                  className="recent-open"
                  onClick={() => props.onOpenRecent(entry.path)}
                >
                  <strong>{entry.name}</strong>
                  <span className="recent-path">{entry.path}</span>
                  <span className="muted">
                    {t(entry.found ? "welcome.foundAt" : "welcome.openedAt", {
                      date: formatDate(entry.openedAt, i18n.language),
                    })}
                  </span>
                </button>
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
              </li>
            ))}
          </ul>
        )}
      </section>
    </div>
  );
}
