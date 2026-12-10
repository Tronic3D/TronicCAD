import { ReactNode } from "react";

/**
 * A tool of an editor toolbar. The translated name carries the shortcut in
 * the user's words ("Leitung (W)", "Löschen (Entf)") and is the tooltip. The
 * name also shows next to the icon when the setting "tool_labels" is "text"
 * (CSS on `html[data-tool-labels="text"]`), there without the shortcut.
 */
export function IconTool(props: {
  label: string;
  icon: ReactNode;
  /** For assistive technology, e.g. "W" or "Ctrl+Z"; the name already shows it. */
  shortcut?: string;
  active?: boolean;
  disabled?: boolean;
  onClick: () => void;
}) {
  return (
    <button
      type="button"
      className={`icon-tool${props.active ? " icon-tool-active" : ""}`}
      aria-label={props.label}
      aria-pressed={props.active}
      aria-keyshortcuts={props.shortcut?.replace("Ctrl", "Control").replace("Del", "Delete")}
      title={props.label}
      disabled={props.disabled}
      onClick={props.onClick}
    >
      {props.icon}
      <span className="icon-tool-text">{props.shortcut ? withoutShortcut(props.label) : props.label}</span>
    </button>
  );
}

/** "Leitung (W)" → "Leitung"; only the trailing bracket goes. */
export const withoutShortcut = (label: string) => label.replace(/\s*\([^()]*\)$/, "");
