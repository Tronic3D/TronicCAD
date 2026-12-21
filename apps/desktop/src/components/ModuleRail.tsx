import { Fragment } from "react";
import { useTranslation } from "react-i18next";
import { icons } from "./icons";

export type Module = "project" | "details" | "schematic" | "pcb" | "view3d" | "simulation" | "ai" | "cloud" | "team" | "settings" | "designer" | "footprint" | "assign" | "extensions" | "help";

/** Work on the design, then help and working together; a line between the groups. */
const PROJECT_GROUPS = [
  ["schematic", "assign", "pcb", "view3d", "simulation"],
  ["ai", "cloud", "team"],
] as const;

export function ModuleRail(props: {
  active: Module;
  hasProject: boolean;
  onSelect: (module: Module) => void;
}) {
  const { t } = useTranslation();
  return (
    <nav className="rail" aria-label={t("modules.label")}>
      <button
        type="button"
        className={`rail-item${props.active === "project" ? " rail-item-active" : ""}`}
        aria-current={props.active === "project" ? "page" : undefined}
        onClick={() => props.onSelect("project")}
      >
        {icons.home}
        <span className="rail-text">{t("modules.project")}</span>
      </button>
      {/* "Projekte" leads to the start page; the open project's data are one below. */}
      <button
        type="button"
        className={`rail-item${props.active === "details" ? " rail-item-active" : ""}`}
        aria-current={props.active === "details" ? "page" : undefined}
        disabled={!props.hasProject}
        title={props.hasProject ? undefined : t("modules.needsProject")}
        onClick={() => props.onSelect("details")}
      >
        {icons.project}
        <span className="rail-text">{t("modules.details")}</span>
      </button>
      <hr className="rail-separator" />
      {PROJECT_GROUPS.map((group, index) => (
        <Fragment key={group[0]}>
          {index > 0 && <hr className="rail-separator" />}
          {group.map((id) => (
            <button
              key={id}
              type="button"
              className={`rail-item${props.active === id ? " rail-item-active" : ""}`}
              aria-current={props.active === id ? "page" : undefined}
              disabled={!props.hasProject}
              title={props.hasProject ? undefined : t("modules.needsProject")}
              onClick={() => props.onSelect(id)}
            >
              {icons[id]}
              <span className="rail-text">{t(`modules.${id}`)}</span>
            </button>
          ))}
        </Fragment>
      ))}
      {/* Extensions are opened from the Tools menu. */}
      <hr className="rail-separator" />
      <button
        type="button"
        className={`rail-item${props.active === "help" ? " rail-item-active" : ""}`}
        aria-current={props.active === "help" ? "page" : undefined}
        onClick={() => props.onSelect("help")}
      >
        {icons.help}
        <span className="rail-text">{t("modules.help")}</span>
      </button>
    </nav>
  );
}
