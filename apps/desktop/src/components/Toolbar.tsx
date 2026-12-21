import { ReactNode } from "react";
import { useTranslation } from "react-i18next";
import { LANGUAGES } from "../i18n";
import { icons } from "./icons";

function ToolButton(props: {
  icon: ReactNode;
  label: string;
  shortcut?: string;
  disabled?: boolean;
  /** Added to the tooltip. */
  hint?: string;
  className?: string;
  onClick: () => void;
}) {
  const name = props.shortcut ? `${props.label} (${props.shortcut})` : props.label;
  return (
    <button
      type="button"
      className={props.className ? `tool-button ${props.className}` : "tool-button"}
      disabled={props.disabled}
      onClick={props.onClick}
      aria-label={props.label}
      title={props.hint ? `${name} – ${props.hint}` : name}
    >
      {props.icon}
    </button>
  );
}

// The program name in the colours of troniccad.de; the same in every language.
const BRAND_FIRST = "Tronic";
const BRAND_SECOND = "CAD";

/**
 * The version at the top right. With an update it turns into a button that
 * leads to installing it, or, where the program cannot install by itself, to
 * the release page; without one it shows the version and opens that page.
 */
export interface VersionBadge {
  version: string;
  /** "install": a file for this system is ready; "notice": fetched by hand. */
  update: { state: "install" | "notice"; version: string; security: boolean } | null;
}

export function Toolbar(props: {
  menu: ReactNode;
  hasProject: boolean;
  canSave: boolean;
  /** Whether the open project has changes that are not in its file. */
  unsaved?: boolean;
  onNew: () => void;
  onOpen: () => void;
  onSave: () => void;
  onSaveAs: () => void;
  onClose: () => void;
  language: string;
  onLanguage: (language: string) => void;
  onDonate: () => void;
  badge: VersionBadge | null;
  onBadge: () => void;
  /** The open project, shown as a tab; null on the start page. */
  projectName?: string | null;
  onHelp?: () => void;
  onSettings?: () => void;
  /** "Fehler melden": between the version and the handbook (decided 14.12.2026). */
  onReport?: () => void;
}) {
  const { t } = useTranslation();
  const state = !props.hasProject ? null : props.unsaved ? "unsaved" : "saved";
  return (
    <header className="toolbar">
      <div className="brand">
        {icons.logo}
        <span className="brand-name">
          {BRAND_FIRST}
          <span className="brand-cad">{BRAND_SECOND}</span>
        </span>
      </div>
      {props.menu}
      <div className="tool-group">
        <ToolButton icon={icons.newFile} label={t("toolbar.new")} shortcut="Ctrl+N" onClick={props.onNew} />
        <ToolButton icon={icons.open} label={t("toolbar.open")} shortcut="Ctrl+O" onClick={props.onOpen} />
      </div>
      <div className="tool-group">
        <ToolButton
          icon={icons.save}
          label={t("toolbar.save")}
          shortcut="Ctrl+S"
          hint={state ? t(`toolbar.savedState.${state}`) : undefined}
          className={state ? `save-${state}` : undefined}
          disabled={!props.canSave}
          onClick={props.onSave}
        />
        <ToolButton
          icon={icons.saveAs}
          label={t("toolbar.saveAs")}
          shortcut="Ctrl+Shift+S"
          disabled={!props.canSave}
          onClick={props.onSaveAs}
        />
        <ToolButton
          icon={icons.close}
          label={t("toolbar.close")}
          disabled={!props.hasProject}
          onClick={props.onClose}
        />
      </div>
      {props.projectName && (
        <span className="project-tab" title={props.projectName}>
          {props.projectName}
        </span>
      )}
      {state && (
        <span className={`save-state save-state-${state}`} title={t(`toolbar.savedState.${state}`)} data-testid="save-state">
          <span className="save-state-mark" aria-hidden="true">
            {state === "saved" ? "✓" : "●"}
          </span>
          <span className="save-state-text">{t(`toolbar.savedState.${state}Short`)}</span>
        </span>
      )}
      <span className="toolbar-spacer" />
      <button type="button" className="pill-button pill-donate" aria-label={t("donate.label")} title={`${t("donate.label")}: ${t("donate.hint")}`} onClick={props.onDonate}>
        {icons.donate}
        <span>{t("donate.short")}</span>
      </button>
      {props.badge && <Badge badge={props.badge} onClick={props.onBadge} />}
      {props.onReport && (
        <button type="button" className="pill-button pill-report" aria-label={t("report.button")} title={t("report.hint")} data-testid="report-button" onClick={props.onReport}>
          {icons.bug}
          <span>{t("report.button")}</span>
        </button>
      )}
      {props.onHelp && (
        <button type="button" className="icon-button toolbar-icon" aria-label={t("menu.handbook")} title={`${t("menu.handbook")} (F1)`} onClick={props.onHelp}>
          {icons.help}
        </button>
      )}
      {props.onSettings && (
        <button type="button" className="icon-button toolbar-icon" aria-label={t("welcome.side.settings")} title={t("welcome.side.settings")} onClick={props.onSettings}>
          {icons.settings}
        </button>
      )}
      <label className="language-picker">
        <span>{t("toolbar.language")}</span>
        <select aria-label={t("toolbar.language")} title={t("toolbar.language")} value={props.language} onChange={(event) => props.onLanguage(event.target.value)}>
          {LANGUAGES.map(({ code, label }) => (
            <option key={code} value={code}>
              {label}
            </option>
          ))}
        </select>
      </label>
    </header>
  );
}

function Badge(props: { badge: VersionBadge; onClick: () => void }) {
  const { t } = useTranslation();
  const { update, version } = props.badge;
  if (!update) {
    return (
      <button type="button" className="pill-button pill-version" title={t("update.badgeHint")} data-testid="version-badge" onClick={props.onClick}>
        {t("update.badge", { version })}
      </button>
    );
  }
  const label = t(update.security ? "update.badgeSecurity" : "update.badgeUpdate", { version: update.version });
  const hint = t(update.state === "install" ? "update.badgeUpdateHint" : "update.badgeNoticeHint", { version: update.version });
  return (
    <button
      type="button"
      className={`pill-button ${update.security ? "pill-security" : "pill-update"}`}
      title={hint}
      data-testid="version-badge"
      onClick={props.onClick}
    >
      {icons.update}
      <span>{label}</span>
    </button>
  );
}
