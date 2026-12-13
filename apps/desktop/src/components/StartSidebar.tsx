import { useTranslation } from "react-i18next";
import { icons } from "./icons";

/**
 * The blue side bar of the start page. It stands in for the module bar while no
 * project is open, when the modules cannot be chosen anyway; every entry runs a
 * command of the menu bar.
 */
export function StartSidebar(props: { onCommand: (id: string) => void }) {
  const { t } = useTranslation();
  const ctrl = (key: string) => `${t("keys.ctrl")}+${key}`;
  const entry = (id: string, icon: keyof typeof icons, label: string, shortcut?: string) => (
    <button type="button" className="start-side-item" onClick={() => props.onCommand(id)}>
      {icons[icon]}
      <span className="start-side-label">{label}</span>
      {shortcut && <kbd>{shortcut}</kbd>}
    </button>
  );
  return (
    <nav className="start-side" aria-label={t("welcome.side.label")}>
      <div className="start-side-item start-side-active" aria-current="page">
        {icons.home}
        <span className="start-side-label">{t("welcome.side.start")}</span>
      </div>
      {entry("new", "newFile", t("toolbar.new"), ctrl("N"))}
      {entry("open", "open", t("toolbar.open"), ctrl("O"))}
      <p className="start-side-caption">{t("welcome.side.import")}</p>
      {entry("importKicad", "schematic", t("welcome.side.importKicad"))}
      {entry("importEasyeda", "pcb", t("welcome.side.importEasyeda"))}
      <hr className="start-side-separator" />
      {entry("settings", "settings", t("welcome.side.settings"))}
      {entry("handbook", "help", t("menu.handbook"), "F1")}
      {entry("about", "license", t("menu.about"))}
    </nav>
  );
}
