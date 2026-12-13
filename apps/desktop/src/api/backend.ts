// The only module that talks to the Rust backend and the native window.
import { invoke } from "@tauri-apps/api/core";
import type { PadDef as DesignerPad, TemplateSpec } from "../designer/model";
import type { EditedSymbol, SymbolListEntry, SymbolSpec } from "../designer/editorTypes";
import type { EditedFootprint, FootprintListEntry, FootprintSpec, MountText, PackageGroup } from "../footprint/types";
import type { AssignFootprint, AssignLibrary, AssignPart, Assignment } from "../assign/types";
import { listen } from "@tauri-apps/api/event";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { open, save } from "@tauri-apps/plugin-dialog";
import { DrcViolation, PcbCommand, PcbView, Point, RouteProposal, SyncReport } from "../pcb/types";
import { AiAnalysis, AiAsk, AiPrepared, AiReply, AiSettings, AiStatus, Consent, ProviderConfig } from "../ai/types";
import { Choice, Comparison, LinkView, Mode, ResolveReport, SyncReport as CloudSyncReport, Target, TargetKind, Version } from "../cloud/types";
import type { UpdateStatus } from "../update/UpdatePanel";
import type { SupportInfo } from "../help/HelpPanel";
import type { Component } from "../help/ThirdPartyPanel";
import type { ExtensionsOverview, RunResult } from "../extensions/ExtensionsPanel";
import { AnalysisRequest, SimPreparation, SimRun } from "../simulation/types";
import { Scene } from "../view3d/types";
import type { ReadinessReport } from "../readiness/types";
import type { GerberPreview } from "../gerber/types";
import type { OwnProfileDetails, ProfileList, ProfilePlan } from "../profiles/types";
import type { BomView, PriceSettings, PriceSetup, Secrets } from "../prices/types";
import { ApplyResult, Clip, Component as SchematicComponent, CustomPartSpec, EditCommand, NetHighlight, SchematicView, SymbolDef, Violation } from "../schematic/types";
import type { DrawingFrame, FrameDrawing, Logo, PaperFormat, SheetFrame, TitleBlockTemplate } from "../schematic/frame";
import { today } from "../schematic/frame";
import type { PdfDocument } from "../schematic/printout";

/** What went into a STEP file. */
export interface StepSummary {
  holes: number;
  parts: number;
  /** Parts written as the bounding box of their imported model. */
  model_boxes: number;
  /** Parts without body or model, written as a block over the courtyard. */
  fallback_boxes: number;
}

export interface ProjectView {
  id: string;
  path: string;
  name: string;
  description: string;
  createdAt: string;
  modifiedAt: string;
  dirty: boolean;
  formatVersion: number;
  recovery: RecoveryEntry | null;
  /** The file was older than this version and was brought up to date on opening. */
  upgraded: { from: number; to: number; saved: boolean } | null;
}

export interface RecoveryEntry {
  path: string;
  name: string;
  savedAt: string;
  diskState: "unchanged" | "changed" | "missing";
}

export interface AutosaveEvent {
  savedAt: string | null;
  error: CommandError | null;
}

export interface RecentEntry {
  path: string;
  name: string;
  openedAt: string;
  /** Found in the projects folder of the settings, not opened here yet. */
  found: boolean;
}

export interface AppInfo {
  version: string;
  beta?: string | null;
  /** An optimised build as shipped; false or absent while developing. */
  release?: boolean;
  settingsPersistent: boolean;
  autosaveAvailable: boolean;
}

/** A footprint of the library, with how it is mounted. */
export interface FootprintEntry {
  id: string;
  name: string;
  mount: "smd" | "tht" | "mechanical";
  /** Chip size such as "0805", for chip parts. */
  size: string | null;
  /** Numbered pads, each number once. */
  pads: number;
}

/** A footprint of a library source found by its name. */
export interface FootprintHit {
  id: string;
  library: string;
  name: string;
  pads: number;
  /** As far as the names of the library tell. */
  mount: FootprintEntry["mount"] | null;
}

/** A point in nanometres. */
type Xy = { x: number; y: number };

/** A footprint as its preview shows it. Coordinates in nanometres, Y down. */
export interface FootprintPreview {
  name: string;
  pads: { number: string; at: Xy; size: Xy; shape: "rect" | "round" | "oblong"; drill: number | null }[];
  silk: [Xy, Xy][];
  courtyard: [Xy, Xy];
}

/** A package a symbol can be placed in: a chip size or "tht". */
export interface PackageChoice {
  variant: string;
  footprint: string;
}

/** A folder of KiCad libraries, read where it is. */
export interface LibrarySource {
  id: string;
  name: string;
  path: string;
  license: string;
  enabled: boolean;
  /** KiCad libraries are only read; TronicCAD libraries are written by the designer. */
  kind: "kicad" | "tronic";
  status: "indexing" | "ready" | "missing" | "new";
  symbols: number;
  usable: number;
  /** Every footprint read; `usableFootprints` of them can be used. */
  footprints: number;
  usableFootprints: number;
  unreadable: number;
}

/** A part found in a library source. */
/** How manufacturing files are written: on their own, or packed. */
export type FabPackage = "files" | "zip" | "tar-gz";

export interface FabExport {
  files: string[];
  /** The archive's name in the folder, when packed. */
  archive: string | null;
}

/** A footprint of a library source that fits a symbol by the library's filters. */
export interface SourceFootprint {
  id: string;
  library: string;
  name: string;
  /** One pad for each pin number of the symbol. */
  fits: boolean;
  mount: FootprintEntry["mount"] | null;
}

export interface SourceHit {
  id: string;
  library: string;
  name: string;
  description: string;
  source: string;
  footprint: string | null;
  /** Why it cannot be used, if it cannot. */
  skipped: string | null;
}

/** A symbol library of a source, for browsing. */
export interface SourceLibrary {
  source: string;
  library: string;
  /** Parts that can be placed. */
  usable: number;
}

/** A part of the user's own library. */
/** Reading a datasheet: "text" for all pages at once, then "drawings" and "tables" page by page. */
export interface DatasheetProgress {
  stage: "text" | "drawings" | "tables";
  done: number;
  total: number;
}

/** One line of a dimension table, in nanometres; a table may leave out columns. */
export interface DimensionRow {
  symbol: string;
  min: number | null;
  nom: number | null;
  max: number | null;
}

/** A dimension table found in a datasheet, already in millimetres. */
export interface DimensionTable {
  page: number;
  title: string;
  family: string | null;
  /** Printed in inches and turned into millimetres. */
  inches: boolean;
  /** No unit found: read as millimetres. */
  unitAssumed: boolean;
  rows: DimensionRow[];
}

export type PackageFamily = "gull_wing_dual" | "gull_wing_quad" | "sot" | "dip" | "no_lead_dual" | "no_lead_quad" | "bga";
/** IPC-7351 density level: most (A), nominal (B), least (C) room for the pads. */
export type Density = "most" | "nominal" | "least";

/** Triangles of one colour: x, y, z per corner, with a normal per corner. */
export interface ColoredMesh {
  color: [number, number, number];
  mesh: { positions: number[]; normals: number[] };
}

/** Footprint and body computed from a dimension table, before saving. */
export interface PackagePreview {
  /** The table read as dimensions, as the backend takes it back when saving. */
  dimensions: Record<string, unknown>;
  pattern: {
    pads: DesignerPad[];
    bodySize: { x: number; y: number };
    height: number;
    courtyardMargin: number;
  };
  meshes: ColoredMesh[];
}

/** Sharing of own parts (docs/specs/sharing.md). */
export interface ShareSettings {
  server: string;
  enabled: boolean;
  defaultServer: string;
}

export interface ShareSummary {
  name: string;
  pins: number;
  pads: number;
  bodyParts: number;
  model: string | null;
  modelLeftOut: boolean;
  datasheet: string | null;
  datasheetLeftOut: boolean;
  bytes: number;
}

export interface SharePreview {
  summary: ShareSummary;
  symbol: unknown;
  footprint: FootprintPreview | null;
}

export type ShareStatus =
  | { status: "submitted" }
  | { status: "in_review" }
  | { status: "accepted"; link?: string | null }
  | { status: "rejected"; reason?: string | null }
  | { status: "withdrawn" };

export interface SubmissionView {
  id: string;
  name: string;
  part: string;
  server: string;
  sentAt: string;
  status: ShareStatus | null;
  /** Why the last question about it failed, as an error code. */
  problem: string | null;
}

export interface ShareRequest {
  id: string;
  library: string;
  ownModel: boolean;
  attribution: string | null;
  contact: string | null;
  consent: boolean;
}

/** A datasheet in the `datasheets` folder of a library. */
export interface StoredDatasheet {
  path: string;
  /** The same content was there already; nothing was copied. */
  alreadyThere: boolean;
}

export interface OwnPartEntry {
  id: string;
  name: string;
  pins: number;
  pads: number;
  footprint: string | null;
  model: string | null;
  fromProposal: boolean;
  /** The key of the library the part is in. */
  library: string;
}

/** What a folder is before it is added: a TronicCAD library, empty, KiCad or something else. */
export interface FolderInspection {
  kind: "library" | "empty" | "kicad" | "other";
  name: string;
  /** What setting it up as a TronicCAD library would create. */
  missing: string[];
}

/** A library the designer can save to; "own" is the own library. */
export interface WritableLibrary {
  key: string;
  name: string;
  path: string;
  own: boolean;
  present: boolean;
}

export interface WritableLibraries {
  libraries: WritableLibrary[];
  last: string;
}

export interface OwnLibraryInfo {
  path: string | null;
  defaultPath: string | null;
  present: boolean;
  symbols: number;
  footprints: number;
  unreadable: number;
  migrated: number | null;
  legacyFile: string | null;
  previousKept: string | null;
}

/** Two pads closer than the default clearance, with their gap in nanometres. */
/** The pages of a datasheet read on this computer. */
export interface DatasheetOpened {
  name: string;
  pages: { number: number; chars: number; excerpt: string; topic: "pins" | "package" | null; package: string | null }[];
  limit: number;
}

/** A datasheet request held by the backend, exactly as it would be sent. */
export type DatasheetPrepared = AiPrepared;

/** What a model proposed for a part; lengths in nanometres. */
export interface PartProposal {
  name: string;
  reference_prefix: string;
  description: string;
  package: string;
  pins: { number: string; name: string; kind: string }[];
  footprint: { kind: "template"; template: TemplateSpec } | { kind: "pads"; pads: DesignerPad[] } | null;
  pads: DesignerPad[];
  body: { width: number; length: number; height: number } | null;
  uncertain: string[];
  problems: { code: string; detail: string }[];
}

export interface DatasheetReply {
  id: number;
  text: string;
  stop: "finished" | "truncated" | "refused" | "cancelled";
  seconds: number;
  model: string;
  origin: string;
  proposal: PartProposal | null;
  input_tokens: number | null;
  context_length: number | null;
  /** The server probably cut the request; the model saw only part of it. */
  possibly_cut: boolean;
}

export interface TightPads {
  a: string;
  b: string;
  gap: number;
}

/** What a KiCad import brought. */
export interface ImportResult {
  source: "kicad" | "easyeda";
  project: ProjectView;
  /** Translation keys with how often they happened. */
  notes: Record<string, number>;
  files: number;
  sheets: number;
  parts: number;
  /** What came from the board file, if there was one. */
  board: { parts: number; tracks: number; vias: number; zones: number } | null;
}

export interface MissingFile {
  kind: "datasheet" | "model";
  link: string;
}

/** What archiving wrote. */
export interface ArchiveReport {
  path: string;
  /** Linked files besides the project file. */
  files: number;
  bytes: number;
  missing: MissingFile[];
}

/** What restoring an archive brought back. */
export interface RestoreReport {
  project: ProjectView;
  files: number;
  missing: MissingFile[];
}

export type Theme = "system" | "dark" | "light";
export type SaveOnSwitch = "auto" | "ask" | "off";

export interface Settings {
  theme: Theme;
  projectsDirectory: string | null;
  defaultProjectsDirectory: string | null;
  ownFolder: boolean;
  saveOnSwitch: SaveOnSwitch;
  /** Whether messages of other programs are translated by the AI provider. */
  translateMessages: TranslateMessages;
  /** The version of the limitation of liability the user confirmed, if any. */
  disclaimerAccepted: string | null;
  /** Editor tools as icons only or with their name. */
  toolLabels: ToolLabels;
  /** Grid and crosshair of the schematic editor. */
  schematic: EditorView;
  /** Grid and crosshair of the board editor. */
  pcb: EditorView;
}

export type GridUnit = "mil" | "mm";
export type Crosshair = "small" | "full";

export interface SnippetFolder {
  path: string | null;
  /** True while it is the default folder in the documents. */
  default: boolean;
}

export interface Snippet {
  format: string;
  version: number;
  name: string;
  description: string;
  /** `YYYY-MM-DD` or empty. */
  created: string;
  program: string;
  clip: Clip;
  symbols: SymbolDef[];
}

export interface SnippetList {
  snippets: { file: string; snippet: Snippet }[];
  /** Files in the folder that could not be read. */
  unreadable: string[];
}

/** How an editor shows its grid and the crosshair (settings `schematic_*`, `pcb_*`). */
export interface EditorView {
  gridUnit: GridUnit;
  /** Grid size in nanometres. */
  grid: number;
  crosshair: Crosshair;
  crosshairAlways: boolean;
}

export type ToolLabels = "icons" | "text";

/** The user's own details, all optional, kept only on this computer for the title block of drawing sheets. */
export type { PinoutResult } from "../designer/pinouts";
import type { PinoutResult } from "../designer/pinouts";

export interface UserProfile {
  company: string;
  department: string;
  firstName: string;
  lastName: string;
  street: string;
  postalCode: string;
  city: string;
  country: string;
  email: string;
  phone: string;
}

export type TranslateMessages = "ask" | "yes" | "no";

export type SettingKey =
  | "theme"
  | "projects_directory"
  | "project_own_folder"
  | "save_on_switch"
  | "translate_messages"
  | "disclaimer_accepted"
  | "tool_labels"
  | `${"schematic" | "pcb"}_${"grid_unit" | "grid" | "crosshair" | "crosshair_always"}`;

export interface CommandError {
  code: string;
  params: Record<string, string>;
}

export function isCommandError(value: unknown): value is CommandError {
  return typeof value === "object" && value !== null && "code" in value && "params" in value;
}

// Backend commands run on a thread pool. Project commands go through this
// queue so that an edit followed by a save reaches the backend in that order.
let queue: Promise<unknown> = Promise.resolve();

function ordered<T>(command: string, args?: Record<string, unknown>): Promise<T> {
  const run = () => invoke<T>(command, args);
  const result = queue.then(run, run);
  queue = result.catch(() => undefined);
  return result;
}

/** A placed part as the board editor shows it: its schematic part and symbol. */
export interface PartView {
  sheet: number;
  component: SchematicComponent;
  symbol: SymbolDef;
}

/** A change to a placed part made in the board editor. */
export type PartEdit =
  | { type: "component"; reference: string; value: string }
  | { type: "footprint"; footprint: string | null }
  | { type: "datasheet"; datasheet: string | null }
  | { type: "reset_text"; field: "reference" | "value" };

export const backend = {
  appInfo: () => invoke<AppInfo>("app_info"),
  createProject: (
    location: string,
    name: string,
    description: string,
    ownFolder: boolean,
    outline: Point[] | null = null,
    example: string | null = null,
  ) => ordered<ProjectView>("project_create", { location, name, description, ownFolder, outline, example, today: today() }),
  importEasyeda: (location: string, files: string[], ownFolder: boolean) =>
    ordered<ImportResult>("project_import_easyeda", { location, files, ownFolder }),
  archiveProject: (path: string) => ordered<ArchiveReport>("project_archive", { path }),
  restoreArchive: (archive: string, location: string) =>
    ordered<RestoreReport>("project_restore_archive", { archive, location }),
  importKicad: (location: string, schematic: string, ownFolder: boolean) =>
    ordered<ImportResult>("project_import_kicad", { location, schematic, ownFolder }),
  settings: () => invoke<Settings>("settings_get"),
  setSetting: (key: SettingKey, value: string) => invoke<void>("settings_set", { key, value }),
  profile: {
    get: () => invoke<UserProfile>("profile_get"),
    set: (profile: UserProfile) => invoke<UserProfile>("profile_set", { profile }),
  },
  openProject: (path: string) => ordered<ProjectView>("project_open", { path }),
  updateProject: (name: string, description: string) =>
    ordered<ProjectView>("project_update", { name, description }),
  saveProject: (overwrite: boolean) => ordered<ProjectView>("project_save", { overwrite }),
  saveProjectAs: (path: string) => ordered<ProjectView>("project_save_as", { path }),
  closeProject: () => ordered<void>("project_close"),
  recoveryList: () => invoke<RecoveryEntry[]>("recovery_list"),
  recoverProject: (path: string) => ordered<ProjectView>("project_recover", { path }),
  discardRecovery: (path: string) => ordered<void>("recovery_discard", { path }),
  onAutosave: (handler: (event: AutosaveEvent) => void) =>
    listen<AutosaveEvent>("autosave", (event) => handler(event.payload)),
  recentProjects: () => invoke<RecentEntry[]>("recent_list"),
  removeRecent: (path: string) => invoke<void>("recent_remove", { path }),
  getLanguage: () => invoke<string | null>("language_get"),
  setLanguage: (language: string) => invoke<void>("language_set", { language }),

  async pickSavePath(filterName: string, defaultPath?: string): Promise<string | null> {
    return save({ defaultPath, filters: [{ name: filterName, extensions: ["tronic"] }] });
  },
  async pickOpenPath(filterName: string): Promise<string | null> {
    return open({ multiple: false, filters: [{ name: filterName, extensions: ["tronic"] }] });
  },

  async pickSaveFile(filterName: string, extension: string, defaultPath?: string): Promise<string | null> {
    return save({ defaultPath, filters: [{ name: filterName, extensions: [extension] }] });
  },
  async pickOpenFile(filterName: string, extension: string | string[]): Promise<string | null> {
    const extensions = Array.isArray(extension) ? extension : [extension];
    return open({ multiple: false, filters: [{ name: filterName, extensions }] });
  },

  /** Several files at once; a single choice comes back as a list too. */
  async pickOpenFiles(filterName: string, extensions: string[]): Promise<string[] | null> {
    const chosen = await open({ multiple: true, filters: [{ name: filterName, extensions }] });
    if (chosen === null) return null;
    const files = Array.isArray(chosen) ? chosen : [chosen];
    return files.length > 0 ? files : null;
  },

  async pickModelFile(filterName: string): Promise<string | null> {
    return open({ multiple: false, filters: [{ name: filterName, extensions: ["stl", "obj", "wrl", "vrml", "step", "stp"] }] });
  },

  async pickDirectory(): Promise<string | null> {
    return open({ multiple: false, directory: true });
  },

  sources: {
    list: () => invoke<LibrarySource[]>("sources_list"),
    detect: () => invoke<string[]>("sources_detect"),
    add: (path: string) => invoke<LibrarySource[]>("sources_add", { path }),
    inspect: (path: string) => invoke<FolderInspection>("sources_inspect", { path }),
    remove: (id: string) => invoke<LibrarySource[]>("sources_remove", { id }),
    reindex: (id: string) => invoke<LibrarySource[]>("sources_reindex", { id }),
    licenses: () => invoke<{ name: string; path: string; license: string }[]>("sources_licenses"),
    search: (query: string) => invoke<SourceHit[]>("library_search", { query }),
    /** The definition of a part from a source, for the preview while placing. */
    symbol: (id: string) => invoke<SymbolDef | null>("library_source_symbol", { id }),
    /** A footprint of any library, for its preview. */
    footprintPreview: (id: string) => invoke<FootprintPreview | null>("library_footprint_preview", { id }),
    /** The footprints of the sources that fit a part from a source. */
    footprints: (symbol: string) => invoke<SourceFootprint[]>("library_source_footprints", { symbol }),
    searchFootprints: (query: string) => invoke<FootprintHit[]>("library_footprint_search", { query }),
    /** The symbol libraries of the enabled sources. */
    libraries: () => invoke<SourceLibrary[]>("library_source_libraries"),
    /** The parts of one symbol library of the sources. */
    browse: (library: string) => invoke<SourceHit[]>("library_source_browse", { library }),
    onChanged: (handler: () => void) => listen("sources-changed", () => handler()),
  },

  libraries: {
    writable: () => invoke<WritableLibraries>("libraries_writable"),
    /** Sets a folder up as a TronicCAD library and adds it to the sources. */
    create: (path: string, name: string) => invoke<WritableLibraries>("libraries_create", { path, name }),
    own: () => invoke<OwnLibraryInfo>("own_library_info"),
    /** `null` goes back to the default folder. */
    setOwnPath: (path: string | null, setup: boolean) => invoke<OwnLibraryInfo>("own_library_set_path", { path, setup }),
    openFolder: (key: string) => invoke<void>("library_open_folder", { key }),
  },

  designer: {
    list: () => invoke<OwnPartEntry[]>("own_library_list"),
    template: (template: Record<string, unknown>) => invoke<DesignerPad[]>("footprint_template", { template }),
    check: (design: unknown) => invoke<TightPads[]>("footprint_check", { design }),
    /** Footprint and 3D body from the rows of a dimension table; nothing is stored. */
    packagePreview: (family: PackageFamily, pins: number, table: DimensionRow[], density: Density) =>
      invoke<PackagePreview>("package_preview", { family, pins, table, density }),
    save: (part: unknown, library: string, replace: boolean) =>
      ordered<{ id: string; tight: TightPads[]; parts: OwnPartEntry[] }>("own_library_save", { part, library, replace }),
    remove: (id: string, library: string) => invoke<OwnPartEntry[]>("own_library_delete", { id, library }),
    datasheet: {
      open: (path: string) => invoke<DatasheetOpened>("part_datasheet_open", { path }),
      prepare: (pages: number[], language: string) => invoke<DatasheetPrepared>("part_datasheet_prepare", { pages, language }),
      send: (id: number, consent: Consent) => invoke<DatasheetReply>("part_datasheet_send", { id, consent }),
      /** The pinout drawings, read on this computer without a model. */
      pinouts: (path: string) => invoke<PinoutResult>("part_datasheet_pinouts", { path }),
      /** Copies a file into the library's `datasheets` folder, unless its content is there already. */
      store: (path: string, library: string) => invoke<StoredDatasheet>("datasheet_store", { path, library }),
      /** How far reading the pinout drawings is: the text of all pages first, then page by page. */
      onProgress: (handler: (progress: DatasheetProgress) => void) =>
        listen<DatasheetProgress>("datasheet-progress", (event) => handler(event.payload)),
    },
  },

  /** The symbol editor: symbols of the user's libraries, saved on their own. */
  symbolEditor: {
    list: () => invoke<SymbolListEntry[]>("symbol_editor_list"),
    /** An own symbol, or a copy of a TronicCAD or KiCad one. */
    load: (id: string) => invoke<EditedSymbol | null>("symbol_editor_load", { id }),
    save: (symbol: SymbolSpec, library: string, replace: boolean) =>
      ordered<{ id: string; symbols: SymbolListEntry[] }>("symbol_editor_save", { symbol, library, replace }),
    remove: (id: string, library: string) => invoke<SymbolListEntry[]>("symbol_editor_delete", { id, library }),
  },

  /** The footprint editor: footprints of the user's libraries with their drawing. */
  footprintEditor: {
    list: () => invoke<FootprintListEntry[]>("footprint_editor_list"),
    /** An own footprint, or a copy of any other. */
    load: (id: string) => invoke<EditedFootprint | null>("footprint_editor_load", { id }),
    save: (footprint: FootprintSpec, library: string, replace: boolean) =>
      ordered<{ id: string; tight: TightPads[]; footprints: FootprintListEntry[] }>("footprint_editor_save", { footprint, library, replace }),
    /** Refused while a symbol of the same library uses the footprint. */
    remove: (id: string, library: string) => invoke<FootprintListEntry[]>("footprint_editor_delete", { id, library }),
    /** The package group and mount the pads give, while drawing. */
    group: (pads: DesignerPad[]) => invoke<[PackageGroup, MountText]>("footprint_editor_group", { pads }),
  },

  /** The footprint assignment of the open project's parts. */
  assign: {
    libraries: () => invoke<AssignLibrary[]>("assign_libraries"),
    /** The footprints of one library, or of all with null. */
    footprints: (library: string | null) => invoke<AssignFootprint[]>("assign_footprints", { library }),
    parts: () => ordered<AssignPart[]>("assign_parts"),
    /** Writes every assignment into the schematic as one undo step. */
    apply: (assignments: Assignment[]) => ordered<AssignPart[]>("assign_apply", { assignments }),
  },

  pcb: {
    view: () => ordered<PcbView>("pcb_view"),
    footprintAlternatives: (reference: string) =>
      ordered<FootprintEntry[]>("pcb_footprint_alternatives", { reference }),
    swapFootprint: (reference: string, footprint: string) =>
      ordered<{ view: PcbView; report: SyncReport }>("pcb_swap_footprint", { reference, footprint }),
    /** The schematic part behind a part on the board; null for board-only parts. */
    part: (reference: string) => ordered<PartView | null>("pcb_part", { reference }),
    /** Changes a placed part from the board editor, in the schematic and on the board. */
    editPart: (reference: string, edit: PartEdit) =>
      ordered<{ view: PcbView; report: SyncReport }>("pcb_edit_part", { reference, edit }),
    /** An SVG file as a filled graphic `width` nanometres wide, centred on the origin. */
    graphicFromSvg: (path: string, width: number) => invoke<Point[][][]>("pcb_graphic_from_svg", { path, width }),
    apply: (command: PcbCommand) =>
      ordered<{ view: PcbView; created: number[] }>("pcb_apply", { command }),
    undo: () => ordered<PcbView>("pcb_undo"),
    redo: () => ordered<PcbView>("pcb_redo"),
    sync: () => ordered<{ view: PcbView; report: SyncReport }>("pcb_sync"),
    drc: () => ordered<DrcViolation[]>("pcb_drc"),
    /** The check list before ordering; changes nothing. */
    readiness: () => ordered<ReadinessReport>("pcb_readiness"),
    /** What a manufacturer profile would change; changes nothing. */
    profilePreview: (id: string, builtin: boolean) => ordered<ProfilePlan>("pcb_profile_preview", { id, builtin }),
    /** Applies a manufacturer profile as one step that can be undone. */
    profileApply: (id: string, builtin: boolean) =>
      ordered<{ view: PcbView; created: number[] }>("pcb_profile_apply", { id, builtin }),
    /** The manufacturing files as the export would write them, read back. */
    gerberPreview: () => ordered<GerberPreview>("pcb_gerber_preview"),
    /** Writes the manufacturing files, on their own or packed into one archive. */
    export: (directory: string, pack: FabPackage) => ordered<FabExport>("pcb_export", { directory, package: pack }),
    // Not queued: cancelling must get through while the router runs.
    /** Up to five proposals of different strategies, the best first. */
    routeStart: () => invoke<RouteProposal[]>("pcb_route_start"),
    routeCancel: () => invoke<void>("pcb_route_cancel"),
    /** Takes over the proposal at `index` of the last run. */
    routeAccept: (index: number) => ordered<{ view: PcbView; created: number[] }>("pcb_route_accept", { index }),
    routeDiscard: () => ordered<void>("pcb_route_discard"),
    onRouteProgress: (handler: (done: number, total: number) => void) =>
      listen<{ done: number; total: number }>("router-progress", (event) =>
        handler(event.payload.done, event.payload.total),
      ),
  },

  prices: {
    setup: () => ordered<PriceSetup>("prices_setup"),
    configure: (settings: PriceSettings, secrets: Secrets) => ordered<PriceSetup>("prices_configure", { settings, secrets }),
    consent: (provider: string, agree: boolean) => ordered<PriceSetup>("prices_consent", { provider, agree }),
    /** The bill of materials with what is known; asks nobody. */
    bom: (boards: number) => ordered<BomView>("prices_bom", { boards }),
    /** Asks one provider, with consent. Not queued: it may take a while. */
    fetch: (provider: string, boards: number) => invoke<BomView>("prices_fetch", { provider, boards }),
  },

  profiles: {
    list: () => ordered<ProfileList>("profile_list"),
    saveOwn: (details: OwnProfileDetails) => ordered<ProfileList>("profile_save_own", { details }),
    import: (path: string) => ordered<ProfileList>("profile_import", { path }),
    export: (id: string, builtin: boolean, path: string) => ordered<void>("profile_export", { id, builtin, path }),
    remove: (id: string) => ordered<ProfileList>("profile_delete", { id }),
  },

  // Not queued: a long simulation must not hold up editing commands.
  sim: {
    prepare: (supplies: Record<string, string>) => invoke<SimPreparation>("sim_prepare", { supplies }),
    run: (supplies: Record<string, string>, analysis: AnalysisRequest) =>
      invoke<SimRun>("sim_run", { supplies, analysis }),
    saveText: (path: string, text: string) => invoke<void>("sim_save_text", { path, text }),
  },

  // Not queued: a long answer must not hold up editing commands, and stopping
  // must get through while it runs.
  ai: {
    settings: () => invoke<AiSettings>("ai_settings"),
    setProvider: (config: ProviderConfig | null) => invoke<AiSettings>("ai_set_provider", { config }),
    setKey: (key: string) => invoke<AiSettings>("ai_set_key", { key }),
    deleteKey: () => invoke<AiSettings>("ai_delete_key"),
    status: () => invoke<AiStatus>("ai_status"),
    analysis: () => ordered<AiAnalysis>("ai_analysis"),
    prepare: (ask: AiAsk) => ordered<AiPrepared>("ai_prepare", { ask }),
    send: (id: number, consent: Consent) => invoke<AiReply>("ai_send", { id, consent }),
    cancel: () => invoke<void>("ai_cancel"),
    apply: (indices: number[]) => ordered<{ dirty: boolean; skipped: { code: string; detail: string }[] }>("ai_apply", { indices }),
    discard: () => invoke<void>("ai_discard"),
    /** Translates a message of another program; needs the user's general consent. */
    translate: (text: string, language: string) => invoke<string>("ai_translate", { text, language }),
    onText: (handler: (id: number, text: string) => void) =>
      listen<{ id: number; text: string }>("ai-text", (event) => handler(event.payload.id, event.payload.text)),
  },

  // Not queued: transfers can take long, and local work must not wait for them.
  supportInfo: () => invoke<SupportInfo>("support_info"),
  /** Opens the Ko-fi page in the system browser. */
  openDonation: () => invoke<void>("open_donation"),
  /** Opens the download page of troniccad.de (German or English) in the system browser. */
  openDownloadPage: (language: string) => invoke<void>("open_download_page", { language }),
  thirdParty: {
    components: () => invoke<Component[]>("third_party_components"),
    notices: () => invoke<string>("third_party_notices"),
    ownLicense: () => invoke<string>("own_license"),
  },
  extensions: {
    list: () => invoke<ExtensionsOverview>("extensions_list"),
    trust: (id: string, shownFingerprint: string) => invoke<void>("extensions_trust", { id, shownFingerprint }),
    untrust: (id: string) => invoke<void>("extensions_untrust", { id }),
    run: (id: string) => invoke<RunResult>("extensions_run", { id }),
    openFolder: () => invoke<void>("extensions_open_folder"),
  },
  update: {
    status: () => invoke<UpdateStatus>("update_status"),
    onChanged: (handler: () => void) => listen("update-changed", () => handler()),
    setChannel: (channel: UpdateStatus["channel"]) => invoke<void>("update_set_channel", { channel }),
    setAutomatic: (automatic: boolean) => invoke<void>("update_set_automatic", { automatic }),
    check: () => invoke<void>("update_check"),
    download: () => invoke<void>("update_download"),
    install: () => invoke<void>("update_install"),
    confirm: () => invoke<void>("update_confirm"),
    rollback: () => invoke<void>("update_rollback"),
    openBackup: (path: string) => invoke<void>("update_open_backup", { path }),
  },
  cloud: {
    overview: () => invoke<{ targets: Target[]; device: string }>("cloud_overview"),
    setDevice: (device: string) => invoke<void>("cloud_set_device", { device }),
    addTarget: (name: string, kind: TargetKind, secret: string) =>
      invoke<Target[]>("cloud_add_target", { name, kind, secret }),
    account: (name: string, url: string, email: string, password: string, create: boolean, invitation: string | null) =>
      invoke<Target[]>("cloud_account", { name, url, email, password, create, invitation }),
    removeTarget: (target: string) => invoke<Target[]>("cloud_remove_target", { target }),
    links: () => invoke<LinkView[]>("cloud_links"),
    link: (target: string, request: { mode: Mode; auto: boolean; confirmed: boolean }) =>
      invoke<LinkView[]>("cloud_link", { target, request }),
    unlink: (target: string) => invoke<LinkView[]>("cloud_unlink", { target }),
    sync: (onlyAuto: boolean) => invoke<CloudSyncReport>("cloud_sync", { onlyAuto }),
    resolve: (target: string, head: string, choice: Choice) =>
      invoke<ResolveReport>("cloud_resolve", { target, head, choice }),
    versions: (target: string) => invoke<Version[]>("cloud_versions", { target }),
    compare: (target: string, commit: string) => invoke<Comparison>("cloud_compare", { target, commit }),
    restore: (target: string, commit: string) => invoke<ProjectView>("cloud_restore", { target, commit }),
  },

  team: {
    call: <T>(target: string, method: string, path: string, body: unknown) =>
      invoke<T>("team_call", { target, method, path, body }),
    clone: (target: string, repo: string, path: string) =>
      invoke<ProjectView>("team_clone", { target, repo, path }),
  },

  view3d: {
    scene: () => ordered<Scene>("view3d_scene"),
    /** Gives KiCad parts without a model the 3D model KiCad names for them. */
    loadKicadModels: () => ordered<{ scene: Scene; loaded: number; missing: string[] }>("view3d_load_kicad_models"),
    /** Writes the board and its parts as a STEP file. */
    exportStep: (path: string) => ordered<StepSummary>("pcb_export_step", { path }),
    importModel: (footprint: string, path: string, scale: number, zOffset: number) =>
      ordered<{ scene: Scene; warning: { code: string; params: Record<string, string> } | null }>("view3d_import_model", {
        footprint,
        path,
        scale,
        zOffset,
      }),
  },

  schematic: {
    footprints: () => invoke<FootprintEntry[]>("library_footprints"),
    packageChoices: (symbol: string) => invoke<PackageChoice[]>("library_package_choices", { symbol }),
    openDatasheet: (link: string) => invoke<void>("datasheet_open", { link }),
    view: (sheet: number) => ordered<SchematicView>("schematic_view", { sheet }),
    apply: (viewSheet: number, command: EditCommand) =>
      ordered<ApplyResult>("schematic_apply", { viewSheet, command }),
    undo: (sheet: number) => ordered<SchematicView>("schematic_undo", { sheet }),
    redo: (sheet: number) => ordered<SchematicView>("schematic_redo", { sheet }),
    erc: () => ordered<Violation[]>("schematic_erc"),
    netlist: () => ordered<{ text: string }>("schematic_netlist"),
    exportNetlist: (path: string) => ordered<void>("schematic_export_netlist", { path }),
    netOf: (sheet: number, element: number) =>
      ordered<NetHighlight | null>("schematic_net_of", { sheet, element }),
    library: () => invoke<SymbolDef[]>("library_list"),
    createPart: (sheet: number, spec: CustomPartSpec) =>
      ordered<SchematicView>("library_create_part", { sheet, spec }),
    importLibrary: (sheet: number, path: string) =>
      ordered<SchematicView>("library_import", { sheet, path }),
    exportLibrary: (path: string) => ordered<number>("library_export", { path }),
    /** The frame of a sheet as lines and texts, or null without a frame. */
    frame: (sheet: number, labels: Record<string, string>) => ordered<SheetFrame | null>("schematic_frame", { sheet, labels }),
    frameSettings: () => ordered<DrawingFrame | null>("schematic_frame_settings"),
  },

  /** Snippets: parts of a schematic kept as files in a folder (docs/specs/snippets.md). */
  snippets: {
    folder: () => invoke<SnippetFolder>("snippets_folder"),
    /** null goes back to the default folder in the documents. */
    setFolder: (path: string | null) => invoke<SnippetFolder>("snippets_set_folder", { path }),
    list: () => invoke<SnippetList>("snippets_list"),
    /** Keeps the clip as a new snippet; returns its file name. */
    save: (name: string, description: string, created: string, clip: Clip) =>
      ordered<string>("snippet_save", { name, description, created, clip }),
    rename: (file: string, name: string, description: string) =>
      invoke<string>("snippet_rename", { file, name, description }),
    remove: (file: string) => invoke<void>("snippet_delete", { file }),
    /** Places a snippet on a sheet, its top left corner at `delta`. */
    place: (file: string, sheet: number, delta: Point) => ordered<ApplyResult>("snippet_place", { file, sheet, delta }),
  },

  frame: {
    templates: () => invoke<TitleBlockTemplate[]>("frame_templates"),
    create: (format: PaperFormat) => invoke<DrawingFrame>("frame_new", { format }),
    preview: (frame: DrawingFrame, labels: Record<string, string>) => invoke<FrameDrawing>("frame_preview", { frame, labels }),
    loadLogo: (path: string) => invoke<Logo>("frame_logo_load", { path }),
    saveTemplate: (path: string, template: TitleBlockTemplate) => invoke<void>("frame_template_save", { path, template }),
    loadTemplate: (path: string) => invoke<TitleBlockTemplate>("frame_template_load", { path }),
    /** Values of the title block from the user's details (creator, department, owner, title). */
    profileValues: () => invoke<Record<string, string>>("frame_profile_values"),
    /** The frame new projects start with; null: none. */
    defaultFrame: () => invoke<DrawingFrame | null>("frame_default_get"),
    setDefaultFrame: (frame: DrawingFrame | null) => invoke<DrawingFrame | null>("frame_default_set", { frame }),
  },

  share: {
    settings: () => invoke<ShareSettings>("share_settings"),
    setSettings: (server: string, enabled: boolean) => invoke<ShareSettings>("share_set_settings", { server, enabled }),
    preview: (id: string, library: string, ownModel: boolean) => invoke<SharePreview>("share_preview", { id, library, ownModel }),
    submit: (request: ShareRequest) => invoke<SubmissionView[]>("share_submit", { request }),
    submissions: () => invoke<SubmissionView[]>("share_submissions"),
    refresh: () => invoke<SubmissionView[]>("share_refresh"),
    withdraw: (id: string) => invoke<SubmissionView[]>("share_withdraw", { id }),
  },

  /** Writes pages the interface drew as a PDF file; returns its size in bytes. */
  exportPdf: (path: string, document: PdfDocument) => invoke<number>("export_pdf", { path, document }),

  setWindowTitle: (title: string) => getCurrentWindow().setTitle(title),
  destroyWindow: () => getCurrentWindow().destroy(),
  /** Asks to close the window, which goes through the unsaved-work check. */
  closeWindow: () => getCurrentWindow().close(),
  /** Calls `shouldClose` on a close request; returning false keeps the window open. */
  onCloseRequested: (shouldClose: () => boolean) =>
    getCurrentWindow().onCloseRequested((event) => {
      if (!shouldClose()) event.preventDefault();
    }),
};
