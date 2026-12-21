import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import {
  AppInfo,
  ArchiveReport,
  AutosaveEvent,
  backend,
  isCommandError,
  ProjectView,
  RecentEntry,
  ImportResult,
  RecoveryEntry,
  RestoreReport,
  Settings,
} from "./api/backend";
import { AiPanel } from "./ai/AiPanel";
import { CloudPanel } from "./cloud/CloudPanel";
import { Menu, MenuBar } from "./components/MenuBar";
import { Module, ModuleRail } from "./components/ModuleRail";
import {
  AboutDialog,
  ConflictDialog,
  UpgradeDialog,
  ErrorDialog,
  ArchiveReportDialog,
  ImportReportDialog,
  NewProjectDialog,
  ProjectStart,
  RecoveryDialog,
  SwitchSaveDialog,
  UnsavedDialog,
} from "./components/dialogs";
import { SettingsPanel, SettingsSection } from "./settings/SettingsPanel";
import { DatasheetDialog } from "./library/DatasheetDialog";
import { LibraryCheckDialog } from "./library/LibraryCheckDialog";
import { LibraryUpdateDialog } from "./library/LibraryUpdateDialog";
import { SymbolEditorPanel } from "./designer/SymbolEditorPanel";
import { FootprintEditorPanel } from "./footprint/FootprintEditorPanel";
import { AssignPanel } from "./assign/AssignPanel";
import { Modal } from "./components/dialogs";
import { ReportDialog, ShownError } from "./report/ReportDialog";
import { errorMessage, formatDate } from "./components/format";
import { ProjectPanel } from "./components/ProjectPanel";
import { TeamPanel } from "./team/TeamPanel";
import { StartSidebar } from "./components/StartSidebar";
import { Toolbar, VersionBadge } from "./components/Toolbar";
import { WelcomePanel } from "./components/WelcomePanel";
import languages, { matchLanguage } from "./i18n";
import { PcbEditor } from "./pcb/PcbEditor";
import { SchematicEditor, SchematicRequest } from "./schematic/SchematicEditor";
import { SnippetManager } from "./schematic/Snippets";
import { SimulationPanel } from "./simulation/SimulationPanel";
import { View3D } from "./view3d/View3D";
import { UpdateStatus } from "./update/UpdatePanel";
import { DISCLAIMER_VERSION, DisclaimerDialog } from "./help/Disclaimer";
import { HelpPanel, HelpSection } from "./help/HelpPanel";
import { ExtensionsPanel } from "./extensions/ExtensionsPanel";
import { moduleSwitcher } from "./moduleSwitch";
import { ReadinessDialog } from "./readiness/ReadinessDialog";
import { GerberViewer } from "./gerber/GerberViewer";
import { BomDialog } from "./prices/BomDialog";
import { MigrationDialog, migrationSkipped, skipMigration } from "./migration/MigrationDialog";
import type { FocusRequest, FocusTarget, ReadinessReport } from "./readiness/types";

type Dialog =
  | { kind: "new"; start?: ProjectStart }
  | { kind: "unsaved"; proceed: () => void | Promise<void> }
  | { kind: "switch"; next: Module }
  | { kind: "conflict"; path: string }
  | { kind: "upgrade"; path: string; from: string; to: string }
  | { kind: "recovery"; entries: RecoveryEntry[] }
  | { kind: "about" }
  | { kind: "snippets" }
  | { kind: "readiness"; report: ReadinessReport }
  | { kind: "gerber" }
  | { kind: "bom" }
  | { kind: "import"; result: ImportResult }
  | { kind: "archived"; report: ArchiveReport }
  | { kind: "restored"; report: RestoreReport }
  | { kind: "error"; error: unknown }
  | { kind: "report" }
  | { kind: "migration" }
  | { kind: "libraryCheck" }
  | { kind: "datasheets" }
  | { kind: "libraryUpdate" }
  | { kind: "migrationHint"; count: number; path: string };

const AUTO_SYNC_MS = 60_000;

/** Modules in which a project is edited; leaving one may save first. */
const EDITING: ReadonlySet<Module> = new Set(["schematic", "pcb", "view3d", "ai"]);

/** The editors listen for these keys; the Edit menu sends them. */
const EDIT_KEYS: Record<string, KeyboardEventInit> = {
  undo: { key: "z", ctrlKey: true },
  redo: { key: "y", ctrlKey: true },
  cut: { key: "x", ctrlKey: true },
  copy: { key: "c", ctrlKey: true },
  paste: { key: "v", ctrlKey: true },
  selectAll: { key: "a", ctrlKey: true },
  rotate: { key: "r" },
  delete: { key: "Delete" },
};

function applyTheme(theme: Settings["theme"]) {
  const dark = theme === "dark" || (theme === "system" && !window.matchMedia?.("(prefers-color-scheme: light)").matches);
  document.documentElement.dataset.theme = dark ? "dark" : "light";
}

type StatusKey = "ready" | "saved" | "created" | "opened" | "recovered" | "upgraded";

export default function App() {
  const [update, setUpdate] = useState<UpdateStatus | null>(null);
  const [newLibrary, setNewLibrary] = useState(false);
  const { t, i18n } = useTranslation();
  const [project, setProject] = useState<ProjectView | null>(null);
  const [recent, setRecent] = useState<RecentEntry[]>([]);
  const [info, setInfo] = useState<AppInfo | null>(null);
  const [dialog, setDialog] = useState<Dialog | null>(null);
  // Counts the menu's requests to export manufacturing files.
  const [exportRequest, setExportRequest] = useState(0);
  const [graphicRequest, setGraphicRequest] = useState(0);
  // Frame dialog, PDF or printing of the schematic, from the file menu.
  const [schematicRequest, setSchematicRequest] = useState<SchematicRequest | null>(null);
  // Selected elements in the schematic editor, for the snippet entries.
  const [schematicSelected, setSchematicSelected] = useState(0);
  const requestSeq = useRef(0);
  const requestDone = useCallback(() => setSchematicRequest(null), []);
  const [stepRequested, setStepRequested] = useState(false);
  const stepHandled = useCallback(() => setStepRequested(false), []);
  // A place the check list asked to show, in the schematic or on the board.
  const [focus, setFocus] = useState<FocusRequest | null>(null);
  const [status, setStatus] = useState<StatusKey>("ready");
  const [module, setModule] = useState<Module>("project");
  const [settings, setSettings] = useState<Settings | null>(null);
  const [settingsSection, setSettingsSection] = useState<SettingsSection>("general");
  const [helpSection, setHelpSection] = useState<HelpSection>("handbook");
  // Opening a page from the menu again shows the chosen section anew.
  const [pageKey, setPageKey] = useState(0);
  const [autosave, setAutosave] = useState<AutosaveEvent | null>(null);
  const [metadataInvalid, setMetadataInvalid] = useState(false);
  // Identifies one opened document. The project id cannot do this: copies made
  // with "save as" share it, and the same file can be reopened with new content.
  const [documentKey, setDocumentKey] = useState(0);

  // The last error messages of this session, offered to "Fehler melden"; kept only in memory.
  // showError stays the same function: effects that set the language depend on it.
  const shownErrors = useRef<ShownError[]>([]);
  const translate = useRef(t);
  translate.current = t;
  const showError = useCallback((error: unknown) => {
    const code = isCommandError(error) ? error.code : "unknown";
    shownErrors.current = [...shownErrors.current, { code, message: errorMessage(translate.current, error) }].slice(-5);
    setDialog({ kind: "error", error });
  }, []);
  const closeDialog = useCallback(() => setDialog(null), []);

  const refreshRecent = useCallback(async () => {
    try {
      setRecent(await backend.recentProjects());
    } catch (error) {
      showError(error);
    }
  }, [showError]);

  const loadUpdate = useCallback(() => {
    backend.update.status().then(setUpdate).catch(() => setUpdate(null));
    backend.libraryDownload
      .status()
      .then((view) => setNewLibrary(view.available !== null && view.available.needsApp === null))
      .catch(() => setNewLibrary(false));
  }, []);

  // Tells a program that was just installed, and is waited for, that it works.
  useEffect(() => {
    backend.update.confirm().catch(() => undefined);
    loadUpdate();
    let stop: (() => void) | undefined;
    void backend.update.onChanged(loadUpdate).then((unlisten) => {
      stop = unlisten;
    });
    return () => stop?.();
  }, [loadUpdate]);

  useEffect(() => {
    backend.appInfo().then(setInfo).catch(showError);
    backend
      .getLanguage()
      .then((stored) => {
        if (stored) void languages.changeLanguage(matchLanguage(stored));
      })
      .catch(showError);
    void refreshRecent();
    backend
      .recoveryList()
      .then((entries) => {
        if (entries.length) setDialog({ kind: "recovery", entries });
      })
      .catch(showError);
    // Once, at the start. Not with the hook's `i18n`, which is a new object after
    // every change of language: this would read the old one back over it.
  }, [refreshRecent, showError]);

  const loadSettings = useCallback(() => {
    backend.settings().then(setSettings).catch(showError);
  }, [showError]);
  useEffect(loadSettings, [loadSettings]);

  // The appearance follows the setting, and with "system" the system as it changes.
  const toolLabels = settings?.toolLabels ?? "icons";
  useEffect(() => {
    document.documentElement.dataset.toolLabels = toolLabels;
  }, [toolLabels]);
  const theme = settings?.theme ?? "system";
  useEffect(() => {
    applyTheme(theme);
    const query = window.matchMedia?.("(prefers-color-scheme: light)");
    const follow = () => applyTheme(theme);
    query?.addEventListener("change", follow);
    return () => query?.removeEventListener("change", follow);
  }, [theme]);

  useEffect(() => {
    const pending = backend.onAutosave(setAutosave);
    return () => {
      void pending.then((unlisten) => unlisten());
    };
  }, []);

  const adopt = useCallback(
    (view: ProjectView, nextStatus: StatusKey) => {
      setProject(view);
      setMetadataInvalid(false);
      setStatus(nextStatus);
      setAutosave(null);
      if (nextStatus !== "saved") setDocumentKey((key) => key + 1);
      void refreshRecent();
    },
    [refreshRecent],
  );

  const projectRef = useRef(project);
  projectRef.current = project;

  /** Adopts a project the user opened or created: from the start page it shows its data. */
  const enter = useCallback(
    (view: ProjectView, nextStatus: StatusKey) => {
      adopt(view, nextStatus);
      setModule((current) => (current === "project" ? "details" : current));
    },
    [adopt],
  );

  /** Runs `action`, first asking what to do with unsaved changes. */
  const guarded = useCallback((action: () => void | Promise<void>) => {
    if (projectRef.current?.dirty) setDialog({ kind: "unsaved", proceed: action });
    else void action();
  }, []);

  const save = useCallback(
    async (overwrite = false): Promise<boolean> => {
      try {
        adopt(await backend.saveProject(overwrite), "saved");
        return true;
      } catch (error) {
        if (isCommandError(error) && error.code === "project.conflict") {
          setDialog({ kind: "conflict", path: error.params.path ?? "" });
        } else {
          showError(error);
        }
        return false;
      }
    },
    [adopt, showError],
  );

  const saveAs = useCallback(async () => {
    try {
      const path = await backend.pickSavePath(t("fileFilter.project"), projectRef.current?.path);
      if (path) adopt(await backend.saveProjectAs(path), "saved");
    } catch (error) {
      showError(error);
    }
  }, [adopt, showError, t]);

  const openPath = useCallback(
    async (path: string, upgrade = false) => {
      try {
        const opened = await backend.openProject(path, upgrade);
        enter(opened, opened.upgraded?.saved ? "upgraded" : "opened");
        if (opened.recovery) setDialog({ kind: "recovery", entries: [opened.recovery] });
        else if (!migrationSkipped(opened.path)) {
          // Older projects: offer the move to the library; nothing changes without consent.
          const count = await backend.migration.count().catch(() => 0);
          if (count > 0) setDialog({ kind: "migrationHint", count, path: opened.path });
        }
      } catch (error) {
        // A project of an older version opens only once the user agreed to save it anew.
        if (isCommandError(error) && error.code === "project.upgradeNeeded") {
          setDialog({ kind: "upgrade", path, from: error.params.from ?? "", to: error.params.to ?? "" });
        } else {
          showError(error);
        }
      }
    },
    [enter, showError],
  );

  const openProject = useCallback(() => {
    guarded(async () => {
      try {
        const path = await backend.pickOpenPath(t("fileFilter.project"));
        if (path) await openPath(path);
      } catch (error) {
        showError(error);
      }
    });
  }, [guarded, openPath, showError, t]);

  const newProject = useCallback(
    (start?: ProjectStart) => guarded(() => setDialog({ kind: "new", start })),
    [guarded],
  );

  // A KiCad project, its schematic and board, becomes a new project in the projects folder.
  const importKicad = useCallback(() => {
    guarded(async () => {
      try {
        const schematic = await backend.pickOpenFile(t("fileFilter.kicad"), ["kicad_pro", "kicad_sch"]);
        if (!schematic) return;
        const location = settings?.projectsDirectory ?? (await backend.pickDirectory());
        if (!location) return;
        const result = await backend.importKicad(location, schematic, settings?.ownFolder ?? true);
        enter(result.project, "created");
        setDialog({ kind: "import", result });
      } catch (error) {
        showError(error);
      }
    });
  }, [enter, guarded, settings, showError, t]);

  // A schematic and a board exported from EasyEDA Standard, or one of them, become a new project.
  const importEasyeda = useCallback(() => {
    guarded(async () => {
      try {
        const files = await backend.pickOpenFiles(t("fileFilter.easyeda"), ["json"]);
        if (!files) return;
        const location = settings?.projectsDirectory ?? (await backend.pickDirectory());
        if (!location) return;
        const result = await backend.importEasyeda(location, files, settings?.ownFolder ?? true);
        enter(result.project, "created");
        setDialog({ kind: "import", result });
      } catch (error) {
        showError(error);
      }
    });
  }, [enter, guarded, settings, showError, t]);

  // The project as it is now, with the files it links to, in one ZIP file.
  const archiveProject = useCallback(async () => {
    const current = projectRef.current;
    if (!current) return;
    try {
      const folder = current.path.replace(/[\\/][^\\/]*$/, "");
      const today = new Date().toISOString().slice(0, 10);
      const suggested = `${folder}${folder.includes("\\") ? "\\" : "/"}${current.name} ${today}.zip`;
      const path = await backend.pickSaveFile(t("fileFilter.archive"), "zip", suggested);
      if (!path) return;
      setDialog({ kind: "archived", report: await backend.archiveProject(path) });
    } catch (error) {
      showError(error);
    }
  }, [showError, t]);

  // An archive becomes a project again in a folder of its own.
  const restoreArchive = useCallback(() => {
    guarded(async () => {
      try {
        const archive = await backend.pickOpenFile(t("fileFilter.archive"), ["zip"]);
        if (!archive) return;
        const location = settings?.projectsDirectory ?? (await backend.pickDirectory());
        if (!location) return;
        const report = await backend.restoreArchive(archive, location);
        enter(report.project, "opened");
        setDialog({ kind: "restored", report });
      } catch (error) {
        showError(error);
      }
    });
  }, [enter, guarded, settings, showError, t]);

  const closeProject = useCallback(() => {
    guarded(async () => {
      try {
        await backend.closeProject();
        setProject(null);
        setAutosave(null);
        setModule("project");
        setMetadataInvalid(false);
        setStatus("ready");
      } catch (error) {
        showError(error);
      }
    });
  }, [guarded, showError]);

  const onSchematicDirty = useCallback((dirty: boolean) => {
    setProject((current) => (current && current.dirty !== dirty ? { ...current, dirty } : current));
  }, []);

  const changeLanguage = useCallback(
    (language: string) => {
      void i18n.changeLanguage(language);
      backend.setLanguage(language).catch(showError);
    },
    [i18n, showError],
  );

  // Automatic sync of links that ask for it: after saving and now and then. Only
  // saved states travel, and a project with unsaved changes is left alone.
  const [cloudStatus, setCloudStatus] = useState<"offline" | "conflict" | null>(null);
  const modifiedAt = project?.modifiedAt;
  const hasProject = project !== null;
  useEffect(() => {
    if (!hasProject) {
      setCloudStatus(null);
      return;
    }
    let active = true;
    const run = () => {
      if (projectRef.current?.dirty) return;
      backend.cloud
        .sync(true)
        .then((report) => {
          if (!active) return;
          if (report.project) adopt(report.project, "opened");
          const conflict = report.results.some((result) => result.outcome?.kind === "conflict");
          const offline = report.results.some((result) => result.error?.code === "storage.unreachable");
          setCloudStatus(conflict ? "conflict" : offline ? "offline" : null);
        })
        .catch(() => undefined);
    };
    run();
    const timer = window.setInterval(run, AUTO_SYNC_MS);
    return () => {
      active = false;
      window.clearInterval(timer);
    };
  }, [hasProject, modifiedAt, adopt]);

  // The menu's handler, for shortcuts defined before it.
  const menuCommand = useRef<(id: string) => void>(() => undefined);
  // Keyboard shortcuts.
  const canSave = project !== null && !metadataInvalid;
  useEffect(() => {
    const onKey = (event: KeyboardEvent) => {
      if (!(event.ctrlKey || event.metaKey) || dialog) return;
      const key = event.key.toLowerCase();
      if (key === "n") newProject();
      else if (key === "o") openProject();
      else if (key === "s" && canSave) {
        if (event.shiftKey) void saveAs();
        else void save();
      } else if (key === "p" && project) {
        // The program's own printing, with the drawing frame, not the window's.
        menuCommand.current("print");
      } else return;
      event.preventDefault();
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [canSave, dialog, newProject, openProject, save, saveAs, project]);

  // Window title.
  useEffect(() => {
    const title = project ? `${project.dirty ? "• " : ""}${project.name} – TronicCAD` : "TronicCAD";
    backend.setWindowTitle(title).catch(() => undefined);
  }, [project]);

  // Unsaved work must survive closing the window.
  useEffect(() => {
    const pending = backend.onCloseRequested(() => {
      if (!projectRef.current?.dirty) return true;
      setDialog({
        kind: "unsaved",
        proceed: async () => {
          // Closing the project removes its snapshot: the user chose to leave.
          try {
            await backend.closeProject();
          } finally {
            await backend.destroyWindow();
          }
        },
      });
      return false;
    });
    return () => {
      void pending.then((unlisten) => unlisten());
    };
  }, []);

  // Leaving an editor with unsaved changes saves, asks or does nothing, as set.
  const moduleRef = useRef(module);
  moduleRef.current = module;
  const switchHost = useRef({ canSave, save, mode: settings?.saveOnSwitch ?? "auto" });
  switchHost.current = { canSave, save, mode: settings?.saveOnSwitch ?? "auto" };
  const switchModule = useMemo(
    () =>
      moduleSwitcher<Module>({
        current: () => moduleRef.current,
        leavesUnsavedEditor: () => Boolean(projectRef.current?.dirty) && EDITING.has(moduleRef.current),
        mode: () => switchHost.current.mode,
        canSave: () => switchHost.current.canSave,
        save: () => switchHost.current.save(),
        show: setModule,
        ask: (next) => setDialog({ kind: "switch", next }),
      }),
    [],
  );
  // The footprint assignment holds changes not yet in the schematic: leaving asks first.
  const leaveGuard = useRef(false);
  const [leaveTo, setLeaveTo] = useState<Module | null>(null);
  const setAssignPending = useCallback((pending: boolean) => {
    leaveGuard.current = pending;
  }, []);
  const selectModule = useCallback(
    (next: Module) => {
      if (leaveGuard.current && next !== moduleRef.current) setLeaveTo(next);
      else switchModule(next);
    },
    [switchModule],
  );
  // A footprint the symbol editor asks the footprint editor to open, or a
  // part of the project to edit as one's own (`adopt`: the project then moves onto the copy).
  const [footprintStart, setFootprintStart] = useState<{ id: string | null; adopt: string | null; key: number }>({ id: null, adopt: null, key: 0 });
  const [symbolStart, setSymbolStart] = useState<{ id: string | null; adopt: string | null; key: number }>({ id: null, adopt: null, key: 0 });
  const editOwn = useCallback(
    (kind: "symbol" | "footprint", id: string) => {
      if (kind === "symbol") {
        setSymbolStart((current) => ({ id, adopt: id, key: current.key + 1 }));
        selectModule("designer");
      } else {
        setFootprintStart((current) => ({ id, adopt: id, key: current.key + 1 }));
        selectModule("footprint");
      }
    },
    [selectModule],
  );

  const openSettings = useCallback(
    (section: SettingsSection) => {
      setSettingsSection(section);
      setPageKey((key) => key + 1);
      selectModule("settings");
    },
    [selectModule],
  );
  const openHelp = useCallback(
    (section: HelpSection) => {
      setHelpSection(section);
      setPageKey((key) => key + 1);
      selectModule("help");
    },
    [selectModule],
  );

  const editing = project !== null && (module === "schematic" || module === "pcb");
  const inSchematic = project !== null && module === "schematic";
  const inPcb = project !== null && module === "pcb";
  const key = (rest: string) => `${t("keys.ctrl")}+${rest}`;
  const menus: Menu[] = [
    {
      id: "file",
      label: t("menu.file"),
      items: [
        { id: "new", label: t("toolbar.new"), shortcut: key("N") },
        { id: "open", label: t("toolbar.open"), shortcut: key("O") },
        { id: "importKicad", label: t("menu.importKicad") },
        { id: "importEasyeda", label: t("menu.importEasyeda") },
        null,
        { id: "archive", label: t("menu.archive"), disabled: !project },
        { id: "restoreArchive", label: t("menu.restoreArchive") },
        null,
        { id: "save", label: t("toolbar.save"), shortcut: key("S"), disabled: !canSave },
        { id: "saveAs", label: t("toolbar.saveAs"), shortcut: key("Shift+S"), disabled: !canSave },
        { id: "close", label: t("toolbar.close"), disabled: !project },
        null,
        { id: "projectDetails", label: t("menu.projectDetails"), disabled: !project },
        { id: "pdf", label: t("menu.pdf"), disabled: !project },
        { id: "print", label: t("menu.print"), shortcut: key("P"), disabled: !project },
        null,
        { id: "quit", label: t("menu.quit") },
      ],
    },
    {
      id: "edit",
      label: t("menu.edit"),
      items: [
        { id: "undo", label: t("menu.undo"), shortcut: key("Z"), disabled: !editing },
        { id: "redo", label: t("menu.redo"), shortcut: key("Y"), disabled: !editing },
        null,
        { id: "cut", label: t("menu.cut"), shortcut: key("X"), disabled: !inSchematic },
        { id: "copy", label: t("menu.copy"), shortcut: key("C"), disabled: !inSchematic },
        { id: "paste", label: t("menu.paste"), shortcut: key("V"), disabled: !inSchematic },
        { id: "selectAll", label: t("menu.selectAll"), shortcut: key("A"), disabled: !inSchematic },
        null,
        { id: "rotate", label: t("menu.rotate"), shortcut: "R", disabled: !editing },
        { id: "delete", label: t("menu.delete"), shortcut: t("keys.delete"), disabled: !editing },
        // Only on the board: an SVG graphic on the silkscreen.
        ...(inPcb ? [null, { id: "insertGraphic", label: t("menu.insertGraphic") }] : []),
        ...(inSchematic
          ? [
              null,
              { id: "snippetSave", label: t("menu.snippetSave"), disabled: schematicSelected === 0 },
              { id: "snippetInsert", label: t("menu.snippetInsert") },
            ]
          : []),
      ],
    },
    {
      id: "tools",
      label: t("menu.tools"),
      items: [
        { id: "module:schematic", label: t("modules.schematic"), disabled: !project },
        { id: "module:assign", label: t("modules.assign"), disabled: !project },
        { id: "module:pcb", label: t("modules.pcb"), disabled: !project },
        { id: "module:view3d", label: t("modules.view3d"), disabled: !project },
        { id: "module:simulation", label: t("modules.simulation"), disabled: !project },
        { id: "module:ai", label: t("modules.ai"), disabled: !project },
        null,
        { id: "readiness", label: t("menu.readiness"), disabled: !project },
        { id: "gerber", label: t("menu.gerber"), disabled: !project },
        { id: "fabExport", label: t("menu.fabExport"), disabled: !project },
        { id: "stepExport", label: t("menu.stepExport"), disabled: !project },
        { id: "bom", label: t("menu.bom"), disabled: !project },
        null,
        { id: "module:designer", label: t("menu.designer") },
        { id: "module:footprint", label: t("menu.footprintEditor") },
        { id: "frame", label: t("menu.frame"), disabled: !project },
        { id: "migration", label: t("menu.migration"), disabled: !project },
        { id: "libraryUpdate", label: t("menu.libraryUpdate"), disabled: !project },
        { id: "libraryCheck", label: t("menu.libraryCheck") },
        { id: "datasheets", label: t("menu.datasheets") },
        { id: "snippets", label: t("menu.snippets") },
        { id: "module:extensions", label: t("modules.extensions") },
        { id: "settings", label: t("menu.settings") },
      ],
    },
    {
      id: "help",
      label: t("menu.help"),
      items: [
        { id: "handbook", label: t("menu.handbook"), shortcut: "F1" },
        { id: "shortcuts", label: t("help.shortcuts.title") },
        null,
        { id: "updates", label: t("menu.updates") },
        null,
        { id: "licenses", label: t("menu.licenses") },
        { id: "disclaimer", label: t("help.disclaimer") },
        { id: "support", label: t("help.support") },
        { id: "donate", label: t("donate.label") },
        { id: "about", label: t("menu.about") },
      ],
    },
  ];

  const showReadiness = () => {
    backend.pcb
      .readiness()
      .then((report) => setDialog({ kind: "readiness", report }))
      .catch(showError);
  };

  const jumpTo = (target: FocusTarget) => {
    setDialog(null);
    setFocus((last) => ({ target, seq: (last?.seq ?? 0) + 1 }));
    selectModule(target.view === "board" ? "pcb" : "schematic");
  };

  const donate = () => {
    backend.openDonation().catch(showError);
  };

  // The version at the top right, or the update waiting for this installation.
  const shownVersion = update?.version ?? info?.version ?? null;
  const badge: VersionBadge | null = shownVersion
    ? {
        version: shownVersion,
        update: update?.available
          ? { state: "install", version: update.available.version, security: update.available.kind === "security" }
          : update?.notice
            ? { state: "notice", version: update.notice.version, security: update.notice.kind === "security" }
            : null,
      }
    : null;
  const onBadge = () => {
    if (update?.available) openSettings("updates");
    else backend.openDownloadPage(i18n.language).catch(showError);
  };

  const onMenu = (id: string) => {
    if (id.startsWith("module:")) selectModule(id.slice("module:".length) as Module);
    else if (id in EDIT_KEYS) window.dispatchEvent(new KeyboardEvent("keydown", { ...EDIT_KEYS[id], bubbles: true }));
    else if (id === "new") newProject();
    else if (id === "open") openProject();
    else if (id === "save") void save();
    else if (id === "saveAs") void saveAs();
    else if (id === "close") closeProject();
    else if (id === "projectDetails") selectModule("details");
    else if (id === "insertGraphic") setGraphicRequest((seq) => seq + 1);
    else if (id === "snippets") setDialog({ kind: "snippets" });
    else if (id === "frame" || id === "pdf" || id === "print" || id === "snippetSave" || id === "snippetInsert") {
      selectModule("schematic");
      requestSeq.current += 1;
      setSchematicRequest({ kind: id, seq: requestSeq.current });
    }
    else if (id === "quit") void backend.closeWindow();
    else if (id === "importKicad") importKicad();
    else if (id === "importEasyeda") importEasyeda();
    else if (id === "archive") void archiveProject();
    else if (id === "readiness") showReadiness();
    else if (id === "gerber") setDialog({ kind: "gerber" });
    else if (id === "bom") setDialog({ kind: "bom" });
    else if (id === "migration") setDialog({ kind: "migration" });
    else if (id === "libraryUpdate") setDialog({ kind: "libraryUpdate" });
    else if (id === "libraryCheck") setDialog({ kind: "libraryCheck" });
    else if (id === "datasheets") setDialog({ kind: "datasheets" });
    else if (id === "stepExport") {
      selectModule("view3d");
      setStepRequested(true);
    } else if (id === "fabExport") {
      selectModule("pcb");
      setExportRequest((count) => count + 1);
    }
    else if (id === "restoreArchive") restoreArchive();
    else if (id === "settings") openSettings("general");
    else if (id === "updates") openSettings("updates");
    else if (id === "handbook") openHelp("handbook");
    else if (id === "shortcuts") openHelp("shortcuts");
    else if (id === "licenses") openHelp("third-party");
    else if (id === "disclaimer") openHelp("disclaimer");
    else if (id === "support") openHelp("support");
    else if (id === "donate") donate();
    else if (id === "about") setDialog({ kind: "about" });
  };

  menuCommand.current = onMenu;

  // F1 opens the handbook.
  useEffect(() => {
    const onKey = (event: KeyboardEvent) => {
      if (event.key !== "F1" || dialog) return;
      event.preventDefault();
      openHelp("handbook");
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [dialog, openHelp]);

  const statusText = !project
    ? t("status.noProject")
    : project.dirty
      ? t("status.unsaved")
      : t(`status.${status}`);

  return (
    <div className="app" data-settings-loaded={settings ? "true" : undefined}>
      <Toolbar
        menu={<MenuBar menus={menus} label={t("menu.label")} onCommand={onMenu} />}
        hasProject={project !== null}
        canSave={canSave}
        unsaved={project?.dirty ?? false}
        onNew={newProject}
        onOpen={openProject}
        onSave={() => void save()}
        onSaveAs={() => void saveAs()}
        onClose={closeProject}
        language={i18n.language}
        onLanguage={changeLanguage}
        onDonate={donate}
        badge={badge}
        onBadge={onBadge}
        projectName={project?.name ?? null}
        onHelp={() => onMenu("handbook")}
        onSettings={() => onMenu("settings")}
        onReport={() => setDialog({ kind: "report" })}
      />
      {/* "Projekte" is the start page, with a project open too; the blue side bar only without one. */}
      <div className={module === "project" && !project ? "workspace workspace-start" : "workspace"}>
        {module === "project" && !project ? (
          <StartSidebar onCommand={onMenu} />
        ) : (
          <ModuleRail active={module} hasProject={project !== null} onSelect={selectModule} />
        )}
        <main className={(project && module !== "project" && module !== "details") || module === "settings" || module === "designer" || module === "footprint" || module === "extensions" || module === "help" ? "content content-flush" : "content"}>
          {module === "designer" ? (
            <SymbolEditorPanel
              key={symbolStart.key}
              start={symbolStart.id}
              adopt={project ? symbolStart.adopt : null}
              onSaved={() => undefined}
              onAdopted={() => onSchematicDirty(true)}
              onOpenFootprintEditor={(id) => {
                setFootprintStart((current) => ({ id, adopt: null, key: current.key + 1 }));
                selectModule("footprint");
              }}
            />
          ) : module === "footprint" ? (
            <FootprintEditorPanel
              key={footprintStart.key}
              start={footprintStart.id}
              adopt={project ? footprintStart.adopt : null}
              onSaved={() => undefined}
              onAdopted={() => onSchematicDirty(true)}
            />
          ) : project && module === "assign" ? (
            <AssignPanel
              key={documentKey}
              onApplied={() => onSchematicDirty(true)}
              onPending={setAssignPending}
              onError={showError}
              onEditOwn={(id) => editOwn("footprint", id)}
            />
          ) : module === "extensions" ? (
            <ExtensionsPanel hasProject={project !== null} />
          ) : module === "help" ? (
            <HelpPanel key={`${i18n.language}-${pageKey}`} section={helpSection} />
          ) : module === "settings" ? (
            settings && (
              <SettingsPanel
                key={pageKey}
                settings={settings}
                section={settingsSection}
                language={i18n.language}
                onLanguage={changeLanguage}
                onChanged={loadSettings}
                onUpdateChanged={loadUpdate}
              />
            )
          ) : project && module === "team" ? (
            <TeamPanel
              key={documentKey}
              project={project}
              onProject={(view) => adopt(view, "opened")}
              guarded={guarded}
              onOpenSettings={() => openSettings("team")}
            />
          ) : project && module === "cloud" ? (
            <CloudPanel
              project={project}
              onProject={(view) => adopt(view, "opened")}
              onError={showError}
              onOpenSettings={() => openSettings("cloud")}
            />
          ) : project && module === "ai" ? (
            <AiPanel key={documentKey} onDirty={onSchematicDirty} onError={showError} onOpenSettings={() => openSettings("ai")} />
          ) : project && module === "view3d" ? (
            <View3D key={documentKey} onDirty={onSchematicDirty} onError={showError} stepRequested={stepRequested} onStepHandled={stepHandled} />
          ) : project && module === "simulation" ? (
            <SimulationPanel key={documentKey} onError={showError} />
          ) : project && module === "pcb" ? (
            <PcbEditor
              key={documentKey}
              active={dialog === null}
              onDirty={onSchematicDirty}
              onError={showError}
              exportRequest={exportRequest}
              graphicRequest={graphicRequest}
              focus={focus}
              onJump={jumpTo}
              display={settings?.pcb}
              onSettingsChanged={loadSettings}
              onEditOwn={(id) => editOwn("footprint", id)}
            />
          ) : project && module === "schematic" ? (
            <SchematicEditor
              key={documentKey}
              active={dialog === null}
              onDirty={onSchematicDirty}
              onError={showError}
              focus={focus}
              request={schematicRequest}
              onRequestDone={requestDone}
              onSelectionCount={setSchematicSelected}
              projectName={project?.name}
              display={settings?.schematic}
              onEditOwn={editOwn}
            />
          ) : project && module === "details" ? (
            <ProjectPanel
              key={documentKey}
              project={project}
              onChanged={setProject}
              onValidity={(valid) => setMetadataInvalid(!valid)}
              onOpenSchematic={() => selectModule("schematic")}
              onEditFrame={() => onMenu("frame")}
            />
          ) : (
            <WelcomePanel
              recent={recent}
              onNew={() => newProject()}
              onStart={newProject}
              onOpen={openProject}
              onOpenRecent={(path) => guarded(() => openPath(path))}
              onRemoveRecent={(path) => {
                backend.removeRecent(path).then(refreshRecent).catch(showError);
              }}
              onImportKicad={importKicad}
              onImportEasyeda={importEasyeda}
            />
          )}
        </main>
      </div>
      <footer className="statusbar">
        <span role="status" className={project ? (project.dirty ? "status-dirty" : "status-saved") : undefined}>
          {statusText}
        </span>
        <span className="statusbar-path" title={project?.path}>
          {project?.path}
        </span>
        {project && autosave?.savedAt && (
          <span>{t("status.autosaved", { time: formatDate(autosave.savedAt, i18n.language) })}</span>
        )}
        {project && autosave?.error && (
          <span className="status-warning">
            {t("status.autosaveFailed", { detail: errorMessage(t, autosave.error) })}
          </span>
        )}
        {update?.available && (
          <button
            type="button"
            className={`status-link${update.available.kind === "security" ? " status-warning" : ""}`}
            onClick={() => openSettings("updates")}
          >
            {t(update.available.kind === "security" ? "update.statusSecurity" : "update.statusFeature", {
              version: update.available.version,
            })}
          </button>
        )}
        {newLibrary && (
          <button type="button" className="status-link" onClick={() => openSettings("libraries")}>
            {t("libraryDownload.statusline")}
          </button>
        )}
        {cloudStatus && <span className="status-warning">{t(`cloud.status.${cloudStatus}`)}</span>}
        {info && !info.autosaveAvailable && (
          <span className="status-warning">{t("app.autosaveUnavailable")}</span>
        )}
        {info && !info.settingsPersistent && (
          <span className="status-warning">{t("app.settingsVolatile")}</span>
        )}
        {info && (
          <span data-testid="build-label">
            {info.beta
              ? t("app.betaBuild", { label: info.beta, version: info.version })
              : t(info.release ? "app.releaseBuild" : "app.devBuild", { version: info.version })}
          </span>
        )}
      </footer>

      {dialog?.kind === "new" && (
        <NewProjectDialog
          location={settings?.projectsDirectory ?? null}
          ownFolder={settings?.ownFolder ?? true}
          start={dialog.start}
          onCancel={() => setDialog(null)}
          onCreate={async (location, name, description, ownFolder, outline, example) => {
            // Board size and example circuit are part of the new project, not undoable steps.
            enter(await backend.createProject(location, name, description, ownFolder, outline, example), "created");
            setDialog(null);
          }}
        />
      )}
      {dialog?.kind === "unsaved" && project && (
        <UnsavedDialog
          name={project.name}
          canSave={canSave}
          onCancel={() => setDialog(null)}
          onDiscard={() => {
            const { proceed } = dialog;
            setDialog(null);
            void proceed();
          }}
          onSave={async () => {
            const { proceed } = dialog;
            setDialog(null);
            // After a failed save a conflict or error dialog is showing and
            // the pending action is dropped, so no work can get lost.
            if (await save()) await proceed();
          }}
        />
      )}
      {leaveTo && (
        <Modal title={t("assign.leave.title")} onEscape={() => setLeaveTo(null)}>
          <p>{t("assign.leave.text")}</p>
          <div className="modal-actions">
            <button type="button" onClick={() => setLeaveTo(null)}>
              {t("common.cancel")}
            </button>
            <button
              type="button"
              className="primary"
              onClick={() => {
                const next = leaveTo;
                setLeaveTo(null);
                leaveGuard.current = false;
                switchModule(next);
              }}
            >
              {t("assign.leave.discard")}
            </button>
          </div>
        </Modal>
      )}
      {dialog?.kind === "switch" && project && (
        <SwitchSaveDialog
          name={project.name}
          onCancel={() => setDialog(null)}
          onLater={() => {
            const { next } = dialog;
            setDialog(null);
            setModule(next);
          }}
          onSave={async () => {
            const { next } = dialog;
            setDialog(null);
            if (await save()) setModule(next);
          }}
        />
      )}
      {dialog?.kind === "import" && <ImportReportDialog result={dialog.result} onClose={() => setDialog(null)} />}
      {(dialog?.kind === "archived" || dialog?.kind === "restored") && (
        <ArchiveReportDialog
          kind={dialog.kind}
          files={dialog.report.files}
          missing={dialog.report.missing}
          path={dialog.kind === "archived" ? dialog.report.path : dialog.report.project.path}
          onClose={() => setDialog(null)}
        />
      )}
      {dialog?.kind === "readiness" && (
        <ReadinessDialog
          report={dialog.report}
          forExport={false}
          onJump={jumpTo}
          onRecheck={showReadiness}
          onExport={() => setDialog(null)}
          onGerber={() => setDialog({ kind: "gerber" })}
          onClose={() => setDialog(null)}
        />
      )}
      {dialog?.kind === "gerber" && <GerberViewer onClose={closeDialog} onError={showError} />}
      {dialog?.kind === "bom" && <BomDialog onClose={closeDialog} onError={showError} />}
      {dialog?.kind === "migrationHint" && (
        <Modal title={t("migration.hintTitle")} onEscape={closeDialog}>
          <p>{t("migration.hintText", { count: dialog.count })}</p>
          <div className="modal-actions">
            <button
              type="button"
              onClick={() => {
                skipMigration(dialog.path);
                closeDialog();
              }}
            >
              {t("migration.hintNever")}
            </button>
            <button type="button" onClick={closeDialog}>
              {t("migration.hintLater")}
            </button>
            <button type="button" className="primary" onClick={() => setDialog({ kind: "migration" })}>
              {t("migration.hintShow")}
            </button>
          </div>
        </Modal>
      )}
      {dialog?.kind === "migration" && (
        <MigrationDialog
          onClose={closeDialog}
          onError={showError}
          onApplied={() => {
            onSchematicDirty(true);
            setDocumentKey((key) => key + 1);
          }}
          onAssign={() => {
            closeDialog();
            selectModule("assign");
          }}
        />
      )}
      {dialog?.kind === "libraryUpdate" && (
        <LibraryUpdateDialog
          onClose={closeDialog}
          onError={showError}
          onApplied={() => {
            onSchematicDirty(true);
            setDocumentKey((key) => key + 1);
          }}
        />
      )}
      {dialog?.kind === "libraryCheck" && (
        <LibraryCheckDialog
          onClose={closeDialog}
          onError={showError}
          onEdit={(kind, id) => {
            closeDialog();
            const start = (current: { key: number }) => ({ id, adopt: null, key: current.key + 1 });
            if (kind === "symbol") setSymbolStart(start);
            else setFootprintStart(start);
            selectModule(kind === "symbol" ? "designer" : "footprint");
          }}
        />
      )}
      {dialog?.kind === "datasheets" && <DatasheetDialog onClose={closeDialog} onError={showError} />}
      {dialog?.kind === "snippets" && (
        <SnippetManager
          canCreate={inSchematic && schematicSelected > 0}
          onCreate={() => {
            setDialog(null);
            onMenu("snippetSave");
          }}
          onClose={() => setDialog(null)}
          onError={showError}
        />
      )}
      {dialog?.kind === "about" && (
        <AboutDialog
          version={info?.version ?? null}
          beta={info?.beta ?? null}
          onDonate={donate}
          onClose={() => setDialog(null)}
          onLicenses={() => {
            setDialog(null);
            openHelp("third-party");
          }}
        />
      )}
      {dialog?.kind === "upgrade" && (
        <UpgradeDialog
          name={dialog.path.split(/[\\/]/).pop()?.replace(/\.tronic$/i, "") ?? dialog.path}
          from={dialog.from}
          to={dialog.to}
          onCancel={() => setDialog(null)}
          onSave={() => {
            const { path } = dialog;
            setDialog(null);
            void openPath(path, true);
          }}
        />
      )}
      {dialog?.kind === "conflict" && (
        <ConflictDialog
          path={dialog.path}
          onCancel={() => setDialog(null)}
          onSaveAs={() => {
            setDialog(null);
            void saveAs();
          }}
          onOverwrite={() => {
            setDialog(null);
            void save(true);
          }}
        />
      )}
      {dialog?.kind === "recovery" && (
        <RecoveryDialog
          entries={dialog.entries}
          onLater={() => setDialog(null)}
          onRestore={async (entry) => {
            setDialog(null);
            try {
              enter(await backend.recoverProject(entry.path), "recovered");
            } catch (error) {
              showError(error);
            }
          }}
          onDiscard={async (entry) => {
            try {
              await backend.discardRecovery(entry.path);
              const entries = dialog.entries.filter((item) => item.path !== entry.path);
              setDialog(entries.length ? { kind: "recovery", entries } : null);
            } catch (error) {
              showError(error);
            }
          }}
        />
      )}
      {dialog?.kind === "report" && <ReportDialog errors={shownErrors.current} onClose={closeDialog} />}
      {dialog?.kind === "error" && (
        <ErrorDialog error={dialog.error} onClose={() => setDialog(null)} />
      )}
      {settings && settings.disclaimerAccepted !== DISCLAIMER_VERSION && (
        <DisclaimerDialog
          onAccept={() => {
            backend
              .setSetting("disclaimer_accepted", DISCLAIMER_VERSION)
              .then(() => setSettings({ ...settings, disclaimerAccepted: DISCLAIMER_VERSION }))
              .catch(showError);
          }}
          onDecline={() => void backend.closeWindow()}
        />
      )}
    </div>
  );
}
