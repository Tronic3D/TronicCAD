// TronicCAD's own icon set, drawn for this project (see IP_COMPLIANCE.md).
import { ReactNode } from "react";

/** The colour says what a tool does; see "Icon colours" in styles.css. */
type Tone = "create" | "file" | "save" | "remove" | "draw" | "net" | "copper" | "change" | "view" | "extra";

function Icon({ children, tone }: { children: ReactNode; tone?: Tone }) {
  return (
    <svg
      className={tone ? `icon icon-${tone}` : "icon"}
      viewBox="0 0 24 24"
      fill="none"
      stroke="currentColor"
      strokeWidth="1.7"
      strokeLinecap="round"
      strokeLinejoin="round"
      aria-hidden="true"
    >
      {children}
    </svg>
  );
}

export const icons = {
  // The mark of troniccad.de, same as icons/source.svg.
  logo: (
    <svg className="logo" viewBox="0 0 64 64" aria-hidden="true">
      <rect x="2" y="2" width="60" height="60" rx="14" fill="#1a6fe8" />
      <g fill="none" stroke="#ffffff" strokeWidth="5" strokeLinecap="round" strokeLinejoin="round">
        <path d="M14 20H50" />
        <path d="M32 20V36L40 44V50" />
      </g>
      <circle cx="14" cy="20" r="5" fill="#f7c21a" />
      <circle cx="50" cy="20" r="5" fill="#f7c21a" />
      <circle cx="40" cy="50" r="5" fill="#f7c21a" />
    </svg>
  ),
  newFile: (
    <Icon tone="create">
      <path className="icon-fill" d="M6 3h8l4 4v14H6z" />
      <path d="M14 3v4h4M12 11v6M9 14h6" />
    </Icon>
  ),
  open: (
    <Icon tone="file">
      <path d="M3 7V5h6l2 2h8v3" />
      <path className="icon-fill" d="M3 19 5.5 10H22l-2.5 9z" />
    </Icon>
  ),
  save: (
    <Icon tone="save">
      <path className="icon-fill" d="M4 4h13l3 3v13H4z" />
      <path d="M8 4v5h7V4M7 20v-7h10v7" />
    </Icon>
  ),
  saveAs: (
    <Icon tone="extra">
      <path d="M12 20H4V4h13l3 3v4" />
      <path d="M8 4v5h7V4M14 21l1-3.5 5-5 2.5 2.5-5 5z" />
    </Icon>
  ),
  close: (
    <Icon tone="remove">
      <path d="m6 6 12 12M18 6 6 18" />
    </Icon>
  ),
  home: (
    <Icon tone="file">
      <path d="M3 11.5 12 4l9 7.5M5.5 9.5V20h13V9.5M10 20v-5.5h4V20" />
    </Icon>
  ),
  project: (
    <Icon tone="save">
      <path className="icon-fill" d="M4 5h16v14H4zM4 9h16M9 9v10" />
    </Icon>
  ),
  schematic: (
    <Icon tone="net">
      <path d="M2 12h5l1.5-3 3 6 3-6L16 12h6" />
    </Icon>
  ),
  assign: (
    <Icon tone="extra">
      <rect x="2.5" y="7" width="6" height="10" />
      <path d="M10.5 12h4M12.5 10l2 2-2 2" />
      <rect x="16.5" y="6" width="5" height="4" />
      <rect x="16.5" y="14" width="5" height="4" />
    </Icon>
  ),
  pcb: (
    <Icon tone="net">
      <rect className="icon-fill" x="3" y="4" width="18" height="16" rx="1.5" />
      <path d="M7 16v-4l3-3h4" />
      <circle cx="16" cy="9" r="1.6" />
      <circle cx="7" cy="17" r="0.6" />
      <path d="M12 16h5" />
    </Icon>
  ),
  library: (
    <Icon tone="copper">
      <path d="M6 7h12v10H6zM9 7V3M15 7V3M9 21v-4M15 21v-4" />
    </Icon>
  ),
  view3d: (
    <Icon tone="view">
      <path d="m12 3 8 4.5v9L12 21l-8-4.5v-9zM4 7.5l8 4.5 8-4.5M12 12v9" />
    </Icon>
  ),
  simulation: (
    <Icon tone="remove">
      <path d="M3 20V4M3 20h18M6 15c2-8 3.5-8 5.5-3s3.5 5 6.5-4" />
    </Icon>
  ),
  ai: (
    <Icon tone="extra">
      <path className="icon-fill" d="M12 3l1.8 5.2L19 10l-5.2 1.8L12 17l-1.8-5.2L5 10l5.2-1.8zM19 16l.8 2.2L22 19l-2.2.8L19 22l-.8-2.2L16 19l2.2-.8z" />
    </Icon>
  ),
  pointer: (
    <Icon tone="view">
      <path className="icon-fill" d="M6 3v15l4-4 3 7 3-1-3-7h6z" />
    </Icon>
  ),
  wire: (
    <Icon tone="net">
      <path d="M3 18h7V6h11" />
      <circle cx="3" cy="18" r="1.3" />
      <circle cx="21" cy="6" r="1.3" />
    </Icon>
  ),
  bus: (
    <Icon tone="save">
      <path d="M3 9h18M3 15h18M8 6l-2 12M18 6l-2 12" />
    </Icon>
  ),
  label: (
    <Icon tone="file">
      <path className="icon-fill" d="M3 7h12l6 5-6 5H3z" />
      <circle cx="7" cy="12" r="1" />
    </Icon>
  ),
  noConnect: (
    <Icon tone="remove">
      <path d="M2 12h8M7 7l10 10M17 7 7 17" />
    </Icon>
  ),
  junction: (
    <Icon tone="net">
      <path d="M12 3v18M3 12h18" />
      <circle cx="12" cy="12" r="2.4" fill="currentColor" />
    </Icon>
  ),
  block: (
    <Icon tone="extra">
      <rect className="icon-fill" x="6" y="4" width="14" height="16" rx="1" />
      <path d="M2 9h4M2 15h4M10 9h6M10 13h6" />
    </Icon>
  ),
  undo: (
    <Icon tone="change">
      <path d="M8 5 3 10l5 5" />
      <path d="M3 10h11a6 6 0 0 1 0 12h-3" />
    </Icon>
  ),
  redo: (
    <Icon tone="change">
      <path d="m16 5 5 5-5 5" />
      <path d="M21 10H10a6 6 0 0 0 0 12h3" />
    </Icon>
  ),
  rotate: (
    <Icon tone="view">
      <path d="M20 12a8 8 0 1 1-2.6-5.9" />
      <path d="M20 3v5h-5" />
    </Icon>
  ),
  mirror: (
    <Icon tone="view">
      <path d="M12 3v18" strokeDasharray="2 2.5" />
      <path d="M9 7 3 17h6zM15 7l6 10h-6z" />
    </Icon>
  ),
  trash: (
    <Icon tone="remove">
      <path d="M4 7h16M9 7V4h6v3M6 7l1 14h10l1-14M10 11v6M14 11v6" />
    </Icon>
  ),
  annotate: (
    <Icon tone="extra">
      <path d="M9 4 7 20M17 4l-2 16M4 9h16M3 15h16" />
    </Icon>
  ),
  fit: (
    <Icon tone="view">
      <path d="M4 9V4h5M15 4h5v5M20 15v5h-5M9 20H4v-5" />
    </Icon>
  ),
  polygon: (
    <Icon tone="draw">
      <path className="icon-fill" d="M5 6l9-2 6 7-5 9-10-3z" />
    </Icon>
  ),
  rectangle: (
    <Icon tone="draw">
      <rect className="icon-fill" x="4" y="6" width="16" height="12" />
    </Icon>
  ),
  line: (
    <Icon tone="draw">
      <path d="M5 19L19 5" />
      <circle cx="5" cy="19" r="1.3" />
      <circle cx="19" cy="5" r="1.3" />
    </Icon>
  ),
  circle: (
    <Icon tone="draw">
      <circle className="icon-fill" cx="12" cy="12" r="8" />
    </Icon>
  ),
  arc: (
    <Icon tone="draw">
      <path d="M4 17a8 8 0 0 1 16 0" />
      <circle cx="12" cy="17" r="1" />
    </Icon>
  ),
  text: (
    <Icon tone="extra">
      <path d="M5 5h14M12 5v14M9 19h6" />
    </Icon>
  ),
  pin: (
    <Icon tone="net">
      <path d="M2 12h11" />
      <circle cx="2.5" cy="12" r="1.3" />
      <rect className="icon-fill" x="13" y="6" width="8" height="12" />
    </Icon>
  ),
  origin: (
    <Icon tone="remove">
      <circle className="icon-fill" cx="12" cy="12" r="5" />
      <path d="M12 3v18M3 12h18" />
    </Icon>
  ),
  pad: (
    <Icon tone="copper">
      <rect className="icon-fill" x="5" y="7" width="14" height="10" rx="2" />
      <circle cx="12" cy="12" r="2.2" />
    </Icon>
  ),
  table: (
    <Icon tone="save">
      <rect className="icon-fill" x="3" y="5" width="18" height="14" />
      <path d="M3 10h18M3 14.5h18M9 5v14" />
    </Icon>
  ),
  ruler: (
    <Icon tone="file">
      <path className="icon-fill" d="M3 17L17 3l4 4L7 21zM7 13l2 2M10 10l2 2M13 7l2 2" />
    </Icon>
  ),
  settings: (
    <Icon>
      <circle cx="12" cy="12" r="3" />
      <path d="M12 2v3M12 19v3M2 12h3M19 12h3M4.9 4.9l2.1 2.1M17 17l2.1 2.1M4.9 19.1L7 17M17 7l2.1-2.1" />
    </Icon>
  ),
  plus: (
    <Icon tone="create">
      <path d="M12 5v14M5 12h14" />
    </Icon>
  ),
  cloud: (
    <Icon tone="save">
      <path className="icon-fill" d="M7 18a4.5 4.5 0 0 1-.6-9A6 6 0 0 1 18 9.5a4.3 4.3 0 0 1-.5 8.5z" />
    </Icon>
  ),
  extensions: (
    <Icon tone="extra">
      <path className="icon-fill" d="M10 4h4v3h3a1 1 0 0 1 1 1v3h3v4h-3v3a1 1 0 0 1-1 1H7a1 1 0 0 1-1-1v-3H3v-4h3V8a1 1 0 0 1 1-1h3z" />
    </Icon>
  ),
  donate: (
    <Icon>
      <path d="M4 9h12v5a5 5 0 0 1-5 5H9a5 5 0 0 1-5-5z" />
      <path d="M16 10h1.5a2.5 2.5 0 0 1 0 5H16" />
      <path d="M8 3.5c-.6.8.6 1.7 0 2.5M12 3.5c-.6.8.6 1.7 0 2.5" />
    </Icon>
  ),
  help: (
    <Icon tone="save">
      <circle className="icon-fill" cx="12" cy="12" r="9" />
      <path d="M9.5 9.5a2.5 2.5 0 1 1 3.5 2.3c-.7.3-1 .9-1 1.7M12 17h.01" />
    </Icon>
  ),
  bug: (
    <Icon>
      <rect x="7" y="8" width="10" height="12" rx="5" />
      <path d="M9 8a3 3 0 0 1 6 0M12 12v8M7 13H3M21 13h-4M7.5 17.5 4 20M16.5 17.5 20 20M7.5 9.5 4 7M16.5 9.5 20 7" />
    </Icon>
  ),
  update: (
    <Icon>
      <path d="M20 12a8 8 0 1 1-2.3-5.6M20 4v4h-4" />
    </Icon>
  ),
  license: (
    <Icon tone="file">
      <circle className="icon-fill" cx="8" cy="15" r="4" />
      <path d="M11 12l8-8M16 7l3 3M13.5 9.5l2 2" />
    </Icon>
  ),
  // Two people, one behind the other.
  team: (
    <Icon tone="view">
      <circle cx="9" cy="8" r="3" />
      <path d="M3.5 19a5.5 5.5 0 0 1 11 0" />
      <path d="M15.5 5.3a3 3 0 0 1 0 5.4M17 14.2a5.5 5.5 0 0 1 3.5 4.8" />
    </Icon>
  ),
};
