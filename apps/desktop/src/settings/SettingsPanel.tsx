import { useEffect, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import { backend, SaveOnSwitch, SettingKey, Settings, Theme, ToolLabels, TranslateMessages } from "../api/backend";
import { errorMessage } from "../components/format";
import { LANGUAGES } from "../i18n";
import { UpdatePanel } from "../update/UpdatePanel";
import { AiSection } from "./AiSection";
import { EditorSection } from "./EditorSection";
import { SnippetFolderField } from "../schematic/Snippets";
import { ProfileSection } from "./ProfileSection";
import { ShareSection } from "./ShareSection";
import { SourcesSection } from "./SourcesSection";
import { StorageSection } from "./StorageSection";

export type SettingsSection = "general" | "profile" | "schematic" | "pcb" | "projects" | "libraries" | "ai" | "cloud" | "team" | "share" | "updates";

// "updates" is no page of its own: the update settings close the general page.
const SECTIONS: SettingsSection[] = ["general", "profile", "schematic", "pcb", "projects", "libraries", "ai", "cloud", "team", "share"];
const THEMES: Theme[] = ["system", "dark", "light"];
const TOOL_LABELS: ToolLabels[] = ["icons", "text"];
const SAVE_ON_SWITCH: SaveOnSwitch[] = ["auto", "ask", "off"];
const TRANSLATE: TranslateMessages[] = ["ask", "yes", "no"];

export function SettingsPanel(props: {
  settings: Settings;
  section: SettingsSection;
  language: string;
  onLanguage: (language: string) => void;
  onChanged: () => void;
  onUpdateChanged: () => void;
}) {
  const { t } = useTranslation();
  const { settings } = props;
  const [section, setSection] = useState<SettingsSection>(props.section === "updates" ? "general" : props.section);
  const updates = useRef<HTMLDivElement>(null);
  // Opened for the updates: show the general page scrolled to them.
  useEffect(() => {
    if (props.section === "updates") updates.current?.scrollIntoView?.({ block: "start" });
  }, [props.section]);
  const [problem, setProblem] = useState<string | null>(null);

  const change = async (key: SettingKey, value: string) => {
    setProblem(null);
    try {
      await backend.setSetting(key, value);
      props.onChanged();
    } catch (error) {
      setProblem(errorMessage(t, error));
    }
  };

  const chooseDirectory = async () => {
    try {
      const chosen = await backend.pickDirectory();
      if (chosen) await change("projects_directory", chosen);
    } catch (error) {
      setProblem(errorMessage(t, error));
    }
  };

  return (
    <div className="sim">
      <nav className="sim-form" aria-label={t("settings.title")}>
        <h3>{t("settings.title")}</h3>
        {SECTIONS.map((id) => (
          <button
            key={id}
            type="button"
            className={`help-link${section === id ? " help-link-active" : ""}`}
            aria-current={section === id ? "true" : undefined}
            onClick={() => setSection(id)}
          >
            {t(`settings.section.${id}`)}
          </button>
        ))}
      </nav>
        <div className="sim-results settings-section">
          <h2>{t(`settings.section.${section}`)}</h2>
          {problem && (
            <p className="sim-warning" role="alert">
              {problem}
            </p>
          )}
          {section === "general" && (
            <>
              <label className="field">
                <span>{t("settings.language")}</span>
                <select value={props.language} onChange={(event) => props.onLanguage(event.target.value)}>
                  {LANGUAGES.map(({ code, label }) => (
                    <option key={code} value={code}>
                      {label}
                    </option>
                  ))}
                </select>
              </label>
              <fieldset>
                <legend>{t("settings.theme.label")}</legend>
                {THEMES.map((theme) => (
                  <label key={theme} className="check-row">
                    <input
                      type="radio"
                      name="theme"
                      checked={settings.theme === theme}
                      onChange={() => void change("theme", theme)}
                    />
                    <span>{t(`settings.theme.${theme}`)}</span>
                  </label>
                ))}
                <p className="muted hint">{t("settings.theme.hint")}</p>
              </fieldset>
              <fieldset>
                <legend>{t("settings.toolLabels.label")}</legend>
                {TOOL_LABELS.map((value) => (
                  <label key={value} className="check-row">
                    <input
                      type="radio"
                      name="tool-labels"
                      checked={settings.toolLabels === value}
                      onChange={() => void change("tool_labels", value)}
                    />
                    <span>{t(`settings.toolLabels.${value}`)}</span>
                  </label>
                ))}
                <p className="muted hint">{t("settings.toolLabels.hint")}</p>
              </fieldset>
              <label className="field">
                <span>{t("settings.translate.label")}</span>
                <select
                  value={settings.translateMessages}
                  onChange={(event) => void change("translate_messages", event.target.value)}
                >
                  {TRANSLATE.map((value) => (
                    <option key={value} value={value}>
                      {t(`settings.translate.${value}`)}
                    </option>
                  ))}
                </select>
              </label>
              <p className="muted hint">{t("settings.translate.hint")}</p>
              <div ref={updates} className="settings-updates" id="settings-updates">
                <UpdatePanel onChanged={props.onUpdateChanged} embedded />
              </div>
            </>
          )}
          {section === "libraries" && <SourcesSection />}
          {section === "profile" && <ProfileSection onFailure={setProblem} />}
          {(section === "schematic" || section === "pcb") && (
            <EditorSection key={section} editor={section} view={settings[section]} onChanged={props.onChanged} onFailure={setProblem} />
          )}
          {section === "schematic" && <SnippetFolderField onError={(error) => setProblem(errorMessage(t, error))} />}
          {section === "ai" && <AiSection onFailure={setProblem} />}
          {section === "cloud" && <StorageSection key="cloud" team={false} onFailure={setProblem} />}
          {section === "team" && <StorageSection key="team" team onFailure={setProblem} />}
          {section === "share" && <ShareSection onFailure={setProblem} />}
          {section === "projects" && (
            <>
              <div className="field">
                <span>{t("settings.projectsDirectory")}</span>
                <div className="location-row">
                  <span className={settings.projectsDirectory ? "selectable" : "muted"} data-testid="projects-directory">
                    {settings.projectsDirectory ?? t("newProject.noLocation")}
                  </span>
                  <button type="button" onClick={() => void chooseDirectory()}>
                    {t("newProject.chooseLocation")}
                  </button>
                  {settings.projectsDirectory !== settings.defaultProjectsDirectory && (
                    <button type="button" onClick={() => void change("projects_directory", "")}>
                      {t("settings.reset")}
                    </button>
                  )}
                </div>
              </div>
              <label className="check-row">
                <input
                  type="checkbox"
                  checked={settings.ownFolder}
                  onChange={(event) => void change("project_own_folder", String(event.target.checked))}
                />
                <span>{t("newProject.ownFolder")}</span>
              </label>
              <fieldset>
                <legend>{t("settings.saveOnSwitch.label")}</legend>
                {SAVE_ON_SWITCH.map((mode) => (
                  <label key={mode} className="check-row">
                    <input
                      type="radio"
                      name="save-on-switch"
                      checked={settings.saveOnSwitch === mode}
                      onChange={() => void change("save_on_switch", mode)}
                    />
                    <span>{t(`settings.saveOnSwitch.${mode}`)}</span>
                  </label>
                ))}
              </fieldset>
              <p className="muted hint">{t("settings.autosaveHint")}</p>
            </>
          )}
        </div>
    </div>
  );
}
